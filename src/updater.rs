use std::path::{Path, PathBuf};
use std::sync::{OnceLock, RwLock};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow};
use futures_util::StreamExt;
use reqwest::Client;
use serde::Deserialize;
use tokio::fs;
use tokio::io::{AsyncWriteExt, BufWriter};

use crate::app_updater::is_trusted_github_download_url;
use crate::platform::configure_background_command;
use crate::settings::bin_dir;

/// Minimum interval between updater progress UI callbacks to avoid channel spam on fast links.
const PROGRESS_EMIT_INTERVAL: Duration = Duration::from_millis(60);
/// Buffered I/O size (64 KiB) for streaming binary downloads and zip extraction.
const IO_BUF_CAPACITY: usize = 64 * 1024;

static YTDLP_PATH_CACHE: OnceLock<RwLock<Option<PathBuf>>> = OnceLock::new();
static FFMPEG_PATH_CACHE: OnceLock<RwLock<Option<PathBuf>>> = OnceLock::new();
static JS_RUNTIME_CACHE: OnceLock<RwLock<Option<(&'static str, PathBuf)>>> = OnceLock::new();

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum YtdlpUpdateState {
    Idle,
    Checking,
    UpToDate,
    UpdateAvailable,
    Updating,
    Finished,
    Error,
}

#[derive(Debug, Clone)]
pub struct YtdlpStatus {
    pub state: YtdlpUpdateState,
    pub version: String,
    pub error: String,
}

impl Default for YtdlpStatus {
    fn default() -> Self {
        Self {
            state: YtdlpUpdateState::Idle,
            version: "0.0.0".to_string(),
            error: String::new(),
        }
    }
}

#[derive(Deserialize)]
struct GithubRelease {
    tag_name: String,
    assets: Vec<GithubAsset>,
}

#[derive(Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
}

/// RAII cleanup guard that deletes a temporary file on error or early return,
/// preventing leaked `.tmp` / `.zip.tmp` files on disk.
struct TempFileGuard {
    path: Option<PathBuf>,
}

impl TempFileGuard {
    const fn new(path: PathBuf) -> Self {
        Self { path: Some(path) }
    }

    fn disarm(&mut self) {
        self.path = None;
    }
}

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        if let Some(path) = self.path.take() {
            let _ = std::fs::remove_file(path);
        }
    }
}

fn managed_bin_path(base_name: &str) -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        bin_dir().join(format!("{base_name}.exe"))
    }
    #[cfg(not(target_os = "windows"))]
    {
        bin_dir().join(base_name)
    }
}

pub fn managed_ytdlp_path() -> PathBuf {
    managed_bin_path("yt-dlp")
}

pub fn managed_ffmpeg_path() -> PathBuf {
    managed_bin_path("ffmpeg")
}

pub fn managed_deno_path() -> PathBuf {
    managed_bin_path("deno")
}

/// Read-through `RwLock` cache helper for resolved tool paths so repeated probes never re-scan `$PATH`.
fn resolve_cached<T: Clone>(
    cache: &OnceLock<RwLock<Option<T>>>,
    is_valid: impl Fn(&T) -> bool,
    probe: impl FnOnce() -> Option<T>,
) -> Option<T> {
    let lock = cache.get_or_init(|| RwLock::new(None));
    if let Ok(guard) = lock.read()
        && let Some(ref cached) = *guard
        && is_valid(cached)
    {
        return Some(cached.clone());
    }

    let resolved = probe();
    if let Some(ref found) = resolved
        && let Ok(mut guard) = lock.write()
    {
        *guard = Some(found.clone());
    }
    resolved
}

fn clear_cache<T>(cache: &OnceLock<RwLock<Option<T>>>) {
    if let Some(lock) = cache.get()
        && let Ok(mut guard) = lock.write()
    {
        *guard = None;
    }
}

/// Clear cached binary path lookups (called after installing/updating tools).
pub fn invalidate_binary_caches() {
    clear_cache(&YTDLP_PATH_CACHE);
    clear_cache(&FFMPEG_PATH_CACHE);
    clear_cache(&JS_RUNTIME_CACHE);
}

/// Detect a supported JavaScript runtime (`deno`, `node`, or `bun`) for yt-dlp YouTube EJS challenges.
/// Results are cached in memory to avoid repeated `$PATH` scans on every video fetch/download.
pub fn detect_js_runtime() -> Option<(&'static str, PathBuf)> {
    resolve_cached(
        &JS_RUNTIME_CACHE,
        |(_, path)| path.exists(),
        detect_js_runtime_uncached,
    )
}

fn detect_js_runtime_uncached() -> Option<(&'static str, PathBuf)> {
    let managed_deno = managed_deno_path();
    if managed_deno.exists() {
        return Some(("deno", managed_deno));
    }
    if let Some(bundled) = bundled_bin_path("deno") {
        return Some(("deno", bundled));
    }
    if let Ok(p) = which::which("deno") {
        return Some(("deno", p));
    }
    if let Ok(p) = which::which("node") {
        return Some(("node", p));
    }
    if let Ok(p) = which::which("bun") {
        return Some(("bun", p));
    }
    None
}

/// Resolve a binary inside `<exe_dir>/bin/` or directly next to the executable.
fn bundled_bin_path(base_name: &str) -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    let filename = format!("{base_name}.exe");
    #[cfg(not(target_os = "windows"))]
    let filename = base_name.to_string();

    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    let in_bin = dir.join("bin").join(&filename);
    if in_bin.exists() {
        return Some(in_bin);
    }
    let sibling = dir.join(&filename);
    if sibling.exists() {
        return Some(sibling);
    }
    None
}

/// Configure a `yt-dlp` command with JS runtime (`deno`/`node`/`bun`), EJS remote components,
/// and an enriched `PATH` containing managed binaries so YouTube never rejects with HTTP 403.
pub fn apply_ytdlp_runtime_args(cmd: &mut tokio::process::Command) {
    let mut extra_dirs: Vec<PathBuf> = Vec::with_capacity(2);
    let managed_dir = bin_dir();
    if managed_dir.exists() {
        extra_dirs.push(managed_dir);
    }

    if let Some((runtime_name, runtime_path)) = detect_js_runtime() {
        if let Some(parent) = runtime_path.parent()
            && !extra_dirs.iter().any(|d| d == parent)
        {
            extra_dirs.push(parent.to_path_buf());
        }
        cmd.args(["--js-runtimes", runtime_name]);
        cmd.args(["--remote-components", "ejs:github"]);
    }

    if !extra_dirs.is_empty() {
        let mut paths = extra_dirs;
        if let Some(existing) = std::env::var_os("PATH") {
            paths.extend(std::env::split_paths(&existing));
        }
        if let Ok(joined) = std::env::join_paths(paths) {
            cmd.env("PATH", joined);
        }
    }
}

/// Resolve `yt-dlp` binary: managed appdata bin (updated) -> app dir `bin/` -> system PATH.
/// Cached in memory to avoid repeated filesystem & `$PATH` probing.
pub fn resolve_ytdlp_path() -> Option<PathBuf> {
    resolve_cached(
        &YTDLP_PATH_CACHE,
        |p| p.exists(),
        resolve_ytdlp_path_uncached,
    )
}

fn resolve_ytdlp_path_uncached() -> Option<PathBuf> {
    let managed = managed_ytdlp_path();
    if managed.exists() {
        return Some(managed);
    }
    if let Some(migrated) = migrate_legacy_bin("yt-dlp.exe", &managed) {
        return Some(migrated);
    }
    if let Some(bundled) = bundled_bin_path("yt-dlp") {
        return Some(bundled);
    }
    which::which("yt-dlp").ok()
}

/// Resolve `ffmpeg` binary: managed appdata bin -> app dir `bin/` -> system PATH.
/// Cached in memory to avoid repeated filesystem & `$PATH` probing.
pub fn resolve_ffmpeg_path() -> Option<PathBuf> {
    resolve_cached(
        &FFMPEG_PATH_CACHE,
        |p| p.exists(),
        resolve_ffmpeg_path_uncached,
    )
}

fn resolve_ffmpeg_path_uncached() -> Option<PathBuf> {
    let managed = managed_ffmpeg_path();
    if managed.exists() {
        return Some(managed);
    }
    if let Some(migrated) = migrate_legacy_bin("ffmpeg.exe", &managed) {
        return Some(migrated);
    }
    if let Some(bundled) = bundled_bin_path("ffmpeg") {
        return Some(bundled);
    }
    which::which("ffmpeg").ok()
}

fn migrate_legacy_bin(filename: &str, dest: &Path) -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            let legacy = Path::new(&appdata)
                .join("ShardRipper")
                .join("bin")
                .join(filename);
            if legacy.exists() {
                if let Some(parent) = dest.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                if std::fs::copy(&legacy, dest).is_ok() {
                    return Some(dest.to_path_buf());
                }
                return Some(legacy);
            }
        }
    }
    let _ = (filename, dest);
    None
}

pub fn parse_version(v: &str) -> Vec<u32> {
    v.trim()
        .trim_start_matches('v')
        .trim_start_matches('V')
        .split('.')
        .filter_map(|p| p.parse::<u32>().ok())
        .collect()
}

/// Query installed `yt-dlp --version`.
pub async fn get_installed_ytdlp_version() -> String {
    let Some(path) = resolve_ytdlp_path() else {
        return "0.0.0".to_string();
    };
    let mut cmd = tokio::process::Command::new(path);
    cmd.arg("--version").kill_on_drop(true);
    configure_background_command(&mut cmd);
    match tokio::time::timeout(Duration::from_secs(8), cmd.output()).await {
        Ok(Ok(out)) if out.status.success() => {
            let v = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if v.is_empty() { "0.0.0".to_string() } else { v }
        }
        _ => "0.0.0".to_string(),
    }
}

const fn expected_ytdlp_asset_name() -> &'static str {
    #[cfg(target_os = "windows")]
    {
        "yt-dlp.exe"
    }
    #[cfg(target_os = "macos")]
    {
        "yt-dlp_macos"
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        "yt-dlp_linux"
    }
}

/// Fetch latest `yt-dlp` release version and direct download URL from GitHub.
pub async fn fetch_latest_ytdlp_release(client: &Client) -> Result<(String, String)> {
    let url = "https://api.github.com/repos/yt-dlp/yt-dlp/releases/latest";
    let resp = client
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .context("Failed to reach GitHub releases API")?;

    if !resp.status().is_success() {
        return Err(anyhow!("GitHub API HTTP {}", resp.status()));
    }

    let release: GithubRelease = resp.json().await.context("Invalid GitHub release JSON")?;
    let wanted = expected_ytdlp_asset_name();
    let download_url = release
        .assets
        .iter()
        .find(|a| a.name == wanted && is_trusted_github_download_url(&a.browser_download_url))
        .map_or_else(
            || format!("https://github.com/yt-dlp/yt-dlp/releases/latest/download/{wanted}"),
            |a| a.browser_download_url.clone(),
        );

    Ok((release.tag_name, download_url))
}

/// Stream a trusted GitHub HTTPS download directly to a file on disk using a 64 KiB `BufWriter`,
/// verifying redirect hosts and throttling progress callbacks to avoid UI channel flooding.
async fn stream_url_to_file<F>(
    client: &Client,
    url: &str,
    dest_path: &Path,
    fallback_total: u64,
    mut on_progress: F,
) -> Result<()>
where
    F: FnMut(f32),
{
    if !is_trusted_github_download_url(url) {
        return Err(anyhow!("Untrusted tool download URL"));
    }
    let resp = client
        .get(url)
        .send()
        .await
        .with_context(|| format!("Failed to download {url}"))?;

    if !resp.status().is_success() {
        return Err(anyhow!("Download HTTP {}", resp.status()));
    }
    if !is_trusted_github_download_url(resp.url().as_str()) {
        return Err(anyhow!("Tool download redirected to an untrusted host"));
    }

    let total = resp.content_length().unwrap_or(fallback_total).max(1);
    let file = fs::File::create(dest_path).await?;
    let mut writer = BufWriter::with_capacity(IO_BUF_CAPACITY, file);
    let mut stream = resp.bytes_stream();
    let mut downloaded: u64 = 0;
    let mut last_emit: Option<Instant> = None;

    while let Some(chunk) = stream.next().await {
        let chunk = chunk?;
        writer.write_all(&chunk).await?;
        downloaded = downloaded.saturating_add(chunk.len() as u64);
        if last_emit.is_none_or(|t| t.elapsed() >= PROGRESS_EMIT_INTERVAL) {
            let pct = (downloaded as f32 / total as f32).clamp(0.0, 1.0);
            on_progress(pct);
            last_emit = Some(Instant::now());
        }
    }

    writer.flush().await?;
    on_progress(1.0);
    Ok(())
}

/// Stream-download `yt-dlp` binary into `%APPDATA%\ValsYoutubeDownloader\bin\yt-dlp.exe` with progress callbacks.
pub async fn download_ytdlp_binary<F>(
    client: &Client,
    download_url: &str,
    on_progress: F,
) -> Result<PathBuf>
where
    F: FnMut(f32),
{
    let dest_dir = bin_dir();
    fs::create_dir_all(&dest_dir).await?;
    let dest = managed_ytdlp_path();
    let tmp = dest.with_extension("download.tmp");
    let mut tmp_guard = TempFileGuard::new(tmp.clone());

    stream_url_to_file(client, download_url, &tmp, 16_000_000, on_progress).await?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let perms = std::fs::Permissions::from_mode(0o755);
        let _ = std::fs::set_permissions(&tmp, perms);
    }

    if fs::try_exists(&dest).await.unwrap_or(false) {
        let _ = fs::remove_file(&dest).await;
    }
    fs::rename(&tmp, &dest).await?;
    tmp_guard.disarm();
    invalidate_binary_caches();
    Ok(dest)
}

/// On Windows, if `ffmpeg` is not installed anywhere, stream-download a static `ffmpeg.exe`
/// release zip from GitHub (`BtbN/FFmpeg-Builds`) to a temporary file and stream-extract
/// only `ffmpeg.exe` into `%APPDATA%\ValsYoutubeDownloader\bin\` with minimal RAM usage.
pub async fn ensure_ffmpeg_available<F>(client: &Client, mut on_progress: F) -> Result<PathBuf>
where
    F: FnMut(f32, bool),
{
    if let Some(existing) = resolve_ffmpeg_path() {
        return Ok(existing);
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = (client, &mut on_progress);
        return Err(anyhow!(
            "FFmpeg not found in PATH. Please install ffmpeg via your package manager."
        ));
    }

    #[cfg(target_os = "windows")]
    {
        let dest_dir = bin_dir();
        fs::create_dir_all(&dest_dir).await?;
        let dest = managed_ffmpeg_path();
        let tmp_zip = dest_dir.join("ffmpeg-download.zip.tmp");
        let _zip_guard = TempFileGuard::new(tmp_zip.clone());

        let url = "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl.zip";
        stream_url_to_file(client, url, &tmp_zip, 95_000_000, |pct| {
            on_progress(pct, false);
        })
        .await
        .context("Failed to download portable FFmpeg")?;

        on_progress(1.0, true);

        let dest_clone = dest.clone();
        let zip_clone = tmp_zip.clone();
        tokio::task::spawn_blocking(move || {
            extract_single_file_from_zip_file(&zip_clone, "ffmpeg.exe", &dest_clone)
        })
        .await
        .context("FFmpeg extraction task panicked")??;

        invalidate_binary_caches();
        Ok(dest)
    }
}

/// Ensure at least one JS runtime (`deno`, `node`, or `bun`) is available for yt-dlp YouTube EJS.
/// If none is found on Windows, automatically stream-downloads portable `deno.exe` into `%APPDATA%\ValsYoutubeDownloader\bin\`.
pub async fn ensure_js_runtime_available<F>(client: &Client, on_progress: F) -> Result<()>
where
    F: FnMut(f32),
{
    if detect_js_runtime().is_some() {
        return Ok(());
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = (client, on_progress);
        return Ok(());
    }

    #[cfg(target_os = "windows")]
    {
        let dest_dir = bin_dir();
        fs::create_dir_all(&dest_dir).await?;
        let dest = managed_deno_path();
        let tmp_zip = dest_dir.join("deno-download.zip.tmp");
        let _zip_guard = TempFileGuard::new(tmp_zip.clone());

        let url = "https://github.com/denoland/deno/releases/latest/download/deno-x86_64-pc-windows-msvc.zip";
        stream_url_to_file(client, url, &tmp_zip, 45_000_000, on_progress)
            .await
            .context("Failed to download portable Deno runtime")?;

        let dest_clone = dest.clone();
        let zip_clone = tmp_zip.clone();
        tokio::task::spawn_blocking(move || {
            extract_single_file_from_zip_file(&zip_clone, "deno.exe", &dest_clone)
        })
        .await
        .context("Deno extraction task panicked")??;

        invalidate_binary_caches();
        Ok(())
    }
}

#[cfg(target_os = "windows")]
fn extract_single_file_from_zip_file(
    zip_path: &Path,
    target_name: &str,
    dest: &Path,
) -> Result<()> {
    let zip_file = std::fs::File::open(zip_path)?;
    let mut archive = zip::ZipArchive::new(zip_file)?;
    let suffix = format!("/{target_name}");

    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        let name = entry.name();
        if name.ends_with(&suffix) || name == target_name {
            let tmp = dest.with_extension("extract.tmp");
            let mut tmp_guard = TempFileGuard::new(tmp.clone());

            let out_file = std::fs::File::create(&tmp)?;
            let mut writer = std::io::BufWriter::with_capacity(IO_BUF_CAPACITY, out_file);
            std::io::copy(&mut entry, &mut writer)?;
            std::io::Write::flush(&mut writer)?;
            drop(writer);

            if dest.exists() {
                let _ = std::fs::remove_file(dest);
            }
            std::fs::rename(&tmp, dest)?;
            tmp_guard.disarm();
            return Ok(());
        }
    }
    Err(anyhow!("{target_name} not found in archive"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ytdlp_calver_versions() {
        assert_eq!(parse_version("2026.11.15"), vec![2026, 11, 15]);
        assert_eq!(parse_version("v2026.12.01"), vec![2026, 12, 1]);
        assert!(parse_version("2026.12.01") > parse_version("2026.11.15"));
    }

    #[test]
    fn temp_file_guard_cleans_up_on_drop_unless_disarmed() {
        let dir = std::env::temp_dir();
        let p1 = dir.join("vyd_test_guard_cleanup.tmp");
        let p2 = dir.join("vyd_test_guard_keep.tmp");
        std::fs::write(&p1, b"x").unwrap();
        std::fs::write(&p2, b"y").unwrap();

        {
            let _g1 = TempFileGuard::new(p1.clone());
            let mut g2 = TempFileGuard::new(p2.clone());
            g2.disarm();
        }

        assert!(!p1.exists());
        assert!(p2.exists());
        let _ = std::fs::remove_file(&p2);
    }
}
