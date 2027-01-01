use std::borrow::Cow;
use std::io::Cursor;
use std::sync::{Arc, OnceLock};

use anyhow::Result;
use gpui::{AssetSource, RenderImage, SharedString};
use image::imageops::FilterType;
use image::{Frame, ImageReader};
use smallvec::smallvec;

pub const APP_ICON_PNG: &[u8] = include_bytes!("../assets/icon.png");

static SPLASH_LOGO_IMAGE: OnceLock<Option<Arc<RenderImage>>> = OnceLock::new();
static ABOUT_ICON_IMAGE: OnceLock<Option<Arc<RenderImage>>> = OnceLock::new();
static TITLEBAR_ICON_IMAGE: OnceLock<Option<Arc<RenderImage>>> = OnceLock::new();

/// Convert an RGBA image buffer to GPUI's BGRA `RenderImage`.
fn rgba_to_render_image(mut rgba: image::RgbaImage) -> Arc<RenderImage> {
    let (chunks, _) = rgba.as_chunks_mut::<4>();
    for px in chunks {
        px.swap(0, 2);
    }
    Arc::new(RenderImage::new(smallvec![Frame::new(rgba)]))
}

/// Build a razor-sharp circular splash-screen logo from the interior of `icon.png`:
/// - Crops ~6.5% margin on each side to stay cleanly inside the squircle's outer accent border
/// - Downscales with `Lanczos3` to 2x HiDPI (`192x192` for a `96x96` logical circle)
/// - Applies a smooth anti-aliased circular alpha mask so it sits cleanly inside the pulsing ring.
pub fn splash_logo_image() -> Option<Arc<RenderImage>> {
    SPLASH_LOGO_IMAGE
        .get_or_init(|| {
            let decoded = ImageReader::new(Cursor::new(APP_ICON_PNG))
                .with_guessed_format()
                .ok()?
                .decode()
                .ok()?;

            let (w, h) = (decoded.width(), decoded.height());
            let inset_x = (w as f32 * 0.065).round() as u32;
            let inset_y = (h as f32 * 0.065).round() as u32;
            let crop_w = w.saturating_sub(inset_x * 2).max(1);
            let crop_h = h.saturating_sub(inset_y * 2).max(1);

            let cropped = decoded.crop_imm(inset_x, inset_y, crop_w, crop_h);
            let target_px = 192u32;
            let mut rgba = cropped
                .resize_exact(target_px, target_px, FilterType::Lanczos3)
                .into_rgba8();

            // Smooth 1.5px anti-aliased circular mask
            let center = (target_px as f32 - 1.0) * 0.5;
            let radius = (target_px as f32).mul_add(0.5, -1.0);
            for (y, row) in rgba.enumerate_rows_mut() {
                let dy = y as f32 - center;
                for (x, _, pixel) in row {
                    let dx = x as f32 - center;
                    let dist = dx.hypot(dy);
                    let coverage = (radius + 0.75 - dist).clamp(0.0, 1.5) / 1.5;
                    pixel[3] = (f32::from(pixel[3]) * coverage).round() as u8;
                }
            }

            Some(rgba_to_render_image(rgba))
        })
        .clone()
}

/// Build a Lanczos3-downscaled 2x HiDPI (`160x160`) version of `icon.png` for the `80x80` About tab,
/// avoiding GPUI's unfiltered bilinear aliasing on thin icon rims.
pub fn about_icon_image() -> Option<Arc<RenderImage>> {
    ABOUT_ICON_IMAGE
        .get_or_init(|| {
            let decoded = ImageReader::new(Cursor::new(APP_ICON_PNG))
                .with_guessed_format()
                .ok()?
                .decode()
                .ok()?;
            let rgba = decoded
                .resize_exact(160, 160, FilterType::Lanczos3)
                .into_rgba8();
            Some(rgba_to_render_image(rgba))
        })
        .clone()
}

/// Build a Lanczos3-downscaled 2x HiDPI (`40x40`) version of `icon.png` for the custom titlebar.
pub fn titlebar_icon_image() -> Option<Arc<RenderImage>> {
    TITLEBAR_ICON_IMAGE
        .get_or_init(|| {
            let decoded = ImageReader::new(Cursor::new(APP_ICON_PNG))
                .with_guessed_format()
                .ok()?
                .decode()
                .ok()?;
            let rgba = decoded
                .resize_exact(40, 40, FilterType::Lanczos3)
                .into_rgba8();
            Some(rgba_to_render_image(rgba))
        })
        .clone()
}

const ICON_LINK: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71"/><path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71"/></svg>"#;

const ICON_GEAR: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9c.26.604.852.997 1.51 1H21a2 2 0 0 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"/></svg>"#;

const ICON_XMARK: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><line x1="18" y1="6" x2="6" y2="18"/><line x1="6" y1="6" x2="18" y2="18"/></svg>"#;

const ICON_WRENCH: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M14.7 6.3a1 1 0 0 0 0 1.4l1.6 1.6a1 1 0 0 0 1.4 0l3.77-3.77a6 6 0 0 1-7.94 7.94l-6.91 6.91a2.12 2.12 0 0 1-3-3l6.91-6.91a6 6 0 0 1 7.94-7.94l-3.76 3.76z"/></svg>"#;

const ICON_INFO: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="10"/><line x1="12" y1="16" x2="12" y2="12"/><line x1="12" y1="8" x2="12.01" y2="8"/></svg>"#;

const ICON_CHEVRON_DOWN: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><polyline points="6 9 12 15 18 9"/></svg>"#;

const ICON_CHEVRON_UP: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><polyline points="18 15 12 9 6 15"/></svg>"#;

const ICON_ARROW_DOWN: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><line x1="12" y1="3" x2="12" y2="20"/><polyline points="6 14 12 20 18 14"/></svg>"#;

const ICON_MUSIC: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M9 18V5l12-2v13"/><circle cx="6" cy="18" r="3"/><circle cx="18" cy="16" r="3"/></svg>"#;

const ICON_PLAY: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="black"><polygon points="6 4 20 12 6 20 6 4"/></svg>"#;

const ICON_PAUSE: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="black"><rect x="6" y="4" width="4" height="16" rx="1"/><rect x="14" y="4" width="4" height="16" rx="1"/></svg>"#;

const ICON_FOLDER: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z"/></svg>"#;

const ICON_TRASH: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="3 6 5 6 21 6"/><path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6m3 0V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"/><line x1="10" y1="11" x2="10" y2="17"/><line x1="14" y1="11" x2="14" y2="17"/></svg>"#;

const ICON_WIN_MINIMIZE: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12" fill="none" stroke="black" stroke-width="1.2" stroke-linecap="round"><line x1="1.5" y1="6" x2="10.5" y2="6"/></svg>"#;

const ICON_WIN_MAXIMIZE: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12" fill="none" stroke="black" stroke-width="1.15" stroke-linejoin="round"><rect x="1.75" y="1.75" width="8.5" height="8.5" rx="1"/></svg>"#;

const ICON_WIN_RESTORE: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12" fill="none" stroke="black" stroke-width="1.15" stroke-linejoin="round"><rect x="1.75" y="3.5" width="6.75" height="6.75" rx="0.9"/><path d="M3.75 3.5V2.5a.9.9 0 0 1 .9-.9h4.85a.9.9 0 0 1 .9.9v4.85a.9.9 0 0 1-.9.9h-1"/></svg>"#;

const ICON_WIN_CLOSE: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12" fill="none" stroke="black" stroke-width="1.25" stroke-linecap="round"><line x1="2" y1="2" x2="10" y2="10"/><line x1="10" y1="2" x2="2" y2="10"/></svg>"#;

const ICON_SPARKLES: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="black"><path d="M12 2l2.2 6.2L20.5 10l-6.3 1.8L12 18l-2.2-6.2L3.5 10l6.3-1.8L12 2z"/></svg>"#;

const ICON_DOWNLOAD: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3v12"/><path d="M7 10l5 5 5-5"/><path d="M4 19h16"/></svg>"#;

pub struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let bytes: Option<&'static [u8]> = match path {
            "icon.png" => Some(APP_ICON_PNG),
            "icons/link.svg" => Some(ICON_LINK),
            "icons/gear.svg" => Some(ICON_GEAR),
            "icons/xmark.svg" => Some(ICON_XMARK),
            "icons/wrench.svg" => Some(ICON_WRENCH),
            "icons/info.svg" => Some(ICON_INFO),
            "icons/chevron-down.svg" => Some(ICON_CHEVRON_DOWN),
            "icons/chevron-up.svg" => Some(ICON_CHEVRON_UP),
            "icons/arrow-down.svg" => Some(ICON_ARROW_DOWN),
            "icons/music.svg" => Some(ICON_MUSIC),
            "icons/play.svg" => Some(ICON_PLAY),
            "icons/pause.svg" => Some(ICON_PAUSE),
            "icons/folder.svg" => Some(ICON_FOLDER),
            "icons/trash.svg" => Some(ICON_TRASH),
            "icons/win-minimize.svg" => Some(ICON_WIN_MINIMIZE),
            "icons/win-maximize.svg" => Some(ICON_WIN_MAXIMIZE),
            "icons/win-restore.svg" => Some(ICON_WIN_RESTORE),
            "icons/win-close.svg" => Some(ICON_WIN_CLOSE),
            "icons/sparkles.svg" => Some(ICON_SPARKLES),
            "icons/download.svg" => Some(ICON_DOWNLOAD),
            _ => None,
        };
        Ok(bytes.map(Cow::Borrowed))
    }

    fn list(&self, _path: &str) -> Result<Vec<SharedString>> {
        Ok(vec![])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_crisp_circular_splash_logo_and_about_icon() {
        let splash = splash_logo_image().expect("splash logo should build");
        let splash_sz = splash.size(0);
        assert_eq!(splash_sz.width.0, 192);
        assert_eq!(splash_sz.height.0, 192);

        let about = about_icon_image().expect("about icon should build");
        let about_sz = about.size(0);
        assert_eq!(about_sz.width.0, 160);
        assert_eq!(about_sz.height.0, 160);

        let titlebar = titlebar_icon_image().expect("titlebar icon should build");
        let tb_sz = titlebar.size(0);
        assert_eq!(tb_sz.width.0, 40);
        assert_eq!(tb_sz.height.0, 40);
    }
}
