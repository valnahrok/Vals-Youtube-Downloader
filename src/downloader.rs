use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use flume::{Receiver, Sender};
use gpui::SharedString;
use reqwest::Client;
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::{Mutex, Semaphore};

use crate::app_updater::{
    CachedReleaseNote, UpdateReleaseInfo, check_for_update_and_patchnotes,
    download_and_verify_installer,
};
use crate::i18n::{tr, tr_download_error, tr_fetch_error};
use crate::metadata::{TrackMeta, fetch_thumbnail_image, process_metadata_and_cover};
use crate::platform::{configure_background_command, kill_process_tree};
use crate::settings::{AppSettings, AudioFormat, now_unix_secs};
use crate::updater::{
    YtdlpStatus, YtdlpUpdateState, apply_ytdlp_runtime_args, detect_js_runtime,
    download_ytdlp_binary, ensure_ffmpeg_available, ensure_js_runtime_available,
    fetch_latest_ytdlp_release, get_installed_ytdlp_version, parse_version, resolve_ffmpeg_path,
    resolve_ytdlp_path,
};

const MAX_CONCURRENT_THUMBNAIL_FETCHES: usize = 6;
const MAX_STDERR_LINES: usize = 64;
const PROGRESS_THROTTLE_MS: u64 = 80;
const SINGLE_FETCH_TIMEOUT: Duration = Duration::from_secs(45);
const PLAYLIST_FETCH_TIMEOUT: Duration = Duration::from_secs(90);
const YTDLP_AUTO_CHECK_INTERVAL_SECS: u64 = 24 * 60 * 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadState {
    Fetching,
    Queued,
    Downloading,
    Converting,
    Paused,
    Completed,
    Error,
}

impl DownloadState {
    pub const fn is_active(self) -> bool {
        matches!(
            self,
            Self::Fetching | Self::Queued | Self::Downloading | Self::Converting | Self::Paused
        )
    }

    pub const fn is_finished(self) -> bool {
        matches!(self, Self::Completed | Self::Error)
    }
}

#[derive(Debug, Clone)]
pub struct DownloadItem {
    pub id: SharedString,
    pub url: String,
    pub title: String,
    pub channel: String,
    pub duration: u64,
    pub thumbnail_url: String,
    pub thumbnail: Option<Arc<gpui::RenderImage>>,
    pub state: DownloadState,
    pub progress_percent: f32,
    pub speed: SharedString,
    pub eta: SharedString,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub file_path: String,
    pub error_msg: String,
    /// Snapshot of format/bitrate used for this download so completed rows display accurately.
    pub format: AudioFormat,
    pub bitrate: String,
}

#[derive(Debug, Clone)]
pub enum ManagerCommand {
    Bootstrap,
    UpdateSettings(AppSettings),
    AddUrl(String),
    Pause(SharedString),
    Resume(SharedString),
    StartAll,
    Cancel(SharedString),
    Remove(SharedString),
    CancelAll,
    ClearFinished,
    CheckYtdlpUpdate,
    RunYtdlpUpdate,
    CheckAppUpdate { manual: bool },
    DownloadAppUpdate(UpdateReleaseInfo),
    PumpQueue,
    Shutdown,
}

#[derive(Debug, Clone)]
pub enum ManagerEvent {
    StartupProgress {
        percent: f32,
        status: String,
    },
    StartupFinished {
        ytdlp_version: String,
        checked_at: Option<u64>,
    },
    DownloadUpserted(DownloadItem),
    DownloadsAdded(Vec<DownloadItem>),
    DownloadProgress {
        id: SharedString,
        state: DownloadState,
        progress_percent: f32,
        downloaded_bytes: u64,
        total_bytes: u64,
        speed: SharedString,
        eta: SharedString,
    },
    DownloadRemoved(SharedString),
    DownloadsReplaced(Vec<DownloadItem>),
    ThumbnailReady {
        id: SharedString,
        image: Arc<gpui::RenderImage>,
    },
    YtdlpStatusChanged(YtdlpStatus),
    AppUpdateCheckCompleted {
        release: Option<UpdateReleaseInfo>,
        patchnotes: Option<Vec<CachedReleaseNote>>,
        manual: bool,
        error: Option<String>,
    },
    AppUpdateReady(PathBuf),
    AppUpdateFailed(String),
    Toast(String),
}

struct ActiveControl {
    cancelled: AtomicBool,
    paused: AtomicBool,
    pid: Mutex<Option<u32>>,
}

impl ActiveControl {
    fn new() -> Self {
        Self {
            cancelled: AtomicBool::new(false),
            paused: AtomicBool::new(false),
            pid: Mutex::new(None),
        }
    }

    fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }

    fn is_paused(&self) -> bool {
        self.paused.load(Ordering::Acquire)
    }

    /// Atomically register a spawned child PID unless cancellation/pause already raced ahead.
    /// Returns `false` if the caller should immediately terminate the spawned child.
    async fn try_register_pid(&self, pid: Option<u32>, check_pause: bool) -> bool {
        let mut guard = self.pid.lock().await;
        if self.is_cancelled() || (check_pause && self.is_paused()) {
            *guard = None;
            return false;
        }
        *guard = pid;
        true
    }

    async fn clear_pid(&self) {
        *self.pid.lock().await = None;
    }

    async fn signal_and_kill(&self, cancel: bool) {
        if cancel {
            self.cancelled.store(true, Ordering::Release);
        } else {
            self.paused.store(true, Ordering::Release);
        }
        let pid = *self.pid.lock().await;
        if let Some(pid) = pid {
            kill_process_tree(pid).await;
        }
    }
}

struct EngineState {
    settings: AppSettings,
    downloads: Vec<DownloadItem>,
    meta: HashMap<SharedString, TrackMeta>,
    queue: VecDeque<SharedString>,
    active_ids: HashSet<SharedString>,
    controls: HashMap<SharedString, Arc<ActiveControl>>,
}

impl EngineState {
    fn get_item_mut(&mut self, id: &str) -> Option<&mut DownloadItem> {
        self.downloads.iter_mut().find(|d| d.id.as_ref() == id)
    }

    fn contains_item(&self, id: &str) -> bool {
        self.downloads.iter().any(|d| d.id.as_ref() == id)
    }
}

pub struct DownloadEngineHandle {
    cmd_tx: Option<Sender<ManagerCommand>>,
    event_rx: Receiver<ManagerEvent>,
    state: Arc<Mutex<EngineState>>,
    runtime: Option<tokio::runtime::Runtime>,
}

impl DownloadEngineHandle {
    pub fn start(initial_settings: AppSettings) -> Self {
        let (cmd_tx, cmd_rx) = flume::unbounded();
        let (event_tx, event_rx) = flume::unbounded();

        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(4)
            .enable_all()
            .thread_name("vyd-worker")
            .build()
            .expect("failed to build tokio runtime");

        let client = Client::builder()
            .user_agent("ValsYoutubeDownloader/1.0 (Mozilla/5.0)")
            .connect_timeout(Duration::from_secs(10))
            .read_timeout(Duration::from_secs(20))
            .tcp_keepalive(Duration::from_secs(30))
            .pool_idle_timeout(Duration::from_secs(60))
            .pool_max_idle_per_host(8)
            .redirect(reqwest::redirect::Policy::limited(10))
            .build()
            .expect("failed to create HTTP client");

        let state = Arc::new(Mutex::new(EngineState {
            settings: initial_settings,
            downloads: Vec::new(),
            meta: HashMap::new(),
            queue: VecDeque::new(),
            active_ids: HashSet::new(),
            controls: HashMap::new(),
        }));

        let counter = Arc::new(AtomicU64::new(0));
        let thumb_sem = Arc::new(Semaphore::new(MAX_CONCURRENT_THUMBNAIL_FETCHES));
        let cmd_tx_loop = cmd_tx.clone();
        let state_loop = Arc::clone(&state);

        runtime.spawn(async move {
            while let Ok(cmd) = cmd_rx.recv_async().await {
                match cmd {
                    ManagerCommand::Shutdown => {
                        shutdown_all_controls(&state_loop).await;
                        break;
                    }
                    ManagerCommand::Bootstrap => {
                        let st = Arc::clone(&state_loop);
                        let cl = client.clone();
                        let tx = event_tx.clone();
                        tokio::spawn(async move {
                            run_bootstrap(st, cl, tx).await;
                        });
                    }
                    ManagerCommand::UpdateSettings(new_settings) => {
                        let should_pump = {
                            let mut guard = state_loop.lock().await;
                            let old_max = guard.settings.max_concurrent_downloads;
                            let new_max = new_settings.max_concurrent_downloads;
                            guard.settings = new_settings;
                            drop(guard);
                            new_max > old_max
                        };
                        if should_pump {
                            pump_queue(
                                Arc::clone(&state_loop),
                                client.clone(),
                                event_tx.clone(),
                                cmd_tx_loop.clone(),
                            )
                            .await;
                        }
                    }
                    ManagerCommand::PumpQueue => {
                        pump_queue(
                            Arc::clone(&state_loop),
                            client.clone(),
                            event_tx.clone(),
                            cmd_tx_loop.clone(),
                        )
                        .await;
                    }
                    ManagerCommand::AddUrl(raw_url) => {
                        let url = raw_url.trim().to_string();
                        if !is_supported_youtube_url(&url) {
                            let lang = state_loop.lock().await.settings.language;
                            let _ = event_tx
                                .send(ManagerEvent::Toast(tr("invalid_url", lang).to_string()));
                            continue;
                        }

                        let seq = counter.fetch_add(1, Ordering::Relaxed) + 1;
                        let dl_id = SharedString::from(format!("dl_{seq}"));
                        let control = Arc::new(ActiveControl::new());

                        let item = {
                            let mut guard = state_loop.lock().await;
                            let lang = guard.settings.language;
                            let item = DownloadItem {
                                id: dl_id.clone(),
                                url: url.clone(),
                                title: tr("loading_details", lang).to_string(),
                                channel: String::new(),
                                duration: 0,
                                thumbnail_url: String::new(),
                                thumbnail: None,
                                state: DownloadState::Fetching,
                                progress_percent: 0.0,
                                speed: SharedString::new_static("N/A"),
                                eta: SharedString::new_static("00:00"),
                                downloaded_bytes: 0,
                                total_bytes: 0,
                                file_path: String::new(),
                                error_msg: String::new(),
                                format: guard.settings.audio_format,
                                bitrate: guard.settings.bitrate.clone(),
                            };
                            guard.downloads.push(item.clone());
                            guard.controls.insert(dl_id.clone(), Arc::clone(&control));
                            item
                        };

                        let _ = event_tx.send(ManagerEvent::DownloadUpserted(item));

                        let st = Arc::clone(&state_loop);
                        let cl = client.clone();
                        let tx = event_tx.clone();
                        let c_tx = cmd_tx_loop.clone();
                        let cnt = Arc::clone(&counter);
                        let sem = Arc::clone(&thumb_sem);
                        tokio::spawn(async move {
                            fetch_info_task(dl_id, url, control, st, cl, tx, c_tx, cnt, sem).await;
                        });
                    }
                    ManagerCommand::Pause(id) => {
                        pause_download(&id, Arc::clone(&state_loop), event_tx.clone()).await;
                    }
                    ManagerCommand::Resume(id) => {
                        resume_download(
                            &id,
                            Arc::clone(&state_loop),
                            event_tx.clone(),
                            cmd_tx_loop.clone(),
                        )
                        .await;
                    }
                    ManagerCommand::StartAll => {
                        start_all_downloads(
                            Arc::clone(&state_loop),
                            event_tx.clone(),
                            cmd_tx_loop.clone(),
                        )
                        .await;
                    }
                    ManagerCommand::Cancel(id) => {
                        cancel_download(
                            &id,
                            Arc::clone(&state_loop),
                            event_tx.clone(),
                            cmd_tx_loop.clone(),
                        )
                        .await;
                    }
                    ManagerCommand::Remove(id) => {
                        remove_download(
                            &id,
                            Arc::clone(&state_loop),
                            event_tx.clone(),
                            cmd_tx_loop.clone(),
                        )
                        .await;
                    }
                    ManagerCommand::CancelAll => {
                        cancel_all_downloads(
                            Arc::clone(&state_loop),
                            event_tx.clone(),
                            cmd_tx_loop.clone(),
                        )
                        .await;
                    }
                    ManagerCommand::ClearFinished => {
                        clear_finished(Arc::clone(&state_loop), event_tx.clone()).await;
                    }
                    ManagerCommand::CheckYtdlpUpdate => {
                        let cl = client.clone();
                        let tx = event_tx.clone();
                        tokio::spawn(async move {
                            run_ytdlp_update_flow(cl, tx, true).await;
                        });
                    }
                    ManagerCommand::RunYtdlpUpdate => {
                        let cl = client.clone();
                        let tx = event_tx.clone();
                        tokio::spawn(async move {
                            run_ytdlp_update_flow(cl, tx, false).await;
                        });
                    }
                    ManagerCommand::CheckAppUpdate { manual } => {
                        let cl = client.clone();
                        let tx = event_tx.clone();
                        tokio::spawn(async move {
                            let (release, patchnotes, error) =
                                match check_for_update_and_patchnotes(&cl).await {
                                    Ok(outcome) => (
                                        outcome.latest_update,
                                        (!outcome.patchnotes.is_empty())
                                            .then_some(outcome.patchnotes),
                                        None,
                                    ),
                                    Err(err) => (None, None, Some(err.to_string())),
                                };
                            let _ = tx.send(ManagerEvent::AppUpdateCheckCompleted {
                                release,
                                patchnotes,
                                manual,
                                error,
                            });
                        });
                    }
                    ManagerCommand::DownloadAppUpdate(info) => {
                        let cl = client.clone();
                        let tx = event_tx.clone();
                        tokio::spawn(async move {
                            match download_and_verify_installer(&cl, &info).await {
                                Ok(path) => {
                                    let _ = tx.send(ManagerEvent::AppUpdateReady(path));
                                }
                                Err(err) => {
                                    let _ = tx.send(ManagerEvent::AppUpdateFailed(err.to_string()));
                                }
                            }
                        });
                    }
                }
            }
        });

        Self {
            cmd_tx: Some(cmd_tx),
            event_rx,
            state,
            runtime: Some(runtime),
        }
    }

    pub fn send(&self, cmd: ManagerCommand) {
        if let Some(ref tx) = self.cmd_tx {
            let _ = tx.send(cmd);
        }
    }

    pub fn event_rx(&self) -> Receiver<ManagerEvent> {
        self.event_rx.clone()
    }

    /// Gracefully terminate all running `yt-dlp` / `ffmpeg` child processes and shut down the
    /// background Tokio runtime with a bounded timeout so closing the app never leaks processes.
    pub fn shutdown(&mut self) {
        if let Some(tx) = self.cmd_tx.take() {
            let _ = tx.send(ManagerCommand::Shutdown);
        }
        if let Some(runtime) = self.runtime.take() {
            let state = Arc::clone(&self.state);
            runtime.block_on(async move {
                let _ = tokio::time::timeout(
                    Duration::from_millis(1200),
                    shutdown_all_controls(&state),
                )
                .await;
            });
            runtime.shutdown_timeout(Duration::from_millis(500));
        }
    }
}

impl Drop for DownloadEngineHandle {
    fn drop(&mut self) {
        self.shutdown();
    }
}

pub fn is_supported_youtube_url(url: &str) -> bool {
    let u = url.trim();
    let Some(rest) = u
        .strip_prefix("https://")
        .or_else(|| u.strip_prefix("http://"))
    else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host_port = authority.rsplit('@').next().unwrap_or("");
    let host = host_port
        .split(':')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    host == "youtube.com"
        || host.ends_with(".youtube.com")
        || host == "youtu.be"
        || host.ends_with(".youtu.be")
}

async fn shutdown_all_controls(state: &Arc<Mutex<EngineState>>) {
    let controls: Vec<Arc<ActiveControl>> = {
        let mut guard = state.lock().await;
        guard.queue.clear();
        guard.active_ids.clear();
        guard.controls.drain().map(|(_, ctrl)| ctrl).collect()
    };

    futures_util::future::join_all(controls.into_iter().map(|ctrl| async move {
        ctrl.signal_and_kill(true).await;
    }))
    .await;
}

async fn run_bootstrap(
    state: Arc<Mutex<EngineState>>,
    client: Client,
    event_tx: Sender<ManagerEvent>,
) {
    let (lang, last_check, cached_ver) = {
        let guard = state.lock().await;
        (
            guard.settings.language,
            guard.settings.last_ytdlp_check,
            guard.settings.cached_ytdlp_version.clone(),
        )
    };

    let emit_progress = |percent: f32, status: String| {
        let _ = event_tx.send(ManagerEvent::StartupProgress { percent, status });
    };

    let ytdlp_exists = resolve_ytdlp_path().is_some();
    let now = now_unix_secs();
    let check_due = !ytdlp_exists
        || last_check.is_none_or(|ts| now.saturating_sub(ts) >= YTDLP_AUTO_CHECK_INTERVAL_SECS);

    let (current_version, checked_at) = if !check_due
        && let Some(ver) = cached_ver.filter(|v| !v.is_empty() && v != "0.0.0")
    {
        // Fast path: yt-dlp exists and was verified within the last 24h -> zero network & zero PyInstaller unpack!
        (ver, None)
    } else if !check_due {
        emit_progress(15.0, tr("startup_check_ytdlp", lang).to_string());
        let ver = get_installed_ytdlp_version().await;
        (ver, Some(now))
    } else {
        emit_progress(10.0, tr("startup_check_ytdlp", lang).to_string());

        let (mut ver, latest_release) = futures_util::future::join(
            get_installed_ytdlp_version(),
            fetch_latest_ytdlp_release(&client),
        )
        .await;

        let mut check_succeeded = false;
        if let Ok((latest_tag, download_url)) = latest_release {
            let needs_update =
                !ytdlp_exists || parse_version(&latest_tag) > parse_version(&ver) || ver == "0.0.0";

            if needs_update {
                let msg = if ytdlp_exists {
                    tr("startup_update_ytdlp", lang)
                } else {
                    tr("startup_install_ytdlp", lang)
                };
                emit_progress(18.0, msg.to_string());

                let dl_label = format!("yt-dlp {latest_tag}...");
                let res = download_ytdlp_binary(&client, &download_url, |frac| {
                    emit_progress(frac.mul_add(45.0, 20.0), dl_label.clone());
                })
                .await;

                if res.is_ok() {
                    ver = latest_tag;
                    check_succeeded = true;
                    emit_progress(68.0, tr("startup_done", lang).to_string());
                }
            } else {
                check_succeeded = true;
            }
        }

        (ver, check_succeeded.then_some(now))
    };

    if resolve_ffmpeg_path().is_none() {
        emit_progress(72.0, tr("startup_check_ffmpeg", lang).to_string());
        emit_progress(75.0, tr("startup_install_ffmpeg", lang).to_string());
        let install_lbl = tr("startup_install_ffmpeg", lang).to_string();
        let extract_lbl = tr("startup_extract_ffmpeg", lang).to_string();
        let _ = ensure_ffmpeg_available(&client, |frac, extracting| {
            if extracting {
                emit_progress(86.0, extract_lbl.clone());
            } else {
                emit_progress(frac.mul_add(10.0, 75.0), install_lbl.clone());
            }
        })
        .await;
    }

    if detect_js_runtime().is_none() {
        let js_lbl = tr("startup_install_js", lang).to_string();
        emit_progress(88.0, js_lbl.clone());
        let _ = ensure_js_runtime_available(&client, |frac| {
            emit_progress(frac.mul_add(7.0, 88.0), js_lbl.clone());
        })
        .await;
    }

    emit_progress(100.0, tr("startup_init", lang).to_string());

    let _ = event_tx.send(ManagerEvent::StartupFinished {
        ytdlp_version: current_version,
        checked_at,
    });
}

async fn run_ytdlp_update_flow(client: Client, event_tx: Sender<ManagerEvent>, check_only: bool) {
    let current_version = get_installed_ytdlp_version().await;
    let _ = event_tx.send(ManagerEvent::YtdlpStatusChanged(YtdlpStatus {
        state: YtdlpUpdateState::Checking,
        version: current_version.clone(),
        error: String::new(),
    }));

    match fetch_latest_ytdlp_release(&client).await {
        Ok((latest_version, download_url)) => {
            let up_to_date = resolve_ytdlp_path().is_some()
                && parse_version(&current_version) >= parse_version(&latest_version)
                && current_version != "0.0.0";

            if up_to_date {
                let _ = event_tx.send(ManagerEvent::YtdlpStatusChanged(YtdlpStatus {
                    state: YtdlpUpdateState::UpToDate,
                    version: current_version,
                    error: String::new(),
                }));
                return;
            }

            if check_only {
                let _ = event_tx.send(ManagerEvent::YtdlpStatusChanged(YtdlpStatus {
                    state: YtdlpUpdateState::UpdateAvailable,
                    version: latest_version,
                    error: String::new(),
                }));
                return;
            }

            let _ = event_tx.send(ManagerEvent::YtdlpStatusChanged(YtdlpStatus {
                state: YtdlpUpdateState::Updating,
                version: current_version.clone(),
                error: String::new(),
            }));

            match download_ytdlp_binary(&client, &download_url, |_| {}).await {
                Ok(_) => {
                    let _ = event_tx.send(ManagerEvent::YtdlpStatusChanged(YtdlpStatus {
                        state: YtdlpUpdateState::Finished,
                        version: latest_version,
                        error: String::new(),
                    }));
                }
                Err(err) => {
                    let _ = event_tx.send(ManagerEvent::YtdlpStatusChanged(YtdlpStatus {
                        state: YtdlpUpdateState::Error,
                        version: current_version,
                        error: err.to_string(),
                    }));
                }
            }
        }
        Err(err) => {
            let _ = event_tx.send(ManagerEvent::YtdlpStatusChanged(YtdlpStatus {
                state: YtdlpUpdateState::Error,
                version: current_version,
                error: err.to_string(),
            }));
        }
    }
}

/// Spawn a `yt-dlp` metadata command with cancellation-safe PID registration, `kill_on_drop`,
/// and a hard timeout so hung network calls never leak processes.
async fn run_ytdlp_json_command(
    mut cmd: tokio::process::Command,
    control: &ActiveControl,
    timeout: Duration,
) -> Result<std::process::Output, String> {
    cmd.stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    apply_ytdlp_runtime_args(&mut cmd);
    configure_background_command(&mut cmd);

    let child = cmd.spawn().map_err(|e| e.to_string())?;
    let pid = child.id();

    if !control.try_register_pid(pid, false).await {
        if let Some(p) = pid {
            kill_process_tree(p).await;
        }
        return Err("Cancelled".to_string());
    }

    let result = tokio::time::timeout(timeout, child.wait_with_output()).await;
    control.clear_pid().await;

    match result {
        Ok(Ok(output)) => Ok(output),
        Ok(Err(e)) => Err(e.to_string()),
        Err(_) => {
            if let Some(p) = pid {
                kill_process_tree(p).await;
            }
            Err("Metadata request timed out".to_string())
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn fetch_info_task(
    dl_id: SharedString,
    url: String,
    control: Arc<ActiveControl>,
    state: Arc<Mutex<EngineState>>,
    client: Client,
    event_tx: Sender<ManagerEvent>,
    cmd_tx: Sender<ManagerCommand>,
    counter: Arc<AtomicU64>,
    thumb_sem: Arc<Semaphore>,
) {
    if control.is_cancelled() {
        return;
    }

    let Some(ytdlp) = resolve_ytdlp_path() else {
        set_fetch_error(&dl_id, "yt-dlp binary not found", state, event_tx).await;
        return;
    };

    let is_playlist_url = url.contains("playlist?list=");

    // 1. Flat playlist check if URL explicitly targets a playlist
    if is_playlist_url {
        let mut cmd = tokio::process::Command::new(&ytdlp);
        cmd.args([
            "--dump-single-json",
            "--flat-playlist",
            "--no-warnings",
            "--",
            &url,
        ]);

        if let Ok(out) = run_ytdlp_json_command(cmd, &control, PLAYLIST_FETCH_TIMEOUT).await {
            if control.is_cancelled() {
                return;
            }
            if out.status.success()
                && let Ok(json) = serde_json::from_slice::<Value>(&out.stdout)
                && json.get("_type").and_then(|v| v.as_str()) == Some("playlist")
                && let Some(entries) = json.get("entries").and_then(|v| v.as_array())
                && !entries.is_empty()
            {
                handle_playlist_entries(
                    &dl_id,
                    entries,
                    Arc::clone(&state),
                    client.clone(),
                    event_tx.clone(),
                    counter,
                    thumb_sem,
                )
                .await;
                return;
            }
        }
    }

    if control.is_cancelled() {
        return;
    }

    // 2. Single video metadata extraction
    let mut cmd = tokio::process::Command::new(&ytdlp);
    cmd.args([
        "--dump-single-json",
        "--no-playlist",
        "--no-warnings",
        "--",
        &url,
    ]);

    let output = match run_ytdlp_json_command(cmd, &control, SINGLE_FETCH_TIMEOUT).await {
        Ok(o) => o,
        Err(err) => {
            if !control.is_cancelled() {
                set_fetch_error(&dl_id, &err, state, event_tx).await;
            }
            return;
        }
    };

    if control.is_cancelled() {
        return;
    }

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let err_line = stderr
            .lines()
            .rev()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .unwrap_or("yt-dlp failed");
        set_fetch_error(&dl_id, err_line, state, event_tx).await;
        return;
    }

    let json: Value = match serde_json::from_slice(&output.stdout) {
        Ok(v) => v,
        Err(e) => {
            set_fetch_error(&dl_id, &e.to_string(), state, event_tx).await;
            return;
        }
    };

    let title = json
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("Unknown Title")
        .to_string();
    let channel = json
        .get("uploader")
        .or_else(|| json.get("channel"))
        .and_then(|v| v.as_str())
        .unwrap_or("Unknown Creator")
        .to_string();
    let duration = json
        .get("duration")
        .and_then(|v| v.as_u64().or_else(|| v.as_f64().map(|f| f as u64)))
        .unwrap_or(0);
    let thumbnail_url = extract_best_thumbnail(&json);

    let artist = json
        .get("artist")
        .and_then(|v| v.as_str().map(ToOwned::to_owned))
        .or_else(|| {
            json.get("artists").and_then(|v| {
                v.as_array().map(|arr| {
                    arr.iter()
                        .filter_map(|x| x.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                })
            })
        });
    let track = json
        .get("track")
        .and_then(|v| v.as_str().map(ToOwned::to_owned));
    let album = json
        .get("album")
        .and_then(|v| v.as_str().map(ToOwned::to_owned));

    let meta = TrackMeta {
        title: title.clone(),
        uploader: channel.clone(),
        artist,
        track,
        album,
        thumbnail_url: if thumbnail_url.is_empty() {
            None
        } else {
            Some(thumbnail_url.clone())
        },
    };

    let updated_item = {
        let mut guard = state.lock().await;
        guard.controls.remove(&dl_id);
        guard.meta.insert(dl_id.clone(), meta);
        let Some(item) = guard.get_item_mut(&dl_id) else {
            guard.meta.remove(&dl_id);
            return;
        };
        item.title = title;
        item.channel = channel;
        item.duration = duration;
        item.thumbnail_url.clone_from(&thumbnail_url);
        item.state = DownloadState::Queued;
        let copy = item.clone();
        if !guard.queue.iter().any(|x| x == &dl_id) {
            guard.queue.push_back(dl_id.clone());
        }
        drop(guard);
        copy
    };

    let _ = event_tx.send(ManagerEvent::DownloadUpserted(updated_item));

    if !thumbnail_url.is_empty() {
        spawn_thumbnail_fetch(dl_id, thumbnail_url, client, event_tx, state, thumb_sem);
    }

    let _ = cmd_tx.send(ManagerCommand::PumpQueue);
}

#[allow(clippy::too_many_arguments)]
async fn handle_playlist_entries(
    placeholder_id: &SharedString,
    entries: &[Value],
    state: Arc<Mutex<EngineState>>,
    client: Client,
    event_tx: Sender<ManagerEvent>,
    counter: Arc<AtomicU64>,
    thumb_sem: Arc<Semaphore>,
) {
    let mut new_items = Vec::with_capacity(entries.len());
    let mut thumb_jobs = Vec::with_capacity(entries.len());

    {
        let mut guard = state.lock().await;
        guard.downloads.retain(|d| &d.id != placeholder_id);
        guard.controls.remove(placeholder_id);
        guard.meta.remove(placeholder_id);
        let fmt = guard.settings.audio_format;
        let bitrate = guard.settings.bitrate.clone();

        for entry in entries {
            let video_id = entry.get("id").and_then(|v| v.as_str()).filter(|vid| {
                !vid.is_empty()
                    && vid
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
            });
            let video_url = if let Some(vid) = video_id {
                format!("https://www.youtube.com/watch?v={vid}")
            } else if let Some(u) = entry
                .get("url")
                .and_then(|v| v.as_str())
                .filter(|u| is_supported_youtube_url(u))
            {
                u.to_string()
            } else {
                continue;
            };

            let title = entry
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or("Unknown Title")
                .to_string();
            let uploader = entry
                .get("uploader")
                .or_else(|| entry.get("channel"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let duration = entry
                .get("duration")
                .and_then(|v| v.as_u64().or_else(|| v.as_f64().map(|f| f as u64)))
                .unwrap_or(0);
            let thumb = extract_best_thumbnail(entry);

            let seq = counter.fetch_add(1, Ordering::Relaxed) + 1;
            let new_id = SharedString::from(format!("dl_{seq}"));

            let meta = TrackMeta {
                title: title.clone(),
                uploader: uploader.clone(),
                thumbnail_url: if thumb.is_empty() {
                    None
                } else {
                    Some(thumb.clone())
                },
                ..Default::default()
            };

            let item = DownloadItem {
                id: new_id.clone(),
                url: video_url,
                title,
                channel: uploader,
                duration,
                thumbnail_url: thumb.clone(),
                thumbnail: None,
                state: DownloadState::Paused,
                progress_percent: 0.0,
                speed: SharedString::new_static("N/A"),
                eta: SharedString::new_static("00:00"),
                downloaded_bytes: 0,
                total_bytes: 0,
                file_path: String::new(),
                error_msg: String::new(),
                format: fmt,
                bitrate: bitrate.clone(),
            };

            if !thumb.is_empty() {
                thumb_jobs.push((new_id.clone(), thumb));
            }
            guard.meta.insert(new_id, meta);
            guard.downloads.push(item.clone());
            new_items.push(item);
        }
        drop(guard);
    }

    let _ = event_tx.send(ManagerEvent::DownloadRemoved(placeholder_id.clone()));
    if !new_items.is_empty() {
        let _ = event_tx.send(ManagerEvent::DownloadsAdded(new_items));
    }

    for (id, thumb_url) in thumb_jobs {
        spawn_thumbnail_fetch(
            id,
            thumb_url,
            client.clone(),
            event_tx.clone(),
            Arc::clone(&state),
            Arc::clone(&thumb_sem),
        );
    }
}

fn extract_best_thumbnail(json: &Value) -> String {
    if let Some(t) = json.get("thumbnail").and_then(|v| v.as_str())
        && !t.is_empty()
    {
        return t.to_string();
    }
    if let Some(arr) = json.get("thumbnails").and_then(|v| v.as_array()) {
        // Prefer a compact medium-res thumbnail (~320-480px wide) to save bandwidth & decode time
        let preferred = arr.iter().rev().find(|t| {
            let w = t.get("width").and_then(Value::as_u64).unwrap_or(0);
            (240..=640).contains(&w)
                && t.get("url")
                    .and_then(Value::as_str)
                    .is_some_and(|u| !u.is_empty())
        });
        if let Some(u) = preferred
            .and_then(|t| t.get("url"))
            .and_then(|v| v.as_str())
        {
            return u.to_string();
        }
        for t in arr.iter().rev() {
            if let Some(u) = t.get("url").and_then(|v| v.as_str())
                && !u.is_empty()
            {
                return u.to_string();
            }
        }
    }
    String::new()
}

/// Fetch a thumbnail bounded by `thumb_sem` concurrency limit, aborting early if the download
/// item was already removed/cleared before the fetch starts or completes.
fn spawn_thumbnail_fetch(
    id: SharedString,
    url: String,
    client: Client,
    event_tx: Sender<ManagerEvent>,
    state: Arc<Mutex<EngineState>>,
    thumb_sem: Arc<Semaphore>,
) {
    tokio::spawn(async move {
        let Ok(_permit) = thumb_sem.acquire_owned().await else {
            return;
        };

        // Skip network fetch if the row was already removed while waiting for a semaphore slot
        if !state.lock().await.contains_item(&id) {
            return;
        }

        if let Some(image) = fetch_thumbnail_image(&client, &url).await
            && state.lock().await.contains_item(&id)
        {
            let _ = event_tx.send(ManagerEvent::ThumbnailReady { id, image });
        }
    });
}

async fn set_fetch_error(
    dl_id: &str,
    err_msg: &str,
    state: Arc<Mutex<EngineState>>,
    event_tx: Sender<ManagerEvent>,
) {
    let item_copy = {
        let mut guard = state.lock().await;
        let lang = guard.settings.language;
        guard.controls.remove(dl_id);
        guard.meta.remove(dl_id);
        let Some(item) = guard.get_item_mut(dl_id) else {
            return;
        };
        item.state = DownloadState::Error;
        item.error_msg = tr_fetch_error(lang, err_msg);
        let copy = item.clone();
        drop(guard);
        copy
    };
    let _ = event_tx.send(ManagerEvent::DownloadUpserted(item_copy));
}

async fn pump_queue(
    state: Arc<Mutex<EngineState>>,
    client: Client,
    event_tx: Sender<ManagerEvent>,
    cmd_tx: Sender<ManagerCommand>,
) {
    let mut to_start = Vec::new();
    {
        let mut guard = state.lock().await;
        let max_concurrent = guard.settings.max_concurrent_downloads.clamp(1, 3);
        let mut deferred = Vec::new();
        while guard.active_ids.len() < max_concurrent {
            let Some(next_id) = guard.queue.pop_front() else {
                break;
            };
            // If an older worker for this ID is still finishing termination, defer until it clears
            if guard.active_ids.contains(&next_id) {
                deferred.push(next_id);
                continue;
            }
            let settings_snapshot = guard.settings.clone();
            let meta_snapshot = guard.meta.get(&next_id).cloned().unwrap_or_default();
            let Some(item) = guard.get_item_mut(&next_id) else {
                continue;
            };
            if !matches!(item.state, DownloadState::Queued | DownloadState::Paused) {
                continue;
            }
            item.state = DownloadState::Downloading;
            item.format = settings_snapshot.audio_format;
            item.bitrate.clone_from(&settings_snapshot.bitrate);
            let item_copy = item.clone();
            let control = Arc::new(ActiveControl::new());

            guard.active_ids.insert(next_id.clone());
            guard.controls.insert(next_id.clone(), Arc::clone(&control));
            to_start.push((
                next_id,
                item_copy,
                meta_snapshot,
                settings_snapshot,
                control,
            ));
        }
        for id in deferred.into_iter().rev() {
            guard.queue.push_front(id);
        }
    }

    for (dl_id, item_copy, meta_snapshot, settings_snapshot, control) in to_start {
        let _ = event_tx.send(ManagerEvent::DownloadUpserted(item_copy.clone()));
        let st = Arc::clone(&state);
        let cl = client.clone();
        let tx = event_tx.clone();
        let c_tx = cmd_tx.clone();
        tokio::spawn(async move {
            run_download_worker(
                dl_id,
                item_copy,
                meta_snapshot,
                settings_snapshot,
                control,
                st,
                cl,
                tx,
                c_tx,
            )
            .await;
        });
    }
}

#[allow(clippy::too_many_arguments)]
async fn run_download_worker(
    dl_id: SharedString,
    item_snapshot: DownloadItem,
    meta_snapshot: TrackMeta,
    settings: AppSettings,
    control: Arc<ActiveControl>,
    state: Arc<Mutex<EngineState>>,
    client: Client,
    event_tx: Sender<ManagerEvent>,
    cmd_tx: Sender<ManagerCommand>,
) {
    let Some(ytdlp) = resolve_ytdlp_path() else {
        finish_with_error(
            &dl_id,
            &control,
            "yt-dlp binary not found",
            state,
            event_tx,
            cmd_tx,
        )
        .await;
        return;
    };

    let output_dir = PathBuf::from(&settings.download_dir);
    let _ = tokio::fs::create_dir_all(&output_dir).await;

    let outtmpl = output_dir
        .join("%(title)s.%(ext)s")
        .to_string_lossy()
        .into_owned();

    // Retry strategies in case YouTube rejects a specific player client with HTTP 403 Forbidden:
    // 1) Standard client with JS runtime (node/deno/bun) + EJS remote solver
    // 2) Fresh cache-bypassing android/tv/mweb fallback
    // 3) Fresh cache-bypassing web_safari/ios fallback
    let client_strategies: [Option<&str>; 3] = [
        None,
        Some("youtube:player_client=android,tv,mweb"),
        Some("youtube:player_client=web_safari,ios"),
    ];

    let mut final_filepath: Option<String> = None;
    let mut last_err_msg = String::from("Download failed");
    let mut download_succeeded = false;

    for (attempt_idx, extractor_arg) in client_strategies.iter().enumerate() {
        if control.is_cancelled() || control.is_paused() {
            break;
        }

        let mut cmd = tokio::process::Command::new(&ytdlp);
        cmd.args([
            "--progress",
            "--newline",
            "--no-color",
            "--continue",
            "--no-playlist",
            "--no-warnings",
            "--progress-template",
            "download:SR_PROG|%(progress.downloaded_bytes)s|%(progress.total_bytes)s|%(progress.total_bytes_estimate)s|%(progress.speed)s|%(progress.eta)s|%(progress._percent_str)s",
            "--progress-template",
            "postprocess:SR_POST|%(progress.status)s",
            "--print",
            "after_move:SR_FILE|%(filepath)s",
            "-o",
            &outtmpl,
        ]);
        cmd.env("PYTHONUNBUFFERED", "1").kill_on_drop(true);

        if attempt_idx > 0 {
            cmd.arg("--no-cache-dir");
        }
        if let Some(arg) = extractor_arg {
            cmd.args(["--extractor-args", arg]);
        }

        if let Some(ffmpeg) = resolve_ffmpeg_path() {
            cmd.arg("--ffmpeg-location").arg(ffmpeg);
        }

        match settings.audio_format {
            AudioFormat::Mp4 => {
                let selector = if settings.bitrate == "720p" {
                    "bestvideo[height<=720]+bestaudio/best[height<=720]"
                } else {
                    "bestvideo[height<=1080]+bestaudio/best[height<=1080]"
                };
                cmd.args(["-f", selector, "--merge-output-format", "mp4"]);
            }
            AudioFormat::Mp3 | AudioFormat::Ogg => {
                let codec = if settings.audio_format == AudioFormat::Ogg {
                    "vorbis"
                } else {
                    "mp3"
                };
                let quality = format!("{}K", settings.bitrate.replace("kbps", "").trim());
                cmd.args([
                    "-f",
                    "bestaudio/best",
                    "-x",
                    "--audio-format",
                    codec,
                    "--audio-quality",
                    &quality,
                ]);
            }
        }

        cmd.arg("--")
            .arg(&item_snapshot.url)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        apply_ytdlp_runtime_args(&mut cmd);
        configure_background_command(&mut cmd);

        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                finish_with_error(&dl_id, &control, &e.to_string(), state, event_tx, cmd_tx).await;
                return;
            }
        };

        let child_pid = child.id();
        if !control.try_register_pid(child_pid, true).await {
            if let Some(pid) = child_pid {
                kill_process_tree(pid).await;
            }
            let _ = child.wait().await;
            break;
        }

        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let worker_start = Instant::now();
        let last_emit_ms = Arc::new(AtomicU64::new(0));

        // When --print is used, yt-dlp prints --progress templates to stderr!
        // Parse SR_PROG| / SR_POST| from BOTH stderr and stdout concurrently.
        let dl_id_err = dl_id.clone();
        let control_err = Arc::clone(&control);
        let state_err = Arc::clone(&state);
        let event_tx_err = event_tx.clone();
        let last_emit_err = Arc::clone(&last_emit_ms);

        let stderr_task = tokio::spawn(async move {
            let mut lines = VecDeque::with_capacity(MAX_STDERR_LINES);
            let mut saw_403 = false;
            if let Some(err) = stderr {
                let mut reader = BufReader::new(err).lines();
                while let Ok(Some(line)) = reader.next_line().await {
                    if control_err.is_cancelled() || control_err.is_paused() {
                        break;
                    }
                    if handle_progress_line(
                        &line,
                        &dl_id_err,
                        &state_err,
                        &event_tx_err,
                        worker_start,
                        &last_emit_err,
                    )
                    .await
                    {
                        continue;
                    }
                    if !line.trim().is_empty() {
                        if line.contains("403") || line.contains("Forbidden") {
                            saw_403 = true;
                        }
                        if lines.len() == MAX_STDERR_LINES {
                            lines.pop_front();
                        }
                        lines.push_back(line);
                    }
                }
            }
            (lines, saw_403)
        });

        if let Some(out) = stdout {
            let mut reader = BufReader::new(out).lines();
            while let Ok(Some(line)) = reader.next_line().await {
                if control.is_cancelled() || control.is_paused() {
                    break;
                }

                if let Some(rest) = line.strip_prefix("SR_FILE|") {
                    let p = rest.trim().to_string();
                    if !p.is_empty() {
                        final_filepath = Some(p);
                    }
                    continue;
                }

                let _ = handle_progress_line(
                    &line,
                    &dl_id,
                    &state,
                    &event_tx,
                    worker_start,
                    &last_emit_ms,
                )
                .await;
            }
        }

        let status = child.wait().await;
        control.clear_pid().await;
        let (stderr_lines, saw_403) = stderr_task.await.unwrap_or_default();

        if control.is_paused() || control.is_cancelled() {
            break;
        }

        if status.is_ok_and(|s| s.success()) {
            download_succeeded = true;
            break;
        }

        last_err_msg = stderr_lines
            .back()
            .cloned()
            .unwrap_or_else(|| "Download failed".to_string());

        if saw_403 && attempt_idx + 1 < client_strategies.len() {
            // Clear any corrupted partial file before switching player client
            cleanup_partial_files_async(output_dir.clone(), item_snapshot.title.clone()).await;
            continue;
        }
        break;
    }

    // Handle pause cleanly (keep .part files intact so --continue resumes seamlessly!)
    if control.is_paused() && !control.is_cancelled() {
        let item_copy = {
            let mut guard = state.lock().await;
            let is_current = guard
                .controls
                .get(&dl_id)
                .is_some_and(|c| Arc::ptr_eq(c, &control));
            if is_current {
                guard.active_ids.remove(&dl_id);
                guard.controls.remove(&dl_id);
                guard.get_item_mut(&dl_id).map(|item| {
                    if item.state == DownloadState::Downloading {
                        item.state = DownloadState::Paused;
                    }
                    item.clone()
                })
            } else {
                None
            }
        };
        if let Some(copy) = item_copy {
            let _ = event_tx.send(ManagerEvent::DownloadUpserted(copy));
        }
        let _ = cmd_tx.send(ManagerCommand::PumpQueue);
        return;
    }

    // Handle cancel cleanly (delete partial files)
    if control.is_cancelled() {
        cleanup_partial_files_async(output_dir, item_snapshot.title).await;
        {
            let mut guard = state.lock().await;
            let is_current = guard
                .controls
                .get(&dl_id)
                .is_some_and(|c| Arc::ptr_eq(c, &control));
            if is_current {
                guard.active_ids.remove(&dl_id);
                guard.controls.remove(&dl_id);
                guard.meta.remove(&dl_id);
            }
        }
        let _ = cmd_tx.send(ManagerCommand::PumpQueue);
        return;
    }

    if !download_succeeded {
        finish_with_error(&dl_id, &control, &last_err_msg, state, event_tx, cmd_tx).await;
        return;
    }

    // Resolve final filepath (with resilient async fallback search by title prefix + target ext)
    let resolved_path = match final_filepath {
        Some(p) if tokio::fs::try_exists(&p).await.unwrap_or(false) => Some(p),
        _ => {
            find_output_file_async(
                output_dir.clone(),
                item_snapshot.title.clone(),
                settings.audio_format,
            )
            .await
        }
    };

    let Some(final_path_str) = resolved_path else {
        finish_with_error(
            &dl_id,
            &control,
            "Downloaded file not found after conversion",
            state,
            event_tx,
            cmd_tx,
        )
        .await;
        return;
    };

    // Embed cover art & metadata tags for MP3 / OGG if enabled
    if settings.embed_cover && matches!(settings.audio_format, AudioFormat::Mp3 | AudioFormat::Ogg)
    {
        let should_emit = {
            let mut guard = state.lock().await;
            guard.get_item_mut(&dl_id).map(|item| {
                item.state = DownloadState::Converting;
                item.progress_percent = 100.0;
                item.speed = SharedString::new_static("N/A");
                item.eta = SharedString::new_static("00:00");
                (item.downloaded_bytes, item.total_bytes)
            })
        };
        if let Some((downloaded_bytes, total_bytes)) = should_emit {
            let _ = event_tx.send(ManagerEvent::DownloadProgress {
                id: dl_id.clone(),
                state: DownloadState::Converting,
                progress_percent: 100.0,
                downloaded_bytes,
                total_bytes,
                speed: SharedString::new_static("N/A"),
                eta: SharedString::new_static("00:00"),
            });
        }

        process_metadata_and_cover(
            &client,
            Path::new(&final_path_str),
            settings.audio_format,
            settings.language,
            &meta_snapshot,
        )
        .await;
    }

    if control.is_cancelled() {
        return;
    }

    let file_size = tokio::fs::metadata(&final_path_str)
        .await
        .map_or(item_snapshot.total_bytes, |m| m.len());

    let completed_copy = {
        let mut guard = state.lock().await;
        let is_current = guard
            .controls
            .get(&dl_id)
            .is_some_and(|c| Arc::ptr_eq(c, &control));
        if !is_current {
            return;
        }
        guard.active_ids.remove(&dl_id);
        guard.controls.remove(&dl_id);
        guard.meta.remove(&dl_id);
        guard.get_item_mut(&dl_id).map(|item| {
            item.file_path = final_path_str;
            item.state = DownloadState::Completed;
            item.progress_percent = 100.0;
            item.total_bytes = file_size;
            item.clone()
        })
    };

    if let Some(copy) = completed_copy {
        let _ = event_tx.send(ManagerEvent::DownloadUpserted(copy));
    }
    let _ = cmd_tx.send(ManagerCommand::PumpQueue);
}

async fn finish_with_error(
    dl_id: &str,
    control: &Arc<ActiveControl>,
    err_msg: &str,
    state: Arc<Mutex<EngineState>>,
    event_tx: Sender<ManagerEvent>,
    cmd_tx: Sender<ManagerCommand>,
) {
    let item_copy = {
        let mut guard = state.lock().await;
        let is_current = guard
            .controls
            .get(dl_id)
            .is_some_and(|c| Arc::ptr_eq(c, control));
        if !is_current {
            return;
        }
        let lang = guard.settings.language;
        guard.active_ids.remove(dl_id);
        guard.controls.remove(dl_id);
        guard.meta.remove(dl_id);
        guard.get_item_mut(dl_id).map(|item| {
            item.state = DownloadState::Error;
            item.error_msg = tr_download_error(lang, err_msg);
            item.clone()
        })
    };
    if let Some(copy) = item_copy {
        let _ = event_tx.send(ManagerEvent::DownloadUpserted(copy));
    }
    let _ = cmd_tx.send(ManagerCommand::PumpQueue);
}

async fn pause_download(
    dl_id: &str,
    state: Arc<Mutex<EngineState>>,
    event_tx: Sender<ManagerEvent>,
) {
    let (control, item_copy) = {
        let mut guard = state.lock().await;
        let can_pause = guard
            .downloads
            .iter()
            .find(|d| d.id.as_ref() == dl_id)
            .is_some_and(|d| matches!(d.state, DownloadState::Queued | DownloadState::Downloading));
        if !can_pause {
            return;
        }
        guard.queue.retain(|x| x.as_ref() != dl_id);
        let control = guard.controls.get(dl_id).cloned();
        let copy = guard.get_item_mut(dl_id).map(|item| {
            item.state = DownloadState::Paused;
            item.clone()
        });
        drop(guard);
        (control, copy)
    };

    if let Some(ctrl) = control {
        ctrl.signal_and_kill(false).await;
    }

    if let Some(copy) = item_copy {
        let _ = event_tx.send(ManagerEvent::DownloadUpserted(copy));
    }
}

async fn resume_download(
    dl_id: &SharedString,
    state: Arc<Mutex<EngineState>>,
    event_tx: Sender<ManagerEvent>,
    cmd_tx: Sender<ManagerCommand>,
) {
    let item_copy = {
        let mut guard = state.lock().await;
        let copy = guard.get_item_mut(dl_id).and_then(|item| {
            if item.state != DownloadState::Paused {
                return None;
            }
            item.state = DownloadState::Queued;
            Some(item.clone())
        });
        if copy.is_some() && !guard.queue.iter().any(|x| x == dl_id) {
            guard.queue.push_back(dl_id.clone());
        }
        copy
    };

    if let Some(copy) = item_copy {
        let _ = event_tx.send(ManagerEvent::DownloadUpserted(copy));
    }
    let _ = cmd_tx.send(ManagerCommand::PumpQueue);
}

async fn start_all_downloads(
    state: Arc<Mutex<EngineState>>,
    event_tx: Sender<ManagerEvent>,
    cmd_tx: Sender<ManagerCommand>,
) {
    let (updated_list, started_any, lang) = {
        let mut guard = state.lock().await;
        let lang = guard.settings.language;
        let mut started_ids = Vec::new();
        for item in &mut guard.downloads {
            if item.state == DownloadState::Paused {
                item.state = DownloadState::Queued;
                started_ids.push(item.id.clone());
            }
        }
        let started_any = !started_ids.is_empty();
        for id in started_ids {
            if !guard.queue.iter().any(|x| x == &id) {
                guard.queue.push_back(id);
            }
        }
        (guard.downloads.clone(), started_any, lang)
    };

    if started_any {
        let _ = event_tx.send(ManagerEvent::DownloadsReplaced(updated_list));
        let _ = event_tx.send(ManagerEvent::Toast(
            tr("toast_all_started", lang).to_string(),
        ));
        let _ = cmd_tx.send(ManagerCommand::PumpQueue);
    }
}

async fn cancel_download(
    dl_id: &str,
    state: Arc<Mutex<EngineState>>,
    event_tx: Sender<ManagerEvent>,
    cmd_tx: Sender<ManagerCommand>,
) {
    let (control, item_copy, output_dir, title) = {
        let mut guard = state.lock().await;
        let lang = guard.settings.language;
        let out_dir = PathBuf::from(&guard.settings.download_dir);
        guard.queue.retain(|x| x.as_ref() != dl_id);
        guard.active_ids.remove(dl_id);
        guard.meta.remove(dl_id);
        let control = guard.controls.remove(dl_id);
        let mut title = String::new();
        let copy = guard.get_item_mut(dl_id).map(|item| {
            title.clone_from(&item.title);
            item.state = DownloadState::Error;
            item.error_msg = tr("canceled", lang).to_string();
            item.clone()
        });
        drop(guard);
        (control, copy, out_dir, title)
    };

    if let Some(ctrl) = control {
        ctrl.signal_and_kill(true).await;
    }

    if !title.is_empty() {
        cleanup_partial_files_async(output_dir, title).await;
    }

    if let Some(copy) = item_copy {
        let _ = event_tx.send(ManagerEvent::DownloadUpserted(copy));
    }
    let _ = cmd_tx.send(ManagerCommand::PumpQueue);
}

async fn cancel_all_downloads(
    state: Arc<Mutex<EngineState>>,
    event_tx: Sender<ManagerEvent>,
    cmd_tx: Sender<ManagerCommand>,
) {
    let (controls, titles, output_dir, updated_list, lang) = {
        let mut guard = state.lock().await;
        let lang = guard.settings.language;
        let out_dir = PathBuf::from(&guard.settings.download_dir);
        let canceled_label = tr("canceled", lang).to_string();

        let mut active_ids = Vec::new();
        let mut titles = Vec::new();
        for item in &mut guard.downloads {
            if item.state.is_active() {
                active_ids.push(item.id.clone());
                if !item.title.is_empty() {
                    titles.push(item.title.clone());
                }
                item.state = DownloadState::Error;
                item.error_msg.clone_from(&canceled_label);
            }
        }

        let mut controls = Vec::with_capacity(active_ids.len());
        for id in &active_ids {
            guard.active_ids.remove(id);
            guard.meta.remove(id);
            if let Some(ctrl) = guard.controls.remove(id) {
                controls.push(ctrl);
            }
        }
        guard.queue.clear();

        (controls, titles, out_dir, guard.downloads.clone(), lang)
    };

    futures_util::future::join_all(controls.into_iter().map(|ctrl| async move {
        ctrl.signal_and_kill(true).await;
    }))
    .await;

    if !titles.is_empty() {
        let _ = tokio::task::spawn_blocking(move || {
            for title in &titles {
                cleanup_partial_files(&output_dir, title);
            }
        })
        .await;
    }

    let _ = event_tx.send(ManagerEvent::DownloadsReplaced(updated_list));
    let _ = event_tx.send(ManagerEvent::Toast(
        tr("toast_all_cancelled", lang).to_string(),
    ));
    let _ = cmd_tx.send(ManagerCommand::PumpQueue);
}

async fn remove_download(
    dl_id: &SharedString,
    state: Arc<Mutex<EngineState>>,
    event_tx: Sender<ManagerEvent>,
    cmd_tx: Sender<ManagerCommand>,
) {
    let control = {
        let mut guard = state.lock().await;
        guard.queue.retain(|x| x != dl_id);
        guard.active_ids.remove(dl_id);
        guard.meta.remove(dl_id);
        guard.downloads.retain(|d| &d.id != dl_id);
        guard.controls.remove(dl_id)
    };

    if let Some(ctrl) = control {
        ctrl.signal_and_kill(true).await;
    }

    let _ = event_tx.send(ManagerEvent::DownloadRemoved(dl_id.clone()));
    let _ = cmd_tx.send(ManagerCommand::PumpQueue);
}

async fn clear_finished(state: Arc<Mutex<EngineState>>, event_tx: Sender<ManagerEvent>) {
    let remaining = {
        let mut guard = state.lock().await;
        let finished_ids: HashSet<SharedString> = guard
            .downloads
            .iter()
            .filter(|d| d.state.is_finished())
            .map(|d| d.id.clone())
            .collect();

        guard.downloads.retain(|d| !finished_ids.contains(&d.id));
        guard.queue.retain(|id| !finished_ids.contains(id));
        guard.active_ids.retain(|id| !finished_ids.contains(id));
        for id in finished_ids {
            guard.controls.remove(&id);
            guard.meta.remove(&id);
        }
        guard.downloads.clone()
    };

    let _ = event_tx.send(ManagerEvent::DownloadsReplaced(remaining));
}

fn clean_alnum(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

async fn cleanup_partial_files_async(output_dir: PathBuf, title: String) {
    let _ = tokio::task::spawn_blocking(move || cleanup_partial_files(&output_dir, &title)).await;
}

fn cleanup_partial_files(output_dir: &Path, title: &str) {
    let prefix: String = clean_alnum(title).chars().take(15).collect();
    if prefix.len() < 3 || !output_dir.exists() {
        return;
    }
    if let Ok(entries) = std::fs::read_dir(output_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            let is_temp = path.extension().is_some_and(|e| {
                e.eq_ignore_ascii_case("part")
                    || e.eq_ignore_ascii_case("ytdl")
                    || e.eq_ignore_ascii_case("temp")
            });
            if is_temp && clean_alnum(&entry.file_name().to_string_lossy()).contains(&prefix) {
                let _ = std::fs::remove_file(path);
            }
        }
    }
}

async fn find_output_file_async(
    output_dir: PathBuf,
    title: String,
    format: AudioFormat,
) -> Option<String> {
    tokio::task::spawn_blocking(move || find_output_file(&output_dir, &title, format))
        .await
        .ok()
        .flatten()
}

fn find_output_file(output_dir: &Path, title: &str, format: AudioFormat) -> Option<String> {
    if !output_dir.exists() {
        return None;
    }
    let prefix: String = clean_alnum(title).chars().take(15).collect();
    if prefix.is_empty() {
        return None;
    }
    let expected_ext = format.as_str();
    let entries = std::fs::read_dir(output_dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case(expected_ext))
            && clean_alnum(&entry.file_name().to_string_lossy()).contains(&prefix)
        {
            return Some(path.to_string_lossy().into_owned());
        }
    }
    None
}

fn parse_u64(s: &str) -> u64 {
    let trimmed = s.trim();
    trimmed
        .parse::<u64>()
        .or_else(|_| trimmed.parse::<f64>().map(|v| v.max(0.0) as u64))
        .unwrap_or(0)
}

fn parse_f64(s: &str) -> Option<f64> {
    s.trim()
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite() && *v > 0.0)
}

fn format_speed(speed_bytes: Option<f64>) -> SharedString {
    let Some(speed) = speed_bytes else {
        return SharedString::new_static("N/A");
    };
    if speed > 1024.0 * 1024.0 {
        SharedString::from(format!("{:.1} MB/s", speed / (1024.0 * 1024.0)))
    } else {
        SharedString::from(format!("{:.1} KB/s", speed / 1024.0))
    }
}

fn format_eta(seconds: u64) -> SharedString {
    if seconds == 0 {
        return SharedString::new_static("00:00");
    }
    let h = seconds / 3600;
    let m = (seconds % 3600) / 60;
    let s = seconds % 60;
    if h > 0 {
        SharedString::from(format!("{h:02}:{m:02}:{s:02}"))
    } else {
        SharedString::from(format!("{m:02}:{s:02}"))
    }
}

/// Lock-free progress throttle using elapsed milliseconds since worker start.
/// Returns `true` if this update should be emitted to the UI.
fn should_emit_progress(pct: f32, worker_start: Instant, last_emit_ms: &AtomicU64) -> bool {
    // Bit 63 marks whether a >= 99.9% completion progress frame has already been emitted.
    const FINAL_SENT_BIT: u64 = 1 << 63;

    let now_ms = worker_start.elapsed().as_millis().min(u128::from(u64::MAX)) as u64;
    let stamped_now = (now_ms.saturating_add(1)) & !FINAL_SENT_BIT;

    let prev_raw = last_emit_ms.load(Ordering::Relaxed);
    let prev_ts = prev_raw & !FINAL_SENT_BIT;
    let final_sent = (prev_raw & FINAL_SENT_BIT) != 0;

    if pct >= 99.9 && !final_sent {
        return last_emit_ms
            .compare_exchange(
                prev_raw,
                stamped_now | FINAL_SENT_BIT,
                Ordering::Relaxed,
                Ordering::Relaxed,
            )
            .is_ok();
    }

    if prev_ts == 0 || stamped_now.saturating_sub(prev_ts) >= PROGRESS_THROTTLE_MS {
        let next_raw = if final_sent || pct >= 99.9 {
            stamped_now | FINAL_SENT_BIT
        } else {
            stamped_now
        };
        last_emit_ms
            .compare_exchange(prev_raw, next_raw, Ordering::Relaxed, Ordering::Relaxed)
            .is_ok()
    } else {
        false
    }
}

/// Parse a `SR_PROG|...` or `SR_POST|...` line emitted by yt-dlp on either stdout or stderr.
/// Returns `true` if the line was a recognized progress protocol line.
async fn handle_progress_line(
    raw_line: &str,
    dl_id: &SharedString,
    state: &Arc<Mutex<EngineState>>,
    event_tx: &Sender<ManagerEvent>,
    worker_start: Instant,
    last_emit_ms: &Arc<AtomicU64>,
) -> bool {
    let line = raw_line.trim();
    if line.starts_with("SR_POST|") {
        let bytes = {
            let mut guard = state.lock().await;
            guard.get_item_mut(dl_id).and_then(|item| {
                if item.state == DownloadState::Converting {
                    return None;
                }
                item.state = DownloadState::Converting;
                item.progress_percent = 100.0;
                item.speed = SharedString::new_static("N/A");
                item.eta = SharedString::new_static("00:00");
                Some((item.downloaded_bytes, item.total_bytes))
            })
        };
        if let Some((downloaded_bytes, total_bytes)) = bytes {
            let _ = event_tx.send(ManagerEvent::DownloadProgress {
                id: dl_id.clone(),
                state: DownloadState::Converting,
                progress_percent: 100.0,
                downloaded_bytes,
                total_bytes,
                speed: SharedString::new_static("N/A"),
                eta: SharedString::new_static("00:00"),
            });
        }
        return true;
    }

    if let Some(rest) = line.strip_prefix("SR_PROG|") {
        let Some((pct, downloaded, total, speed_f, eta_s)) = parse_sr_prog_raw(rest) else {
            return true;
        };

        // Check lock-free throttle BEFORE formatting strings or acquiring state mutex
        if !should_emit_progress(pct, worker_start, last_emit_ms) {
            return true;
        }

        let speed_str = format_speed(speed_f);
        let eta_str = format_eta(eta_s);

        let updated_state = {
            let mut guard = state.lock().await;
            guard.get_item_mut(dl_id).map(|item| {
                if item.state != DownloadState::Paused {
                    item.state = DownloadState::Downloading;
                }
                item.progress_percent = pct;
                item.downloaded_bytes = downloaded;
                item.total_bytes = total;
                item.speed = speed_str.clone();
                item.eta = eta_str.clone();
                item.state
            })
        };
        if let Some(st) = updated_state {
            let _ = event_tx.send(ManagerEvent::DownloadProgress {
                id: dl_id.clone(),
                state: st,
                progress_percent: pct,
                downloaded_bytes: downloaded,
                total_bytes: total,
                speed: speed_str,
                eta: eta_str,
            });
        }
        return true;
    }

    false
}

/// Zero-allocation parser for `SR_PROG|<downloaded>|<total>|<total_est>|<speed>|<eta>|<pct_str>`.
fn parse_sr_prog_raw(rest: &str) -> Option<(f32, u64, u64, Option<f64>, u64)> {
    let mut parts = rest.split('|');
    let p_dl = parts.next()?;
    let p_total = parts.next()?;
    let p_est = parts.next()?;
    let p_speed = parts.next()?;
    let p_eta = parts.next()?;
    let p_pct = parts.next()?;

    let downloaded = parse_u64(p_dl);
    let total = {
        let t = parse_u64(p_total);
        if t > 0 { t } else { parse_u64(p_est) }
    };
    let speed_f = parse_f64(p_speed);
    let eta_s = parse_u64(p_eta);
    let pct = if total > 0 {
        ((downloaded as f64 / total as f64) * 100.0).clamp(0.0, 100.0) as f32
    } else {
        p_pct
            .trim()
            .trim_end_matches('%')
            .trim()
            .parse::<f32>()
            .unwrap_or(0.0)
            .clamp(0.0, 100.0)
    };
    Some((pct, downloaded, total, speed_f, eta_s))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sr_prog_line_cleanly() {
        let (pct, dl, total, speed, eta) =
            parse_sr_prog_raw("5242880|10485760|NA|2097152.0|2| 50.0%").unwrap();
        assert!((pct - 50.0).abs() < 0.01);
        assert_eq!(dl, 5_242_880);
        assert_eq!(total, 10_485_760);
        assert_eq!(format_speed(speed), "2.0 MB/s");
        assert_eq!(format_eta(eta), "00:02");
    }

    #[test]
    fn parses_sr_prog_with_estimated_total() {
        let (pct, dl, total, speed, eta) =
            parse_sr_prog_raw("102400|NA|204800|51200.0|2|50.0%").unwrap();
        assert!((pct - 50.0).abs() < 0.01);
        assert_eq!(dl, 102_400);
        assert_eq!(total, 204_800);
        assert_eq!(format_speed(speed), "50.0 KB/s");
        assert_eq!(format_eta(eta), "00:02");
    }

    #[test]
    fn validates_youtube_urls() {
        assert!(is_supported_youtube_url(
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ"
        ));
        assert!(is_supported_youtube_url(
            "https://music.youtube.com/watch?v=dQw4w9WgXcQ"
        ));
        assert!(is_supported_youtube_url("https://youtu.be/dQw4w9WgXcQ"));
        assert!(!is_supported_youtube_url("ftp://youtube.com/watch?v=1"));
        assert!(!is_supported_youtube_url("https://example.com"));
        assert!(!is_supported_youtube_url("https://evil.com/?q=youtube.com"));
        assert!(!is_supported_youtube_url(
            "https://notyoutube.com/watch?v=1"
        ));
    }
}
