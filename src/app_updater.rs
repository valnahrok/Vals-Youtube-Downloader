use std::borrow::Cow;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow};
use futures_util::StreamExt;
use reqwest::{Client, Response, Url};
use serde::Deserialize;
use tokio::io::{AsyncWriteExt, BufWriter};

use crate::settings::Language;

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

const GITHUB_LATEST_RELEASE_URL: &str =
    "https://api.github.com/repos/valnahrok/Vals-Youtube-Downloader/releases/latest";
const UPDATE_USER_AGENT: &str = concat!("VYTD/", env!("CARGO_PKG_VERSION"));
const MAX_RELEASE_JSON_BYTES: usize = 512 * 1024;
const MAX_CHECKSUMS_BYTES: usize = 64 * 1024;
const MAX_INSTALLER_BYTES: u64 = 128 * 1024 * 1024;
const MIN_INSTALLER_BYTES: u64 = 1024;
const IO_BUF_CAPACITY: usize = 64 * 1024;
const PROGRESS_EMIT_INTERVAL: Duration = Duration::from_millis(50);
const TEMP_DIR_PREFIX: &str = "vytd-update-";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateReleaseInfo {
    pub version: String,
    pub release_notes: String,
    pub installer_name: String,
    pub installer_url: String,
    pub installer_size: u64,
    pub checksums_url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GitHubRelease {
    tag_name: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GitHubAsset>,
}

#[derive(Debug, Deserialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

/// RAII guard that removes a temporary update staging directory on error or task cancellation
/// unless explicitly disarmed after verification succeeds.
struct TempDirGuard {
    path: Option<PathBuf>,
}

impl TempDirGuard {
    const fn new(path: PathBuf) -> Self {
        Self { path: Some(path) }
    }

    fn disarm(&mut self) {
        self.path = None;
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        if let Some(path) = self.path.take() {
            let _ = fs::remove_dir_all(path);
        }
    }
}

fn has_exe_extension(name: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
}

/// Strips bold (`**`) and inline-code (`` ` ``) markdown markers in a single pass,
/// borrowing directly with zero allocation when no markers are present.
pub fn strip_inline_markdown(input: &str) -> Cow<'_, str> {
    if !input.contains('`') && !input.contains("**") {
        return Cow::Borrowed(input);
    }
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '`' {
            continue;
        }
        if ch == '*' && chars.peek() == Some(&'*') {
            chars.next();
            continue;
        }
        out.push(ch);
    }
    Cow::Owned(out)
}

/// Validates that a download URL strictly uses HTTPS and points to an official GitHub host.
pub fn is_trusted_github_download_url(raw: &str) -> bool {
    let Ok(parsed) = Url::parse(raw) else {
        return false;
    };
    if parsed.scheme() != "https" {
        return false;
    }
    let Some(host) = parsed.host_str() else {
        return false;
    };
    matches!(
        host.to_ascii_lowercase().as_str(),
        "github.com"
            | "objects.githubusercontent.com"
            | "release-assets.githubusercontent.com"
            | "github-releases.githubusercontent.com"
    )
}

fn is_trusted_github_api_url(raw: &str) -> bool {
    let Ok(parsed) = Url::parse(raw) else {
        return false;
    };
    parsed.scheme() == "https"
        && parsed
            .host_str()
            .is_some_and(|h| h.eq_ignore_ascii_case("api.github.com"))
}

/// Sanitizes an installer asset name into a safe leaf `.exe` filename, falling back cleanly
/// if the remote name contains traversal patterns or unexpected characters.
fn sanitize_installer_filename(raw_name: &str, version: &str) -> String {
    let leaf = Path::new(raw_name)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    let cleaned: String = leaf
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        .collect();
    if !cleaned.is_empty()
        && !cleaned.starts_with('.')
        && !cleaned.contains("..")
        && has_exe_extension(&cleaned)
    {
        cleaned
    } else {
        format!("VYTD_{version}_x64.exe")
    }
}

/// Parses a semantic version like `v1.2.3`, `1.2.3`, or `1.2` into `(major, minor, patch)`.
/// Returns `None` for non-version tags (e.g. `"release"`).
pub fn parse_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let trimmed = raw.trim();
    let stripped = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);
    let core = stripped.split(['-', '+']).next()?.trim();
    if core.is_empty() {
        return None;
    }
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

/// Formats a byte size cleanly for the update UI (e.g. `7.3 MB`), or `None` when unknown (`0`).
#[allow(clippy::cast_precision_loss)]
pub fn format_bytes_mb(bytes: u64) -> Option<String> {
    if bytes == 0 {
        return None;
    }
    let mb = bytes as f64 / (1024.0 * 1024.0);
    Some(format!("{mb:.1} MB"))
}

async fn read_bounded_response(resp: Response, max_bytes: usize) -> Result<Vec<u8>> {
    if let Some(declared) = resp.content_length()
        && declared > max_bytes as u64
    {
        return Err(anyhow!("Response exceeds safety size limit"));
    }
    let initial_cap = resp
        .content_length()
        .and_then(|n| usize::try_from(n).ok())
        .map_or(0, |n| n.min(max_bytes));
    let mut buf = Vec::with_capacity(initial_cap);
    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk?;
        if buf.len().saturating_add(chunk.len()) > max_bytes {
            return Err(anyhow!("Response exceeds safety size limit"));
        }
        buf.extend_from_slice(&chunk);
    }
    Ok(buf)
}

fn sanitize_release_notes(raw: Option<String>) -> String {
    let Some(s) = raw else {
        return String::new();
    };
    if s.contains('\r') {
        s.replace("\r\n", "\n").trim().to_string()
    } else {
        s.trim().to_string()
    }
}

/// Extracts the language-specific section when a release body contains both `## Deutsch` and
/// `## English` headings; otherwise borrows the trimmed notes directly with zero allocation.
pub fn localized_release_notes(notes: &str, lang: Language) -> Cow<'_, str> {
    let trimmed_all = notes.trim();
    if !trimmed_all.contains('#') {
        return Cow::Borrowed(trimmed_all);
    }

    let mut en_lines: Vec<&str> = Vec::new();
    let mut de_lines: Vec<&str> = Vec::new();
    let mut active: Option<Language> = None;

    for line in trimmed_all.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('#') {
            let heading = trimmed.trim_start_matches('#').trim().to_ascii_lowercase();
            if matches!(heading.as_str(), "deutsch" | "german" | "de")
                || heading.starts_with("deutsch ")
                || heading.starts_with("neu in ")
            {
                active = Some(Language::De);
                continue;
            }
            if matches!(heading.as_str(), "english" | "englisch" | "en")
                || heading.starts_with("english ")
                || heading.starts_with("what's new")
            {
                active = Some(Language::En);
                continue;
            }
        }
        match active {
            Some(Language::De) => de_lines.push(line),
            Some(Language::En) => en_lines.push(line),
            None => {}
        }
    }

    if !en_lines.is_empty() && !de_lines.is_empty() {
        let chosen = match lang {
            Language::De => de_lines,
            Language::En => en_lines,
        };
        return Cow::Owned(chosen.join("\n").trim().to_string());
    }

    Cow::Borrowed(trimmed_all)
}

/// Extracts a concise single-line preview from release notes for the compact update pill.
/// Prefers the first content/bullet line over generic section headings like `## What's New`.
pub fn release_notes_preview(notes: &str, lang: Language) -> Option<String> {
    let localized = localized_release_notes(notes, lang);
    let mut fallback_heading: Option<String> = None;
    for line in localized.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with('#') {
            if fallback_heading.is_none() {
                let heading = strip_inline_markdown(trimmed.trim_start_matches('#').trim());
                if !heading.is_empty() {
                    fallback_heading = Some(heading.into_owned());
                }
            }
            continue;
        }
        let cleaned = strip_inline_markdown(trimmed.trim_start_matches(['-', '*', '•']).trim());
        if !cleaned.is_empty() {
            return Some(cleaned.into_owned());
        }
    }
    fallback_heading
}

/// Formats a stored ISO date (`YYYY-MM-DD`) for display according to the active app language:
/// German uses `DD.MM.YYYY`, English borrows `YYYY-MM-DD` with zero allocation.
pub fn format_display_date(iso_date: &str, lang: Language) -> Cow<'_, str> {
    if lang == Language::De {
        let bytes = iso_date.as_bytes();
        if bytes.len() == 10
            && bytes[4] == b'-'
            && bytes[7] == b'-'
            && bytes
                .iter()
                .enumerate()
                .all(|(i, b)| i == 4 || i == 7 || b.is_ascii_digit())
        {
            return Cow::Owned(format!(
                "{}.{}.{}",
                &iso_date[8..10],
                &iso_date[5..7],
                &iso_date[0..4]
            ));
        }
    }
    Cow::Borrowed(iso_date)
}

/// Checks GitHub Releases for a newer stable release than [`CURRENT_VERSION`].
pub async fn check_for_update(client: &Client) -> Result<Option<UpdateReleaseInfo>> {
    let resp = client
        .get(GITHUB_LATEST_RELEASE_URL)
        .header("User-Agent", UPDATE_USER_AGENT)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .timeout(Duration::from_secs(12))
        .send()
        .await
        .context("GitHub release check failed")?;

    if !resp.status().is_success() {
        return Err(anyhow!("GitHub releases returned HTTP {}", resp.status()));
    }
    if !is_trusted_github_api_url(resp.url().as_str()) {
        return Err(anyhow!("Redirected to untrusted API host"));
    }

    let bytes = read_bounded_response(resp, MAX_RELEASE_JSON_BYTES).await?;
    let release: GitHubRelease =
        serde_json::from_slice(&bytes).context("Invalid GitHub release payload")?;

    Ok(select_update_from_release(&release, CURRENT_VERSION))
}

fn select_update_from_release(
    release: &GitHubRelease,
    current_version: &str,
) -> Option<UpdateReleaseInfo> {
    if release.draft || release.prerelease {
        return None;
    }
    let current = parse_semver(current_version)?;
    let parsed = parse_semver(&release.tag_name)?;
    if parsed <= current {
        return None;
    }

    let version = format!("{}.{}.{}", parsed.0, parsed.1, parsed.2);
    let expected_versioned = format!("VYTD_{version}_x64.exe");

    // Prefer exact `VYTD_<version>_x64.exe`, then any `VYTD_*_x64.exe`, then legacy `*Setup*.exe`
    let installer = release
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case(&expected_versioned))
        .or_else(|| {
            release.assets.iter().find(|a| {
                let lower = a.name.to_ascii_lowercase();
                lower.starts_with("vytd_") && lower.ends_with("_x64.exe")
            })
        })
        .or_else(|| {
            release.assets.iter().find(|a| {
                has_exe_extension(&a.name) && a.name.to_ascii_lowercase().contains("setup")
            })
        })?;

    if !is_trusted_github_download_url(&installer.browser_download_url) {
        return None;
    }
    if installer.size > MAX_INSTALLER_BYTES
        || (installer.size > 0 && installer.size < MIN_INSTALLER_BYTES)
    {
        return None;
    }

    let checksums_url = release
        .assets
        .iter()
        .find(|a| {
            a.name.eq_ignore_ascii_case("sha256sums.txt")
                || a.name.eq_ignore_ascii_case("sha256sums")
        })
        .map(|a| a.browser_download_url.clone())
        .filter(|u| is_trusted_github_download_url(u));

    Some(UpdateReleaseInfo {
        version,
        release_notes: sanitize_release_notes(release.body.clone()),
        installer_name: installer.name.clone(),
        installer_url: installer.browser_download_url.clone(),
        installer_size: installer.size,
        checksums_url,
    })
}

/// Parses a standard `SHA256SUMS.txt` (`<64-hex>  <filename>`) and extracts the digest for `asset_name`.
pub fn parse_sha256_for_asset(content: &str, asset_name: &str) -> Option<String> {
    for raw_line in content.lines() {
        let line = raw_line.trim().trim_start_matches('\u{feff}');
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split_whitespace();
        let Some(hash) = parts.next() else {
            continue;
        };
        let Some(file_part) = parts.next() else {
            continue;
        };
        let clean_name = file_part
            .trim_start_matches('*')
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(file_part);
        if clean_name.eq_ignore_ascii_case(asset_name)
            && hash.len() == 64
            && hash.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

async fn fetch_expected_sha256(client: &Client, cs_url: &str, asset_name: &str) -> Result<String> {
    if !is_trusted_github_download_url(cs_url) {
        return Err(anyhow!("Untrusted checksum URL"));
    }
    let cs_resp = client
        .get(cs_url)
        .header("User-Agent", UPDATE_USER_AGENT)
        .timeout(Duration::from_secs(15))
        .send()
        .await
        .context("Failed to download SHA256SUMS.txt")?;
    if !cs_resp.status().is_success() {
        return Err(anyhow!("SHA256SUMS.txt returned HTTP {}", cs_resp.status()));
    }
    if !is_trusted_github_download_url(cs_resp.url().as_str()) {
        return Err(anyhow!("Checksum redirect to untrusted host"));
    }
    let cs_bytes = read_bounded_response(cs_resp, MAX_CHECKSUMS_BYTES).await?;
    let cs_text = String::from_utf8_lossy(&cs_bytes);
    parse_sha256_for_asset(&cs_text, asset_name)
        .ok_or_else(|| anyhow!("Missing valid SHA-256 entry for {asset_name}"))
}

/// Downloads the installer to a dedicated temporary directory, verifies the Windows PE header,
/// enforces the size cap, verifies the SHA-256 digest whenever `SHA256SUMS.txt` is published,
/// and reports throttled download progress (`0.0..=1.0`) via `on_progress`.
pub async fn download_and_verify_installer<F>(
    client: &Client,
    info: &UpdateReleaseInfo,
    mut on_progress: F,
) -> Result<PathBuf>
where
    F: FnMut(f32),
{
    if !is_trusted_github_download_url(&info.installer_url) {
        return Err(anyhow!("Untrusted installer download URL"));
    }

    on_progress(0.0);

    let expected_sha256 = match info.checksums_url.as_deref() {
        Some(cs_url) => Some(fetch_expected_sha256(client, cs_url, &info.installer_name).await?),
        None => None,
    };

    let update_dir = std::env::temp_dir().join(format!(
        "{}{}-{}",
        TEMP_DIR_PREFIX,
        info.version,
        std::process::id()
    ));
    tokio::fs::create_dir_all(&update_dir)
        .await
        .context("Failed to create temporary update folder")?;
    let mut dir_guard = TempDirGuard::new(update_dir.clone());

    let target_name = sanitize_installer_filename(&info.installer_name, &info.version);
    let installer_path = update_dir.join(target_name);

    let resp = client
        .get(&info.installer_url)
        .header("User-Agent", UPDATE_USER_AGENT)
        .timeout(Duration::from_secs(120))
        .send()
        .await
        .context("Installer download failed")?;
    if !resp.status().is_success() {
        return Err(anyhow!("Download returned HTTP {}", resp.status()));
    }
    if !is_trusted_github_download_url(resp.url().as_str()) {
        return Err(anyhow!("Redirected to an untrusted host"));
    }
    if let Some(declared) = resp.content_length() {
        if declared > MAX_INSTALLER_BYTES {
            return Err(anyhow!("Installer exceeds maximum size limit"));
        }
        if info.installer_size > 0 && declared != info.installer_size {
            return Err(anyhow!("Installer size does not match GitHub release"));
        }
    }

    let total_expected = resp
        .content_length()
        .or_else(|| (info.installer_size > 0).then_some(info.installer_size))
        .unwrap_or(8_000_000)
        .max(1);

    let file = tokio::fs::File::create(&installer_path).await?;
    let mut writer = BufWriter::with_capacity(IO_BUF_CAPACITY, file);
    let mut hasher = Sha256::new();
    let mut stream = resp.bytes_stream();
    let mut total_written: u64 = 0;
    let mut magic = [0u8; 2];
    let mut magic_filled = 0usize;
    let mut last_emit: Option<Instant> = None;

    while let Some(chunk) = stream.next().await {
        let chunk = chunk?;
        let n = chunk.len();
        total_written = total_written.saturating_add(n as u64);
        if total_written > MAX_INSTALLER_BYTES {
            return Err(anyhow!("Installer exceeds maximum size limit"));
        }
        if magic_filled < 2 {
            let take = (2 - magic_filled).min(n);
            magic[magic_filled..magic_filled + take].copy_from_slice(&chunk[..take]);
            magic_filled += take;
        }
        hasher.update(&chunk);
        writer.write_all(&chunk).await?;

        if last_emit.is_none_or(|t| t.elapsed() >= PROGRESS_EMIT_INTERVAL) {
            let frac = ((total_written as f32 / total_expected as f32) * 0.95).clamp(0.0, 0.95);
            on_progress(frac);
            last_emit = Some(Instant::now());
        }
    }
    writer.flush().await?;
    drop(writer);

    if total_written < MIN_INSTALLER_BYTES || magic != *b"MZ" {
        return Err(anyhow!("Downloaded file is not a valid Windows installer"));
    }

    if info.installer_size > 0 && total_written != info.installer_size {
        return Err(anyhow!("Downloaded file size differs from GitHub release"));
    }

    let actual_hash = hasher.finalize_hex();
    if let Some(expected) = expected_sha256
        && actual_hash != expected
    {
        return Err(anyhow!("SHA-256 checksum mismatch"));
    }

    on_progress(1.0);
    dir_guard.disarm();
    Ok(installer_path)
}

/// Launches the verified Inno Setup installer elevated via Win32 `ShellExecuteW` (`runas`)
/// in `/VERYSILENT` mode with `/LaunchApp=1` so no wizard or progress window is shown and
/// the updated app automatically restarts upon completion.
pub fn launch_silent_installer(installer_path: &Path) -> Result<()> {
    if !installer_path.is_file()
        || !installer_path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(has_exe_extension)
    {
        return Err(anyhow!("Invalid installer executable path"));
    }

    #[cfg(target_os = "windows")]
    {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::UI::Shell::ShellExecuteW;

        const SW_HIDE: i32 = 0;

        let to_wide =
            |s: &OsStr| -> Vec<u16> { s.encode_wide().chain(std::iter::once(0)).collect() };

        let verb = to_wide(OsStr::new("runas"));
        let file = to_wide(installer_path.as_os_str());
        let params = to_wide(OsStr::new(
            "/VERYSILENT /SUPPRESSMSGBOXES /CLOSEAPPLICATIONS /FORCECLOSEAPPLICATIONS /NORESTART /LaunchApp=1",
        ));

        let ret = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                verb.as_ptr(),
                file.as_ptr(),
                params.as_ptr(),
                std::ptr::null(),
                SW_HIDE,
            )
        };

        // Per Win32 docs, ShellExecuteW returns a value > 32 on success.
        let code = ret as isize;
        if code <= 32 {
            return Err(anyhow!("Failed to launch installer (Win32 code {code})"));
        }
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = installer_path;
        Err(anyhow!(
            "Automatic installation is only supported on Windows"
        ))
    }
}

/// Cleans up leftover temporary update download folders from previous sessions.
/// Skips symlinks/reparse points for safety.
pub fn cleanup_stale_update_dirs() {
    let temp = std::env::temp_dir();
    let Ok(entries) = fs::read_dir(&temp) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        if name_str.starts_with(TEMP_DIR_PREFIX)
            && entry
                .file_type()
                .is_ok_and(|ft| !ft.is_symlink() && ft.is_dir())
        {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

// --- Zero-dependency FIPS 180-4 SHA-256 implementation ---

struct Sha256 {
    state: [u32; 8],
    buffer: [u8; 64],
    buffer_len: usize,
    total_bits: u64,
}

impl Sha256 {
    const K: [u32; 64] = [
        0x428a_2f98,
        0x7137_4491,
        0xb5c0_fbcf,
        0xe9b5_dba5,
        0x3956_c25b,
        0x59f1_11f1,
        0x923f_82a4,
        0xab1c_5ed5,
        0xd807_aa98,
        0x1283_5b01,
        0x2431_85be,
        0x550c_7dc3,
        0x72be_5d74,
        0x80de_b1fe,
        0x9bdc_06a7,
        0xc19b_f174,
        0xe49b_69c1,
        0xefbe_4786,
        0x0fc1_9dc6,
        0x240c_a1cc,
        0x2de9_2c6f,
        0x4a74_84aa,
        0x5cb0_a9dc,
        0x76f9_88da,
        0x983e_5152,
        0xa831_c66d,
        0xb003_27c8,
        0xbf59_7fc7,
        0xc6e0_0bf3,
        0xd5a7_9147,
        0x06ca_6351,
        0x1429_2967,
        0x27b7_0a85,
        0x2e1b_2138,
        0x4d2c_6dfc,
        0x5338_0d13,
        0x650a_7354,
        0x766a_0abb,
        0x81c2_c92e,
        0x9272_2c85,
        0xa2bf_e8a1,
        0xa81a_664b,
        0xc24b_8b70,
        0xc76c_51a3,
        0xd192_e819,
        0xd699_0624,
        0xf40e_3585,
        0x106a_a070,
        0x19a4_c116,
        0x1e37_6c08,
        0x2748_774c,
        0x34b0_bcb5,
        0x391c_0cb3,
        0x4ed8_aa4a,
        0x5b9c_ca4f,
        0x682e_6ff3,
        0x748f_82ee,
        0x78a5_636f,
        0x84c8_7814,
        0x8cc7_0208,
        0x90be_fffa,
        0xa450_6ceb,
        0xbef9_a3f7,
        0xc671_78f2,
    ];

    const fn new() -> Self {
        Self {
            state: [
                0x6a09_e667,
                0xbb67_ae85,
                0x3c6e_f372,
                0xa54f_f53a,
                0x510e_527f,
                0x9b05_688c,
                0x1f83_d9ab,
                0x5be0_cd19,
            ],
            buffer: [0u8; 64],
            buffer_len: 0,
            total_bits: 0,
        }
    }

    fn update(&mut self, mut data: &[u8]) {
        self.total_bits = self
            .total_bits
            .wrapping_add((data.len() as u64).wrapping_mul(8));

        if self.buffer_len > 0 {
            let need = 64 - self.buffer_len;
            let take = need.min(data.len());
            self.buffer[self.buffer_len..self.buffer_len + take].copy_from_slice(&data[..take]);
            self.buffer_len += take;
            data = &data[take..];
            if self.buffer_len == 64 {
                let block = self.buffer;
                self.compress(&block);
                self.buffer_len = 0;
            }
        }

        while data.len() >= 64 {
            let mut block = [0u8; 64];
            block.copy_from_slice(&data[..64]);
            self.compress(&block);
            data = &data[64..];
        }

        if !data.is_empty() {
            self.buffer[..data.len()].copy_from_slice(data);
            self.buffer_len = data.len();
        }
    }

    #[allow(clippy::many_single_char_names)]
    fn compress(&mut self, block: &[u8; 64]) {
        let mut w = [0u32; 64];
        let (chunks, _) = block.as_chunks::<4>();
        for (slot, &chunk) in w.iter_mut().take(16).zip(chunks) {
            *slot = u32::from_be_bytes(chunk);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.state;
        for (&k, &word) in Self::K.iter().zip(&w) {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(k)
                .wrapping_add(word);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        self.state[0] = self.state[0].wrapping_add(a);
        self.state[1] = self.state[1].wrapping_add(b);
        self.state[2] = self.state[2].wrapping_add(c);
        self.state[3] = self.state[3].wrapping_add(d);
        self.state[4] = self.state[4].wrapping_add(e);
        self.state[5] = self.state[5].wrapping_add(f);
        self.state[6] = self.state[6].wrapping_add(g);
        self.state[7] = self.state[7].wrapping_add(h);
    }

    fn finalize_hex(mut self) -> String {
        let bit_len = self.total_bits;
        self.buffer[self.buffer_len] = 0x80;
        self.buffer_len += 1;
        if self.buffer_len > 56 {
            for b in &mut self.buffer[self.buffer_len..64] {
                *b = 0;
            }
            let block = self.buffer;
            self.compress(&block);
            self.buffer = [0u8; 64];
            self.buffer_len = 0;
        }
        for b in &mut self.buffer[self.buffer_len..56] {
            *b = 0;
        }
        self.buffer[56..64].copy_from_slice(&bit_len.to_be_bytes());
        let block = self.buffer;
        self.compress(&block);

        let mut out = String::with_capacity(64);
        for word in self.state {
            use std::fmt::Write;
            let _ = write!(&mut out, "{word:08x}");
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_compares_semver_safely() {
        assert_eq!(parse_semver("1.0.5"), Some((1, 0, 5)));
        assert_eq!(parse_semver("v1.2.3"), Some((1, 2, 3)));
        assert_eq!(parse_semver("V2.4"), Some((2, 4, 0)));
        assert_eq!(parse_semver("release"), None);
        assert_eq!(parse_semver("v1.2.3.4"), None);

        assert!(parse_semver("v1.0.6") > parse_semver("1.0.5"));
        assert!(parse_semver("v1.1.0") > parse_semver("1.0.5"));
        assert!(parse_semver("v2.0.0") > parse_semver("1.9.9"));
        assert_eq!(parse_semver("v1.0.5"), parse_semver("1.0.5"));
        assert!(parse_semver("v1.1.9") < parse_semver("1.2.0"));
    }

    #[test]
    fn validates_trusted_github_download_and_api_urls() {
        assert!(is_trusted_github_download_url(
            "https://github.com/valnahrok/Vals-Youtube-Downloader/releases/download/v1.0.6/VYTD_1.0.6_x64.exe"
        ));
        assert!(is_trusted_github_download_url(
            "https://objects.githubusercontent.com/github-production-release-asset/12345"
        ));
        assert!(!is_trusted_github_download_url(
            "http://github.com/valnahrok/Vals-Youtube-Downloader/releases/download/v1.0.6/VYTD_1.0.6_x64.exe"
        ));
        assert!(!is_trusted_github_download_url(
            "https://evil.example.com/VYTD_1.0.6_x64.exe"
        ));
        assert!(is_trusted_github_api_url(GITHUB_LATEST_RELEASE_URL));
        assert!(!is_trusted_github_api_url(
            "https://evil.example.com/latest"
        ));
    }

    #[test]
    fn sanitizes_installer_filenames_against_traversal() {
        assert_eq!(
            sanitize_installer_filename("VYTD_1.0.6_x64.exe", "1.0.6"),
            "VYTD_1.0.6_x64.exe"
        );
        assert_eq!(
            sanitize_installer_filename("../../evil.exe", "1.0.6"),
            "evil.exe"
        );
        assert_eq!(
            sanitize_installer_filename("..exe", "1.0.6"),
            "VYTD_1.0.6_x64.exe"
        );
        assert_eq!(
            sanitize_installer_filename("not_an_exe.bat", "1.0.6"),
            "VYTD_1.0.6_x64.exe"
        );
    }

    #[test]
    fn computes_nist_sha256_vectors_accurately() {
        let h_empty = Sha256::new().finalize_hex();
        assert_eq!(
            h_empty,
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );

        let mut h_abc = Sha256::new();
        h_abc.update(b"abc");
        assert_eq!(
            h_abc.finalize_hex(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );

        let mut h_multi = Sha256::new();
        h_multi.update(b"abcdbcdecdefdefgefghfghighijhijk");
        h_multi.update(b"ijkljklmklmnlmnomnopnopq");
        assert_eq!(
            h_multi.finalize_hex(),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn parses_sha256sums_and_selects_valid_release() {
        let sums = "\u{feff}BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD  VYTD_1.1.0_x64.exe\n";
        assert_eq!(
            parse_sha256_for_asset(sums, "VYTD_1.1.0_x64.exe").as_deref(),
            Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
        );

        let rel = GitHubRelease {
            tag_name: "v1.1.0".to_string(),
            body: Some("## What's New\r\n- **Silent** `Auto-Update`\r\n- Performance boost".to_string()),
            draft: false,
            prerelease: false,
            assets: vec![
                GitHubAsset {
                    name: "VYTD_1.1.0_x64.exe".to_string(),
                    browser_download_url: "https://github.com/valnahrok/Vals-Youtube-Downloader/releases/download/v1.1.0/VYTD_1.1.0_x64.exe".to_string(),
                    size: 7_500_000,
                },
                GitHubAsset {
                    name: "SHA256SUMS.txt".to_string(),
                    browser_download_url: "https://github.com/valnahrok/Vals-Youtube-Downloader/releases/download/v1.1.0/SHA256SUMS.txt".to_string(),
                    size: 84,
                },
            ],
        };
        let picked = select_update_from_release(&rel, "1.0.5").expect("should select v1.1.0");
        assert_eq!(picked.version, "1.1.0");
        assert_eq!(picked.installer_name, "VYTD_1.1.0_x64.exe");
        assert!(picked.checksums_url.is_some());
        assert_eq!(
            release_notes_preview(&picked.release_notes, Language::En).as_deref(),
            Some("Silent Auto-Update")
        );
    }

    #[test]
    fn extracts_localized_release_notes_for_de_and_en() {
        let bilingual = "## Deutsch\n- Neuer Auto-Updater\n- Schnellerer Start\n\n## English\n- New Auto-Updater\n- Faster Startup";
        assert_eq!(
            localized_release_notes(bilingual, Language::De),
            "- Neuer Auto-Updater\n- Schnellerer Start"
        );
        assert_eq!(
            localized_release_notes(bilingual, Language::En),
            "- New Auto-Updater\n- Faster Startup"
        );
        assert_eq!(
            release_notes_preview(bilingual, Language::De).as_deref(),
            Some("Neuer Auto-Updater")
        );
        assert_eq!(
            release_notes_preview(bilingual, Language::En).as_deref(),
            Some("New Auto-Updater")
        );
    }

    #[test]
    fn temp_dir_guard_removes_dir_unless_disarmed() {
        let base = std::env::temp_dir();
        let d1 = base.join("vytd_test_dir_guard_cleanup");
        let d2 = base.join("vytd_test_dir_guard_keep");
        let _ = fs::create_dir_all(&d1);
        let _ = fs::create_dir_all(&d2);

        {
            let _g1 = TempDirGuard::new(d1.clone());
            let mut g2 = TempDirGuard::new(d2.clone());
            g2.disarm();
        }

        assert!(!d1.exists());
        assert!(d2.exists());
        let _ = fs::remove_dir_all(&d2);
    }

    #[test]
    fn formats_release_dates_for_de_and_en() {
        assert_eq!(
            format_display_date("2026-12-31", Language::De),
            "31.12.2026"
        );
        let en = format_display_date("2026-12-31", Language::En);
        assert!(matches!(en, Cow::Borrowed("2026-12-31")));
        assert!(matches!(
            format_display_date("invalid", Language::De),
            Cow::Borrowed("invalid")
        ));
        assert!(matches!(
            format_display_date("", Language::De),
            Cow::Borrowed("")
        ));
    }

    #[test]
    fn borrows_zero_copy_for_plain_notes_and_validates_installer_launch_path() {
        let plain = "- Fast English-only release notes";
        assert!(matches!(
            localized_release_notes(plain, Language::De),
            Cow::Borrowed("- Fast English-only release notes")
        ));
        assert!(matches!(
            strip_inline_markdown("Plain line without formatting"),
            Cow::Borrowed("Plain line without formatting")
        ));
        assert_eq!(format_bytes_mb(0), None);
        assert_eq!(format_bytes_mb(1024 * 1024 * 5), Some("5.0 MB".to_string()));
        assert!(launch_silent_installer(Path::new("nonexistent_installer.exe")).is_err());
        assert!(launch_silent_installer(Path::new("Cargo.toml")).is_err());
    }
}
