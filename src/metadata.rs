use std::io::Cursor;
use std::path::Path;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use futures_util::StreamExt;
use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, Frame, ImageDecoder, ImageReader};
use lofty::config::WriteOptions;
use lofty::picture::{MimeType, Picture, PictureType};
use lofty::prelude::*;
use lofty::probe::Probe;
use lofty::tag::Tag;
use regex::Regex;
use reqwest::Client;
use serde::Deserialize;
use smallvec::smallvec;

use crate::settings::{AudioFormat, Language};

/// Hard upper bound for cover art & thumbnail HTTP downloads (10 MiB) to prevent OOM on bad URLs.
const MAX_IMAGE_BYTES: usize = 10 * 1024 * 1024;
/// Maximum thumbnail dimensions (3x HiDPI for the 80x45 UI slot) to keep RAM & GPU VRAM minimal.
const THUMBNAIL_MAX_WIDTH: u32 = 240;
const THUMBNAIL_MAX_HEIGHT: u32 = 135;

static NOISE_RE: OnceLock<Regex> = OnceLock::new();
static WS_RE: OnceLock<Regex> = OnceLock::new();

fn noise_regex() -> &'static Regex {
    NOISE_RE.get_or_init(|| {
        Regex::new(r"(?i)[\(\[][^)\]]*?(official|lyric|video|audio|remix|hd|4k|music video|hq|clip|remastered)[^)\]]*?[\)\]]")
            .expect("valid regex")
    })
}

fn ws_regex() -> &'static Regex {
    WS_RE.get_or_init(|| Regex::new(r"\s+").expect("valid regex"))
}

fn clean_text(text: &str) -> String {
    let without_noise = noise_regex().replace_all(text, "");
    ws_regex()
        .replace_all(&without_noise, " ")
        .trim()
        .to_string()
}

/// Extract clean (artist, track) from raw YouTube video title and uploader name.
pub fn clean_artist_title(raw_title: &str, uploader: &str) -> (String, String) {
    for sep in [" - ", " – ", " — ", " : "] {
        if let Some((left, right)) = raw_title.split_once(sep) {
            let artist = clean_text(left);
            let track = clean_text(right);
            if !artist.is_empty() && !track.is_empty() {
                return (artist, track);
            }
        }
    }
    (clean_text(uploader), clean_text(raw_title))
}

#[derive(Debug, Clone, Default)]
pub struct TrackMeta {
    pub title: String,
    pub uploader: String,
    pub artist: Option<String>,
    pub track: Option<String>,
    pub album: Option<String>,
    pub thumbnail_url: Option<String>,
}

#[derive(Deserialize)]
struct ItunesResponse {
    #[serde(default)]
    results: Vec<ItunesResult>,
}

#[derive(Deserialize)]
struct ItunesResult {
    #[serde(rename = "artworkUrl100")]
    artwork_url_100: Option<String>,
}

#[derive(Deserialize)]
struct DeezerResponse {
    #[serde(default)]
    data: Vec<DeezerTrack>,
}

#[derive(Deserialize)]
struct DeezerTrack {
    album: Option<DeezerAlbum>,
}

#[derive(Deserialize)]
struct DeezerAlbum {
    cover_xl: Option<String>,
    cover_big: Option<String>,
    cover_medium: Option<String>,
    cover: Option<String>,
}

impl DeezerAlbum {
    fn best_cover_url(self) -> Option<String> {
        [self.cover_xl, self.cover_big, self.cover_medium, self.cover]
            .into_iter()
            .flatten()
            .find(|u| !u.is_empty())
    }
}

fn is_valid_http_url(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://")
}

fn upgrade_itunes_artwork_url(url: &str) -> String {
    url.replace("100x100bb", "600x600bb")
}

/// Fetch high-res cover art (iTunes -> Deezer -> YouTube thumbnail fallback),
/// normalize to JPEG (quality 92), and embed ID3v2.3 (MP3) or Vorbis Picture (OGG).
pub async fn process_metadata_and_cover(
    client: &Client,
    filepath: &Path,
    audio_format: AudioFormat,
    lang: Language,
    meta: &TrackMeta,
) {
    if !matches!(audio_format, AudioFormat::Mp3 | AudioFormat::Ogg) {
        return;
    }
    if !tokio::fs::try_exists(filepath).await.unwrap_or(false) {
        return;
    }

    let (artist, track) = match (&meta.artist, &meta.track) {
        (Some(a), Some(t)) if !a.is_empty() && !t.is_empty() => (a.clone(), t.clone()),
        _ => {
            let (clean_a, clean_t) = clean_artist_title(&meta.title, &meta.uploader);
            let artist = meta
                .artist
                .as_deref()
                .filter(|s| !s.is_empty())
                .map_or(clean_a, ToOwned::to_owned);
            let track = meta
                .track
                .as_deref()
                .filter(|s| !s.is_empty())
                .map_or(clean_t, ToOwned::to_owned);
            (artist, track)
        }
    };

    // 1. iTunes Search API (storefront DE -> US fallback)
    let mut image_data = fetch_cover_from_itunes(client, &artist, &track, lang).await;

    // 2. Fallback to Deezer API
    if image_data.is_none() {
        image_data = fetch_cover_from_deezer(client, &artist, &track).await;
    }

    // 3. Fallback to YouTube thumbnail
    if image_data.is_none()
        && let Some(ref thumb_url) = meta.thumbnail_url
        && !thumb_url.is_empty()
    {
        image_data = fetch_bytes_capped(client, thumb_url, MAX_IMAGE_BYTES).await;
    }

    // Convert image to JPEG and write tags on a blocking worker thread
    let filepath = filepath.to_path_buf();
    let album = meta.album.clone();
    let _ = tokio::task::spawn_blocking(move || {
        let jpeg_data = image_data.map(convert_to_jpeg_bytes);
        let _ = embed_tags_and_cover(
            &filepath,
            audio_format,
            jpeg_data,
            &artist,
            &track,
            album.as_deref(),
        );
    })
    .await;
}

/// Download remote bytes with scheme validation, timeout, and a hard maximum body size cap.
async fn fetch_bytes_capped(client: &Client, url: &str, max_bytes: usize) -> Option<Vec<u8>> {
    if !is_valid_http_url(url) {
        return None;
    }

    let resp = client
        .get(url)
        .timeout(Duration::from_secs(8))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }

    if let Some(len) = resp.content_length()
        && len > max_bytes as u64
    {
        return None;
    }

    let initial_cap = resp
        .content_length()
        .map_or(32 * 1024, |l| (l as usize).min(max_bytes).min(512 * 1024));
    let mut buf = Vec::with_capacity(initial_cap);
    let mut stream = resp.bytes_stream();

    while let Some(chunk) = stream.next().await {
        let chunk = chunk.ok()?;
        if buf.len().saturating_add(chunk.len()) > max_bytes {
            return None;
        }
        buf.extend_from_slice(&chunk);
    }

    if buf.is_empty() { None } else { Some(buf) }
}

async fn fetch_cover_from_itunes(
    client: &Client,
    artist: &str,
    track: &str,
    lang: Language,
) -> Option<Vec<u8>> {
    let term = format!("{artist} {track}");
    let term = term.trim();
    if term.is_empty() {
        return None;
    }

    let primary_country = if lang == Language::De { "DE" } else { "US" };
    if let Some(bytes) = query_itunes(client, term, primary_country).await {
        return Some(bytes);
    }
    if primary_country != "US" {
        return query_itunes(client, term, "US").await;
    }
    None
}

async fn query_itunes(client: &Client, term: &str, country: &str) -> Option<Vec<u8>> {
    let resp = client
        .get("https://itunes.apple.com/search")
        .query(&[
            ("term", term),
            ("media", "music"),
            ("entity", "song"),
            ("limit", "1"),
            ("country", country),
        ])
        .timeout(Duration::from_secs(6))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let data: ItunesResponse = resp.json().await.ok()?;
    let artwork_url = data.results.into_iter().next()?.artwork_url_100?;
    let high_res = upgrade_itunes_artwork_url(&artwork_url);
    fetch_bytes_capped(client, &high_res, MAX_IMAGE_BYTES).await
}

async fn fetch_cover_from_deezer(client: &Client, artist: &str, track: &str) -> Option<Vec<u8>> {
    if artist.is_empty() && track.is_empty() {
        return None;
    }

    if !artist.is_empty() && !track.is_empty() {
        let precise_q = format!(r#"artist:"{artist}" track:"{track}""#);
        if let Some(cover_url) = query_deezer(client, &precise_q).await
            && let Some(bytes) = fetch_bytes_capped(client, &cover_url, MAX_IMAGE_BYTES).await
        {
            return Some(bytes);
        }
    }

    let broad_q = format!("{artist} {track}");
    let broad_q = broad_q.trim();
    if !broad_q.is_empty()
        && let Some(cover_url) = query_deezer(client, broad_q).await
    {
        return fetch_bytes_capped(client, &cover_url, MAX_IMAGE_BYTES).await;
    }
    None
}

async fn query_deezer(client: &Client, query: &str) -> Option<String> {
    let resp = client
        .get("https://api.deezer.com/search")
        .query(&[("q", query), ("limit", "1")])
        .timeout(Duration::from_secs(6))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let data: DeezerResponse = resp.json().await.ok()?;
    data.data.into_iter().next()?.album?.best_cover_url()
}

fn convert_to_jpeg_bytes(raw: Vec<u8>) -> Vec<u8> {
    // Fast path: if the downloaded cover art is already a valid JPEG, preserve it directly
    // without wasting CPU or losing quality through redundant re-compression.
    if raw.starts_with(&[0xFF, 0xD8, 0xFF])
        && let Ok(reader) = ImageReader::new(Cursor::new(&raw)).with_guessed_format()
        && reader.format() == Some(image::ImageFormat::Jpeg)
    {
        return raw;
    }

    let Some(decoded) = ImageReader::new(Cursor::new(&raw))
        .with_guessed_format()
        .ok()
        .and_then(|r| r.decode().ok())
    else {
        return raw;
    };

    let rgb = decoded.to_rgb8();
    let mut out = Vec::with_capacity(raw.len());
    let mut encoder = JpegEncoder::new_with_quality(&mut out, 92);
    if encoder.encode_image(&rgb).is_ok() {
        out
    } else {
        raw
    }
}

fn embed_tags_and_cover(
    filepath: &Path,
    audio_format: AudioFormat,
    image_data: Option<Vec<u8>>,
    artist: &str,
    track: &str,
    album: Option<&str>,
) -> anyhow::Result<()> {
    let mut tagged_file = Probe::open(filepath)?.guess_file_type()?.read()?;

    let tag_type = match audio_format {
        AudioFormat::Mp3 => lofty::tag::TagType::Id3v2,
        AudioFormat::Ogg => lofty::tag::TagType::VorbisComments,
        AudioFormat::Mp4 => return Ok(()),
    };

    if tagged_file.tag(tag_type).is_none() {
        tagged_file.insert_tag(Tag::new(tag_type));
    }

    if let Some(tag) = tagged_file.tag_mut(tag_type) {
        if !artist.is_empty() {
            tag.set_artist(artist.to_string());
        }
        if !track.is_empty() {
            tag.set_title(track.to_string());
        }
        if let Some(alb) = album
            && !alb.is_empty()
        {
            tag.set_album(alb.to_string());
        }

        if let Some(jpeg_bytes) = image_data {
            tag.remove_picture_type(PictureType::CoverFront);
            let mut picture = Picture::new_unchecked(
                PictureType::CoverFront,
                Some(MimeType::Jpeg),
                Some("Cover".to_string()),
                jpeg_bytes,
            );
            picture.set_description(Some("Cover".to_string()));
            tag.push_picture(picture);
        }
    }

    let mut write_opts = WriteOptions::new();
    if audio_format == AudioFormat::Mp3 {
        // Use ID3v2.3 for maximum compatibility with Windows Explorer & WMP
        write_opts = write_opts.use_id3v23(true);
    }

    tagged_file.save_to_path(filepath, write_opts)?;
    Ok(())
}

/// Decode, downscale to HiDPI thumbnail dimensions, and convert to BGRA `gpui::RenderImage`.
/// Bypassing `gpui::Image` avoids GPUI's unbounded global `loading_assets` cache and allows
/// explicit GPU texture reclamation via `cx.drop_image(...)`.
fn decode_thumbnail_to_render_image(bytes: &[u8]) -> Option<Arc<gpui::RenderImage>> {
    let mut decoder = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?
        .into_decoder()
        .ok()?;
    let orientation = decoder.orientation().ok();
    let mut img = DynamicImage::from_decoder(decoder).ok()?;
    if let Some(orient) = orientation {
        img.apply_orientation(orient);
    }

    if img.width() > THUMBNAIL_MAX_WIDTH || img.height() > THUMBNAIL_MAX_HEIGHT {
        img = img.thumbnail(THUMBNAIL_MAX_WIDTH, THUMBNAIL_MAX_HEIGHT);
    }

    // GPUI RenderImage expects BGRA channel ordering (R and B swapped).
    let mut rgba = img.into_rgba8();
    let (chunks, _) = rgba.as_chunks_mut::<4>();
    for px in chunks {
        px.swap(0, 2);
    }

    Some(Arc::new(gpui::RenderImage::new(smallvec![Frame::new(
        rgba
    )])))
}

/// Download a remote video thumbnail, decode & downscale on a blocking worker thread,
/// and return a lightweight GPU-ready `RenderImage`.
pub async fn fetch_thumbnail_image(client: &Client, url: &str) -> Option<Arc<gpui::RenderImage>> {
    let bytes = fetch_bytes_capped(client, url, MAX_IMAGE_BYTES).await?;
    tokio::task::spawn_blocking(move || decode_thumbnail_to_render_image(&bytes))
        .await
        .ok()
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_artist_and_track_separators_and_noise() {
        let (artist, track) = clean_artist_title(
            "Daft Punk - Harder, Better, Faster, Stronger (Official Video) [4K Remastered]",
            "DaftPunkVEVO",
        );
        assert_eq!(artist, "Daft Punk");
        assert_eq!(track, "Harder, Better, Faster, Stronger");

        let (artist2, track2) = clean_artist_title("Some Track [Official Audio]", "Indie Channel");
        assert_eq!(artist2, "Indie Channel");
        assert_eq!(track2, "Some Track");
    }

    #[test]
    fn validates_http_urls_and_upgrades_itunes_art() {
        assert!(is_valid_http_url(
            "https://i.ytimg.com/vi/abc/hqdefault.jpg"
        ));
        assert!(is_valid_http_url("http://example.com/a.jpg"));
        assert!(!is_valid_http_url("file:///C:/Windows/win.ini"));
        assert!(!is_valid_http_url(""));

        assert_eq!(
            upgrade_itunes_artwork_url("https://is1.mzstatic.com/image/thumb/100x100bb.jpg"),
            "https://is1.mzstatic.com/image/thumb/600x600bb.jpg"
        );
    }

    #[test]
    fn decodes_and_downscales_thumbnail_to_bgra_render_image() {
        let src = image::RgbaImage::from_pixel(640, 360, image::Rgba([10, 20, 30, 255]));
        let mut png_bytes = Vec::new();
        DynamicImage::ImageRgba8(src)
            .write_to(&mut Cursor::new(&mut png_bytes), image::ImageFormat::Png)
            .expect("encode test png");

        let render_img = decode_thumbnail_to_render_image(&png_bytes).expect("decoded thumbnail");
        let sz = render_img.size(0);
        assert!(u32::try_from(sz.width.0).unwrap_or(u32::MAX) <= THUMBNAIL_MAX_WIDTH);
        assert!(u32::try_from(sz.height.0).unwrap_or(u32::MAX) <= THUMBNAIL_MAX_HEIGHT);
    }
}
