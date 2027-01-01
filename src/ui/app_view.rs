use std::collections::HashMap;
use std::ops::Range;
use std::time::Duration;

use gpui::{
    Animation, AnimationExt, Bounds, BoxShadow, Context, Corners, Entity, Focusable, FontWeight,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ObjectFit, ScrollHandle,
    SharedString, UniformListScrollHandle, Window, WindowControlArea, canvas, div, fill, img,
    linear_color_stop, linear_gradient, point, prelude::*, pulsating_between, px, relative, rgb,
    rgba, size, svg, uniform_list,
};

use crate::app_updater::{
    CURRENT_VERSION, UpdateReleaseInfo, cleanup_stale_update_dirs, format_bytes_mb,
    launch_silent_installer, localized_release_notes, release_notes_preview,
};
use crate::assets::{splash_logo_image, titlebar_icon_image};
use crate::downloader::{
    DownloadEngineHandle, DownloadItem, DownloadState, ManagerCommand, ManagerEvent,
    is_supported_youtube_url,
};
use crate::i18n::{tr, tr_app_update_available, tr_app_update_failed, tr_app_update_ready_size};
use crate::platform::{open_file, pick_folder, reveal_in_folder};
use crate::settings::{
    AppSettings, AudioFormat, Language, ThemeMode, now_unix_secs, save_settings,
};
use crate::theme::Theme;
use crate::ui::download_row::render_download_row;
use crate::ui::settings_view::{OpenDropdown, SettingsDraft, SettingsTab, render_settings_view};
use crate::ui::text_input::{TextInput, TextInputEvent};
use crate::updater::{YtdlpStatus, YtdlpUpdateState};

pub struct ValsDownloaderApp {
    pub settings: AppSettings,
    last_saved_settings: AppSettings,
    pub preview_theme: Option<ThemeMode>,
    pub downloads: Vec<DownloadItem>,
    pub hovered_row_id: Option<SharedString>,
    list_scroll_handle: UniformListScrollHandle,
    scrollbar_drag_offset: Option<f32>,
    scrollbar_hovered: bool,

    // Startup splash screen state
    pub is_app_loading: bool,
    pub startup_progress: f32,
    pub startup_status: String,

    // Inline settings view state
    pub settings_draft: Option<SettingsDraft>,
    pub ytdlp_status: YtdlpStatus,

    // Floating toast notification
    toast_seq: u64,
    toast_exiting: bool,
    pub toast_message: Option<String>,

    // App auto-updater state (bottom notify pill + release notes modal)
    pub update_available: Option<UpdateReleaseInfo>,
    pub update_banner_dismissed: bool,
    pub update_notes_open: bool,
    pub update_downloading: bool,
    pub update_error: Option<String>,
    update_notes_scroll_handle: ScrollHandle,

    // Native URL input entity
    pub url_input: Entity<TextInput>,

    // Async backend worker handle
    engine: DownloadEngineHandle,
}

impl ValsDownloaderApp {
    pub fn new(settings: AppSettings, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let theme = Theme::from_mode(settings.theme);
        let lang = settings.language;
        let url_input = cx.new(|cx| {
            TextInput::new(
                tr("paste_placeholder", lang),
                theme.text_main,
                theme.text_dim,
                theme.accent_cyan,
                theme.accent_cyan_glow,
                cx,
            )
        });

        // Subscribe to Enter key submission on URL input
        cx.subscribe(&url_input, |this, _, event: &TextInputEvent, _cx| {
            let TextInputEvent::Submit(url) = event;
            this.submit_url(url);
        })
        .detach();

        // Re-render pill focus ring whenever the URL input gains or loses focus
        let url_focus = url_input.focus_handle(cx);
        cx.on_focus_in(&url_focus, window, |_, _, cx| cx.notify())
            .detach();
        cx.on_focus_out(&url_focus, window, |_, _, _, cx| cx.notify())
            .detach();

        // Persist windowed geometry (ignore maximized fullscreen bounds) & refresh titlebar icon
        cx.observe_window_bounds(window, |this, window, cx| {
            if !window.is_maximized() {
                let bounds = window.window_bounds().get_bounds();
                let w = f32::from(bounds.size.width);
                let h = f32::from(bounds.size.height);
                if w > 300.0 && h > 300.0 {
                    this.settings.window_width = Some(w);
                    this.settings.window_height = Some(h);
                }
                let x = f32::from(bounds.origin.x);
                let y = f32::from(bounds.origin.y);
                if (-10000.0..=10000.0).contains(&x) && (-10000.0..=10000.0).contains(&y) {
                    this.settings.window_x = Some(x);
                    this.settings.window_y = Some(y);
                }
            }
            cx.notify();
        })
        .detach();

        // Start async backend engine & connect batched event stream to GPUI foreground
        let engine = DownloadEngineHandle::start(settings.clone());
        let event_rx = engine.event_rx();

        cx.spawn(async move |this, cx| {
            while let Ok(first) = event_rx.recv_async().await {
                let mut batch = Vec::with_capacity(8);
                batch.push(first);
                while let Ok(ev) = event_rx.try_recv() {
                    batch.push(ev);
                    if batch.len() >= 128 {
                        break;
                    }
                }
                let updated = this.update(cx, |app, cx| {
                    let mut changed = false;
                    for event in batch {
                        if app.handle_manager_event(event, cx) {
                            changed = true;
                        }
                    }
                    if changed {
                        cx.notify();
                    }
                });
                if updated.is_err() {
                    break;
                }
            }
        })
        .detach();

        // Trigger startup bootstrap (yt-dlp + ffmpeg check/install)
        engine.send(ManagerCommand::Bootstrap);

        // Clean up stale app update temp folders from previous sessions
        cx.background_executor()
            .spawn(async move {
                cleanup_stale_update_dirs();
            })
            .detach();

        // Check GitHub Releases for a newer app version shortly after launch
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(1500))
                .await;
            let _ = this.update(cx, |app, _cx| {
                app.engine.send(ManagerCommand::CheckAppUpdate);
            });
        })
        .detach();

        // Safety fallback timeout so splash screen never hangs even if offline/firewalled
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_secs(12))
                .await;
            let _ = this.update(cx, |app, cx| {
                if app.is_app_loading && app.startup_progress < 20.0 {
                    app.is_app_loading = false;
                    cx.notify();
                }
            });
        })
        .detach();

        let startup_status = tr("loading_details", lang).to_string();

        let last_saved_settings = settings.clone();

        Self {
            settings,
            last_saved_settings,
            preview_theme: None,
            downloads: Vec::new(),
            hovered_row_id: None,
            list_scroll_handle: UniformListScrollHandle::new(),
            scrollbar_drag_offset: None,
            scrollbar_hovered: false,
            is_app_loading: true,
            startup_progress: 5.0,
            startup_status,
            settings_draft: None,
            ytdlp_status: YtdlpStatus::default(),
            toast_seq: 0,
            toast_exiting: false,
            toast_message: None,
            update_available: None,
            update_banner_dismissed: false,
            update_notes_open: false,
            update_downloading: false,
            update_error: None,
            update_notes_scroll_handle: ScrollHandle::new(),
            url_input,
            engine,
        }
    }

    /// Persist settings only if modified, release all uploaded GPU thumbnail textures,
    /// and cleanly terminate all running `yt-dlp`/`ffmpeg` child processes before exiting.
    pub fn shutdown_and_save(&mut self, cx: &mut Context<Self>) {
        if self.settings != self.last_saved_settings {
            let _ = save_settings(&self.settings);
            self.last_saved_settings.clone_from(&self.settings);
        }
        for item in self.downloads.drain(..) {
            if let Some(img) = item.thumbnail {
                cx.drop_image(img, None);
            }
        }
        self.engine.shutdown();
    }

    fn persist_settings_if_dirty(&mut self, cx: &Context<Self>) {
        if self.settings == self.last_saved_settings {
            return;
        }
        self.last_saved_settings.clone_from(&self.settings);
        let settings_to_persist = self.settings.clone();
        cx.background_executor()
            .spawn(async move {
                let _ = save_settings(&settings_to_persist);
            })
            .detach();
    }

    fn active_theme_mode(&self) -> ThemeMode {
        self.preview_theme.unwrap_or(self.settings.theme)
    }

    fn active_theme(&self) -> Theme {
        Theme::from_mode(self.active_theme_mode())
    }

    fn sync_url_input_appearance(&self, cx: &mut Context<Self>) {
        let theme = self.active_theme();
        let lang = self.settings.language;
        self.url_input.update(cx, |input, cx| {
            input.update_appearance(
                tr("paste_placeholder", lang),
                theme.text_main,
                theme.text_dim,
                theme.accent_cyan,
                theme.accent_cyan_glow,
            );
            cx.notify();
        });
    }

    /// Returns `true` if view state changed and requires a re-render.
    fn handle_manager_event(&mut self, event: ManagerEvent, cx: &mut Context<Self>) -> bool {
        match event {
            ManagerEvent::StartupProgress { percent, status } => {
                self.startup_progress = percent.clamp(0.0, 100.0);
                self.startup_status = status;
                true
            }
            ManagerEvent::StartupFinished {
                ytdlp_version,
                checked_at,
            } => {
                if let Some(ts) = checked_at {
                    self.settings.last_ytdlp_check = Some(ts);
                    if !ytdlp_version.is_empty() && ytdlp_version != "0.0.0" {
                        self.settings.cached_ytdlp_version = Some(ytdlp_version.clone());
                    }
                    self.persist_settings_if_dirty(cx);
                }
                self.ytdlp_status.version = ytdlp_version;
                self.is_app_loading = false;
                true
            }
            ManagerEvent::DownloadUpserted(mut item) => {
                if let Some(existing) = self.downloads.iter_mut().find(|d| d.id == item.id) {
                    // Preserve already-loaded GPU RenderImage across metadata/state updates
                    if item.thumbnail.is_none() {
                        item.thumbnail = existing.thumbnail.take();
                    } else if let Some(old_img) = existing.thumbnail.take() {
                        cx.drop_image(old_img, None);
                    }
                    *existing = item;
                } else {
                    self.downloads.push(item);
                }
                true
            }
            ManagerEvent::DownloadsAdded(items) => {
                if items.is_empty() {
                    return false;
                }
                self.downloads.extend(items);
                true
            }
            ManagerEvent::DownloadProgress {
                id,
                state,
                progress_percent,
                downloaded_bytes,
                total_bytes,
                speed,
                eta,
            } => {
                if let Some(existing) = self.downloads.iter_mut().find(|d| d.id == id) {
                    existing.state = state;
                    existing.progress_percent = progress_percent;
                    existing.downloaded_bytes = downloaded_bytes;
                    existing.total_bytes = total_bytes;
                    existing.speed = speed;
                    existing.eta = eta;
                    true
                } else {
                    false
                }
            }
            ManagerEvent::DownloadRemoved(id) => {
                let prev_len = self.downloads.len();
                let mut i = 0;
                while i < self.downloads.len() {
                    if self.downloads[i].id == id {
                        let removed = self.downloads.remove(i);
                        if let Some(img) = removed.thumbnail {
                            cx.drop_image(img, None);
                        }
                    } else {
                        i += 1;
                    }
                }
                if self.hovered_row_id.as_ref() == Some(&id) {
                    self.hovered_row_id = None;
                }
                self.downloads.len() != prev_len
            }
            ManagerEvent::DownloadsReplaced(list) => {
                // Keep cached GPU thumbnails for surviving rows and explicitly drop textures
                // for removed rows to prevent VRAM leaks in GPUI's sprite atlas.
                let mut prev_thumbs = HashMap::with_capacity(self.downloads.len());
                for mut d in self.downloads.drain(..) {
                    if let Some(img) = d.thumbnail.take() {
                        prev_thumbs.insert(d.id, img);
                    }
                }
                self.downloads = list
                    .into_iter()
                    .map(|mut d| {
                        if d.thumbnail.is_none() {
                            d.thumbnail = prev_thumbs.remove(&d.id);
                        }
                        d
                    })
                    .collect();
                for (_, orphaned_img) in prev_thumbs {
                    cx.drop_image(orphaned_img, None);
                }
                if let Some(ref hov) = self.hovered_row_id
                    && !self.downloads.iter().any(|d| &d.id == hov)
                {
                    self.hovered_row_id = None;
                }
                true
            }
            ManagerEvent::ThumbnailReady { id, image } => {
                if let Some(item) = self.downloads.iter_mut().find(|d| d.id == id) {
                    if let Some(old_img) = item.thumbnail.replace(image) {
                        cx.drop_image(old_img, None);
                    }
                    true
                } else {
                    cx.drop_image(image, None);
                    false
                }
            }
            ManagerEvent::YtdlpStatusChanged(status) => {
                if matches!(
                    status.state,
                    YtdlpUpdateState::UpToDate | YtdlpUpdateState::Finished
                ) {
                    self.settings.last_ytdlp_check = Some(now_unix_secs());
                    if !status.version.is_empty() && status.version != "0.0.0" {
                        self.settings.cached_ytdlp_version = Some(status.version.clone());
                    }
                    self.persist_settings_if_dirty(cx);
                }
                self.ytdlp_status = status;
                true
            }
            ManagerEvent::AppUpdateAvailable(release) => {
                self.update_available = Some(release);
                self.update_banner_dismissed = false;
                true
            }
            ManagerEvent::AppUpdateReady(installer_path) => {
                if launch_silent_installer(&installer_path).is_ok() {
                    self.shutdown_and_save(cx);
                    cx.quit();
                    false
                } else {
                    if let Some(parent) = installer_path.parent() {
                        let _ = std::fs::remove_dir_all(parent);
                    }
                    self.update_downloading = false;
                    self.update_error =
                        Some(tr("app_update_uac_cancelled", self.settings.language).to_string());
                    true
                }
            }
            ManagerEvent::AppUpdateFailed(err) => {
                self.update_downloading = false;
                self.update_error = Some(tr_app_update_failed(self.settings.language, &err));
                true
            }
            ManagerEvent::Toast(msg) => {
                self.show_toast(msg, cx);
                false
            }
        }
    }

    pub fn show_toast(&mut self, message: impl Into<String>, cx: &mut Context<Self>) {
        self.toast_seq += 1;
        let seq = self.toast_seq;
        self.toast_message = Some(message.into());
        self.toast_exiting = false;
        cx.notify();

        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(2400))
                .await;
            let should_finish = this
                .update(cx, |app, cx| {
                    if app.toast_seq == seq {
                        app.toast_exiting = true;
                        cx.notify();
                        true
                    } else {
                        false
                    }
                })
                .unwrap_or(false);

            if !should_finish {
                return;
            }

            cx.background_executor()
                .timer(Duration::from_millis(270))
                .await;
            let _ = this.update(cx, |app, cx| {
                if app.toast_seq == seq {
                    app.toast_message = None;
                    app.toast_exiting = false;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn submit_url(&self, url: &str) {
        let trimmed = url.trim();
        if !trimmed.is_empty() {
            self.engine
                .send(ManagerCommand::AddUrl(trimmed.to_string()));
        }
    }

    fn paste_from_clipboard(&self, cx: &mut Context<Self>) {
        // If user already typed a URL in the input box, submit it directly;
        // otherwise paste from OS clipboard and auto-submit if valid YouTube link.
        let existing = self.url_input.read(cx).text().trim().to_string();
        if is_supported_youtube_url(&existing) {
            self.url_input.update(cx, TextInput::clear);
            self.submit_url(&existing);
            return;
        }

        if let Some(clip_text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            let trimmed = clip_text.trim().to_string();
            if !trimmed.is_empty() {
                if is_supported_youtube_url(&trimmed) {
                    self.url_input.update(cx, TextInput::clear);
                    self.submit_url(&trimmed);
                } else {
                    self.url_input
                        .update(cx, |input, cx| input.set_text(trimmed, cx));
                }
            }
        }
    }

    pub fn set_hovered_row(&mut self, id: Option<SharedString>, cx: &mut Context<Self>) {
        if self.hovered_row_id != id {
            self.hovered_row_id = id;
            cx.notify();
        }
    }

    pub fn pause_download(&self, id: SharedString) {
        self.engine.send(ManagerCommand::Pause(id));
    }

    pub fn resume_download(&self, id: SharedString) {
        self.engine.send(ManagerCommand::Resume(id));
    }

    pub fn cancel_download(&self, id: SharedString) {
        self.engine.send(ManagerCommand::Cancel(id));
    }

    pub fn remove_download(&self, id: SharedString) {
        self.engine.send(ManagerCommand::Remove(id));
    }

    pub fn cancel_all_downloads(&self) {
        self.engine.send(ManagerCommand::CancelAll);
    }

    pub fn start_all_downloads(&self) {
        self.engine.send(ManagerCommand::StartAll);
    }

    pub fn clear_finished(&self) {
        self.engine.send(ManagerCommand::ClearFinished);
    }

    fn scrollbar_metrics(&self) -> Option<(f32, f32, f32, f32, f32)> {
        let state = self.list_scroll_handle.0.borrow();
        let base = &state.base_handle;
        let max_scroll = f32::from(base.max_offset().y);
        if max_scroll <= 1.0 {
            return None;
        }
        let bounds = base.bounds();
        let viewport_h = f32::from(bounds.size.height);
        if viewport_h <= 16.0 {
            return None;
        }
        let track_top = f32::from(bounds.origin.y) + 6.0;
        let track_h = (viewport_h - 12.0).max(24.0);
        let total_h = viewport_h + max_scroll;
        let thumb_h = ((viewport_h / total_h) * track_h).clamp(28.0, track_h);
        let scroll_y = (-f32::from(base.offset().y)).clamp(0.0, max_scroll);
        let travel = (track_h - thumb_h).max(1.0);
        let thumb_y = (scroll_y / max_scroll) * travel;
        Some((track_top, track_h, thumb_y, thumb_h, max_scroll))
    }

    fn set_list_scroll_y(&self, new_scroll_y: f32) {
        let state = self.list_scroll_handle.0.borrow();
        let max_scroll = f32::from(state.base_handle.max_offset().y).max(0.0);
        let clamped = new_scroll_y.clamp(0.0, max_scroll);
        state.base_handle.set_offset(point(px(0.0), px(-clamped)));
    }

    fn on_scrollbar_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.stop_propagation();
        let Some((track_top, track_h, thumb_y, thumb_h, max_scroll)) = self.scrollbar_metrics()
        else {
            return;
        };
        let click_rel_y = f32::from(event.position.y) - track_top;
        if click_rel_y >= thumb_y && click_rel_y <= thumb_y + thumb_h {
            self.scrollbar_drag_offset = Some(click_rel_y - thumb_y);
        } else {
            let travel = (track_h - thumb_h).max(1.0);
            let target_thumb_y = thumb_h.mul_add(-0.5, click_rel_y).clamp(0.0, travel);
            self.set_list_scroll_y((target_thumb_y / travel) * max_scroll);
            self.scrollbar_drag_offset = Some(thumb_h * 0.5);
        }
        cx.notify();
    }

    fn on_root_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(grab_offset) = self.scrollbar_drag_offset else {
            return;
        };
        let Some((track_top, track_h, _, thumb_h, max_scroll)) = self.scrollbar_metrics() else {
            self.scrollbar_drag_offset = None;
            cx.notify();
            return;
        };
        let travel = (track_h - thumb_h).max(1.0);
        let target_thumb_y =
            (f32::from(event.position.y) - track_top - grab_offset).clamp(0.0, travel);
        self.set_list_scroll_y((target_thumb_y / travel) * max_scroll);
        cx.notify();
    }

    fn on_root_mouse_up(&mut self, _: &MouseUpEvent, _window: &mut Window, cx: &mut Context<Self>) {
        if self.scrollbar_drag_offset.take().is_some() {
            cx.notify();
        }
    }

    pub fn play_file(&self, id: &str, cx: &Context<Self>) {
        let Some(path) = self
            .downloads
            .iter()
            .find(|d| d.id.as_ref() == id)
            .map(|d| d.file_path.clone())
        else {
            return;
        };
        let lang = self.settings.language;
        cx.spawn(async move |this, cx| {
            let ok = cx
                .background_executor()
                .spawn(async move { open_file(&path) })
                .await;
            if !ok {
                let _ = this.update(cx, |app, cx| {
                    app.show_toast(tr("toast_file_open_failed", lang), cx);
                });
            }
        })
        .detach();
    }

    pub fn open_folder(&self, id: &str, cx: &Context<Self>) {
        let Some(path) = self
            .downloads
            .iter()
            .find(|d| d.id.as_ref() == id)
            .map(|d| d.file_path.clone())
        else {
            return;
        };
        let lang = self.settings.language;
        cx.spawn(async move |this, cx| {
            let ok = cx
                .background_executor()
                .spawn(async move { reveal_in_folder(&path) })
                .await;
            if !ok {
                let _ = this.update(cx, |app, cx| {
                    app.show_toast(tr("toast_folder_open_failed", lang), cx);
                });
            }
        })
        .detach();
    }

    // Settings View actions (inline in lower downloader area)
    pub fn toggle_settings_view(&mut self, cx: &mut Context<Self>) {
        if self.settings_draft.is_some() {
            self.close_settings_view(cx);
        } else {
            self.open_settings_view(cx);
        }
    }

    pub fn open_settings_view(&mut self, cx: &mut Context<Self>) {
        self.settings_draft = Some(SettingsDraft::from_settings(&self.settings));
        self.ytdlp_status.state = YtdlpUpdateState::Idle;
        self.ytdlp_status.error.clear();
        cx.notify();
    }

    pub fn close_settings_view(&mut self, cx: &mut Context<Self>) {
        self.settings_draft = None;
        self.preview_theme = None;
        self.sync_url_input_appearance(cx);
        cx.notify();
    }

    pub fn save_settings_draft(&mut self, cx: &mut Context<Self>) {
        if let Some(draft) = self.settings_draft.take() {
            // Preserve latest tracked window geometry & yt-dlp update cache metadata
            let mut merged = draft.settings;
            merged.window_width = self.settings.window_width;
            merged.window_height = self.settings.window_height;
            merged.window_x = self.settings.window_x;
            merged.window_y = self.settings.window_y;
            merged.last_ytdlp_check = self.settings.last_ytdlp_check;
            merged
                .cached_ytdlp_version
                .clone_from(&self.settings.cached_ytdlp_version);

            let changed = merged != self.settings;
            self.settings = merged.clone();
            self.preview_theme = None;

            self.persist_settings_if_dirty(cx);
            if changed {
                self.engine.send(ManagerCommand::UpdateSettings(merged));
            }
            self.sync_url_input_appearance(cx);

            let msg = tr("toast_settings_saved", self.settings.language);
            self.show_toast(msg, cx);
        }
    }

    pub fn set_settings_tab(&mut self, tab: SettingsTab, cx: &mut Context<Self>) {
        if let Some(ref mut draft) = self.settings_draft {
            draft.active_tab = tab;
            draft.open_dropdown = OpenDropdown::None;
            cx.notify();
        }
    }

    pub fn toggle_settings_dropdown(&mut self, kind: OpenDropdown, cx: &mut Context<Self>) {
        if let Some(ref mut draft) = self.settings_draft {
            draft.open_dropdown = if draft.open_dropdown == kind {
                OpenDropdown::None
            } else {
                kind
            };
            cx.notify();
        }
    }

    pub fn close_settings_dropdown(&mut self, cx: &mut Context<Self>) {
        if let Some(ref mut draft) = self.settings_draft
            && draft.open_dropdown != OpenDropdown::None
        {
            draft.open_dropdown = OpenDropdown::None;
            cx.notify();
        }
    }

    pub fn update_draft_language(&mut self, lang: Language, cx: &mut Context<Self>) {
        if let Some(ref mut draft) = self.settings_draft {
            draft.settings.language = lang;
            draft.open_dropdown = OpenDropdown::None;
            cx.notify();
        }
    }

    pub fn update_draft_format(&mut self, fmt: AudioFormat, cx: &mut Context<Self>) {
        if let Some(ref mut draft) = self.settings_draft {
            draft.settings.audio_format = fmt;
            draft.settings.bitrate = fmt.default_bitrate().to_string();
            draft.open_dropdown = OpenDropdown::None;
            cx.notify();
        }
    }

    pub fn update_draft_bitrate(&mut self, bitrate: &'static str, cx: &mut Context<Self>) {
        if let Some(ref mut draft) = self.settings_draft {
            draft.settings.bitrate = bitrate.to_string();
            draft.open_dropdown = OpenDropdown::None;
            cx.notify();
        }
    }

    pub fn update_draft_theme(&mut self, mode: ThemeMode, cx: &mut Context<Self>) {
        if let Some(ref mut draft) = self.settings_draft {
            draft.settings.theme = mode;
            draft.open_dropdown = OpenDropdown::None;
            self.preview_theme = Some(mode);
            self.sync_url_input_appearance(cx);
            cx.notify();
        }
    }

    pub fn update_draft_concurrent(&mut self, max_c: usize, cx: &mut Context<Self>) {
        if let Some(ref mut draft) = self.settings_draft {
            draft.settings.max_concurrent_downloads = max_c.clamp(1, 3);
            draft.open_dropdown = OpenDropdown::None;
            cx.notify();
        }
    }

    pub fn toggle_draft_embed_cover(&mut self, cx: &mut Context<Self>) {
        if let Some(ref mut draft) = self.settings_draft {
            draft.settings.embed_cover = !draft.settings.embed_cover;
            cx.notify();
        }
    }

    pub fn pick_download_directory(&self, cx: &Context<Self>) {
        let (title, initial) = if let Some(ref draft) = self.settings_draft {
            (
                tr("folder_select_title", draft.settings.language).to_string(),
                draft.settings.download_dir.clone(),
            )
        } else {
            return;
        };

        cx.spawn(async move |this, cx| {
            let picked = cx
                .background_executor()
                .spawn(async move { pick_folder(&title, Some(&initial)) })
                .await;

            if let Some(path) = picked {
                let _ = this.update(cx, |app, cx| {
                    if let Some(ref mut draft) = app.settings_draft {
                        draft.settings.download_dir = path;
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    pub fn check_ytdlp_update(&mut self, cx: &mut Context<Self>) {
        self.ytdlp_status.state = YtdlpUpdateState::Checking;
        self.engine.send(ManagerCommand::CheckYtdlpUpdate);
        cx.notify();
    }

    pub fn run_ytdlp_update(&mut self, cx: &mut Context<Self>) {
        self.ytdlp_status.state = YtdlpUpdateState::Updating;
        self.engine.send(ManagerCommand::RunYtdlpUpdate);
        cx.notify();
    }

    pub fn open_update_notes_modal(&mut self, cx: &mut Context<Self>) {
        if self.update_available.is_none() {
            return;
        }
        self.update_error = None;
        self.update_notes_open = true;
        cx.notify();
    }

    pub fn close_update_notes_modal(&mut self, cx: &mut Context<Self>) {
        if self.update_downloading {
            return;
        }
        self.update_notes_open = false;
        cx.notify();
    }

    pub fn dismiss_update_banner(&mut self, cx: &mut Context<Self>) {
        if self.update_downloading {
            return;
        }
        self.update_banner_dismissed = true;
        cx.notify();
    }

    pub fn start_update_install(&mut self, cx: &mut Context<Self>) {
        if self.update_downloading {
            return;
        }
        let Some(info) = self.update_available.clone() else {
            return;
        };
        self.update_downloading = true;
        self.update_error = None;
        self.engine.send(ManagerCommand::DownloadAppUpdate(info));
        cx.notify();
    }

    fn render_update_pill(
        &self,
        info: &UpdateReleaseInfo,
        theme: &Theme,
        mode: ThemeMode,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let lang = self.settings.language;
        let downloading = self.update_downloading;
        let error = self.update_error.as_deref();
        let preview = release_notes_preview(&info.release_notes, lang);
        let size_label = format_bytes_mb(info.installer_size);
        let version_text = tr_app_update_available(lang, &info.version);

        let sub_text = if let Some(err) = error {
            err.to_string()
        } else if downloading {
            tr("app_update_downloading_short", lang).to_string()
        } else if let Some(line) = preview {
            if size_label.is_empty() {
                line
            } else {
                format!("{line} • {size_label}")
            }
        } else if !size_label.is_empty() {
            tr_app_update_ready_size(lang, &size_label)
        } else {
            tr("app_update_ready", lang).to_string()
        };

        let mut pill_bg = theme.bg_card_solid;
        pill_bg.a = 0.98;
        let accent = theme.accent_cyan;
        let border_col = if error.is_some() {
            theme.status_error.opacity(0.85)
        } else {
            accent.opacity(0.55)
        };
        let shadow_col = if mode == ThemeMode::Light {
            rgba(0x0f172a28)
        } else {
            rgba(0x00000090)
        };
        let surface_subtle = theme.surface_subtle;
        let border_glass = theme.border_glass;
        let card_hover = theme.bg_card_hover;
        let text_main = theme.text_main;
        let text_muted = theme.text_muted;
        let btn_primary_bg = theme.btn_primary_gradient();
        let btn_primary_hover_bg = theme.btn_primary_hover_gradient();
        let btn_primary_border = theme.btn_primary_border();

        div()
            .absolute()
            .bottom(px(12.0))
            .left_0()
            .right_0()
            .flex()
            .justify_center()
            .px(px(20.0))
            .child(
                div()
                    .id("update-bottom-pill")
                    .occlude()
                    .w_full()
                    .max_w(px(660.0))
                    .px(px(12.0))
                    .py(px(8.0))
                    .rounded(px(12.0))
                    .bg(pill_bg)
                    .border_1()
                    .border_color(border_col)
                    .shadow(vec![BoxShadow {
                        color: shadow_col.into(),
                        offset: point(px(0.0), px(6.0)),
                        blur_radius: px(22.0),
                        spread_radius: px(0.0),
                        inset: false,
                    }])
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    // Sparkles icon badge
                    .child(
                        div()
                            .size(px(30.0))
                            .flex_shrink_0()
                            .rounded(px(9.0))
                            .bg(theme.tab_active_gradient())
                            .border_1()
                            .border_color(accent.opacity(0.45))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                svg()
                                    .path("icons/sparkles.svg")
                                    .size(px(14.0))
                                    .text_color(accent),
                            ),
                    )
                    // Version title + single-line preview / status
                    .child(
                        div()
                            .id("update-pill-open-notes")
                            .flex_1()
                            .min_w_0()
                            .cursor_pointer()
                            .flex()
                            .flex_col()
                            .gap(px(1.0))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.open_update_notes_modal(cx);
                            }))
                            .child(
                                div()
                                    .text_size(px(12.2))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(text_main)
                                    .truncate()
                                    .child(version_text),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(if error.is_some() {
                                        theme.status_error
                                    } else {
                                        text_muted
                                    })
                                    .truncate()
                                    .child(sub_text),
                            ),
                    )
                    // Right action buttons: Release Notes + Update + Dismiss X
                    .child(
                        div()
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .id("update-pill-notes-btn")
                                    .px(px(10.0))
                                    .py(px(5.5))
                                    .rounded(px(7.0))
                                    .bg(surface_subtle)
                                    .border_1()
                                    .border_color(border_glass)
                                    .hover(move |s| s.bg(card_hover).border_color(text_muted))
                                    .active(|s| s.opacity(0.85))
                                    .cursor_pointer()
                                    .text_size(px(11.2))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(text_main)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.open_update_notes_modal(cx);
                                    }))
                                    .child(tr("app_update_release_notes", lang)),
                            )
                            .child(
                                div()
                                    .id("update-pill-install-btn")
                                    .px(px(11.0))
                                    .py(px(5.5))
                                    .rounded(px(7.0))
                                    .bg(btn_primary_bg)
                                    .border_1()
                                    .border_color(btn_primary_border)
                                    .opacity(if downloading { 0.65 } else { 1.0 })
                                    .when(!downloading, |d| {
                                        d.hover(move |s| {
                                            s.bg(btn_primary_hover_bg).border_color(accent)
                                        })
                                        .active(|s| s.opacity(0.85))
                                        .cursor_pointer()
                                        .on_click(
                                            cx.listener(|this, _, _, cx| {
                                                this.start_update_install(cx);
                                            }),
                                        )
                                    })
                                    .flex()
                                    .items_center()
                                    .gap(px(5.0))
                                    .text_size(px(11.2))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(accent)
                                    .child(
                                        svg()
                                            .path("icons/download.svg")
                                            .size(px(12.0))
                                            .text_color(accent),
                                    )
                                    .child(if downloading {
                                        tr("app_update_loading_btn", lang)
                                    } else {
                                        tr("app_update_btn", lang)
                                    }),
                            )
                            .when(!downloading, |d| {
                                d.child(
                                    div()
                                        .id("update-pill-dismiss-btn")
                                        .group("grp-update-dismiss")
                                        .size(px(24.0))
                                        .rounded(px(6.0))
                                        .hover(move |s| s.bg(surface_subtle))
                                        .cursor_pointer()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.dismiss_update_banner(cx);
                                        }))
                                        .child(
                                            svg()
                                                .path("icons/xmark.svg")
                                                .size(px(12.0))
                                                .text_color(text_muted)
                                                .group_hover("grp-update-dismiss", move |s| {
                                                    s.text_color(text_main)
                                                }),
                                        ),
                                )
                            }),
                    ),
            )
    }

    fn render_update_notes_modal(
        &self,
        info: &UpdateReleaseInfo,
        theme: &Theme,
        mode: ThemeMode,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let lang = self.settings.language;
        let downloading = self.update_downloading;
        let size_label = format_bytes_mb(info.installer_size);
        let has_checksum = info.checksums_url.is_some();
        let header_title = tr_app_update_available(lang, &info.version);
        let version_transition = format!("v{CURRENT_VERSION}  →  v{}", info.version);
        let localized_notes = localized_release_notes(&info.release_notes, lang);
        let notes_lines: Vec<String> = localized_notes
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect();

        let mut modal_bg = theme.bg_card_solid;
        modal_bg.a = 1.0;
        let backdrop_bg = if mode == ThemeMode::Light {
            rgba(0x0f172a59)
        } else {
            rgba(0x00000099)
        };
        let accent = theme.accent_cyan;
        let text_main = theme.text_main;
        let text_muted = theme.text_muted;
        let border_glass = theme.border_glass;
        let surface_subtle = theme.surface_subtle;
        let card_hover = theme.bg_card_hover;
        let status_done = theme.status_done;
        let status_error = theme.status_error;
        let btn_primary_bg = theme.btn_primary_gradient();
        let btn_primary_hover_bg = theme.btn_primary_hover_gradient();
        let btn_primary_border = theme.btn_primary_border();

        div()
            .id("update-modal-backdrop")
            .occlude()
            .absolute()
            .inset_0()
            .bg(backdrop_bg)
            .flex()
            .items_center()
            .justify_center()
            .p(px(24.0))
            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                cx.stop_propagation();
            })
            .on_click(cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                this.close_update_notes_modal(cx);
            }))
            .child(
                div()
                    .id("update-modal-dialog")
                    .w(px(520.0))
                    .max_w_full()
                    .p(px(22.0))
                    .rounded(px(14.0))
                    .bg(modal_bg)
                    .border_1()
                    .border_color(accent.opacity(0.5))
                    .shadow(vec![BoxShadow {
                        color: rgba(0x00000080).into(),
                        offset: point(px(0.0), px(14.0)),
                        blur_radius: px(36.0),
                        spread_radius: px(0.0),
                        inset: false,
                    }])
                    .on_click(|_, _, cx| {
                        cx.stop_propagation();
                    })
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    // Header
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(12.0))
                            .child(
                                div()
                                    .size(px(40.0))
                                    .flex_shrink_0()
                                    .rounded(px(10.0))
                                    .bg(theme.tab_active_gradient())
                                    .border_1()
                                    .border_color(accent.opacity(0.45))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(
                                        svg()
                                            .path("icons/sparkles.svg")
                                            .size(px(18.0))
                                            .text_color(accent),
                                    ),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap(px(4.0))
                                    .child(
                                        div()
                                            .text_size(px(16.0))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(text_main)
                                            .truncate()
                                            .child(header_title),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(8.0))
                                            .flex_wrap()
                                            .child(
                                                div()
                                                    .px(px(8.0))
                                                    .py(px(2.0))
                                                    .rounded(px(999.0))
                                                    .bg(theme.tab_active_gradient())
                                                    .border_1()
                                                    .border_color(accent.opacity(0.45))
                                                    .text_size(px(11.0))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(accent)
                                                    .child(version_transition),
                                            )
                                            .when(!size_label.is_empty(), |row| {
                                                row.child(
                                                    div()
                                                        .text_size(px(11.0))
                                                        .text_color(text_muted)
                                                        .child(size_label),
                                                )
                                            })
                                            .when(has_checksum, |row| {
                                                row.child(
                                                    div()
                                                        .px(px(7.0))
                                                        .py(px(2.0))
                                                        .rounded(px(999.0))
                                                        .bg(status_done.opacity(0.16))
                                                        .border_1()
                                                        .border_color(status_done.opacity(0.45))
                                                        .text_size(px(10.0))
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .text_color(status_done)
                                                        .child("SHA-256"),
                                                )
                                            }),
                                    ),
                            ),
                    )
                    // Scrollable Release Notes Box
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(text_muted)
                                    .child(tr("app_update_whats_new", lang)),
                            )
                            .child(
                                div()
                                    .id("update-notes-scroll")
                                    .track_scroll(&self.update_notes_scroll_handle)
                                    .w_full()
                                    .max_h(px(220.0))
                                    .overflow_y_scroll()
                                    .p(px(12.0))
                                    .rounded(px(10.0))
                                    .bg(theme.bg_input)
                                    .border_1()
                                    .border_color(border_glass)
                                    .flex()
                                    .flex_col()
                                    .gap(px(5.0))
                                    .child(if notes_lines.is_empty() {
                                        div()
                                            .text_size(px(12.0))
                                            .text_color(text_muted)
                                            .child(tr("app_update_no_notes", lang))
                                            .into_any_element()
                                    } else {
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(5.0))
                                            .children(notes_lines.into_iter().map(|line| {
                                                if let Some(heading) = line
                                                    .strip_prefix("### ")
                                                    .or_else(|| line.strip_prefix("## "))
                                                    .or_else(|| line.strip_prefix("# "))
                                                {
                                                    div()
                                                        .pt(px(3.0))
                                                        .text_size(px(12.2))
                                                        .font_weight(FontWeight::BOLD)
                                                        .text_color(text_main)
                                                        .child(heading.trim().replace("**", ""))
                                                        .into_any_element()
                                                } else if let Some(bullet) = line
                                                    .strip_prefix("- ")
                                                    .or_else(|| line.strip_prefix("* "))
                                                    .or_else(|| line.strip_prefix("• "))
                                                {
                                                    div()
                                                        .flex()
                                                        .items_start()
                                                        .gap(px(8.0))
                                                        .child(
                                                            div()
                                                                .mt(px(6.0))
                                                                .size(px(4.5))
                                                                .flex_shrink_0()
                                                                .rounded(px(999.0))
                                                                .bg(accent),
                                                        )
                                                        .child(
                                                            div()
                                                                .flex_1()
                                                                .min_w_0()
                                                                .text_size(px(12.0))
                                                                .text_color(text_muted)
                                                                .child(
                                                                    bullet
                                                                        .trim()
                                                                        .replace("**", "")
                                                                        .replace('`', ""),
                                                                ),
                                                        )
                                                        .into_any_element()
                                                } else {
                                                    div()
                                                        .text_size(px(12.0))
                                                        .text_color(text_muted)
                                                        .child(
                                                            line.replace("**", "").replace('`', ""),
                                                        )
                                                        .into_any_element()
                                                }
                                            }))
                                            .into_any_element()
                                    }),
                            ),
                    )
                    // Error or Downloading Status
                    .when_some(self.update_error.clone(), |d, err| {
                        d.child(
                            div()
                                .px(px(12.0))
                                .py(px(8.0))
                                .rounded(px(8.0))
                                .bg(theme.status_error_subtle)
                                .border_1()
                                .border_color(status_error.opacity(0.6))
                                .text_size(px(12.0))
                                .text_color(status_error)
                                .child(err),
                        )
                    })
                    .when(downloading, |d| {
                        d.child(
                            div()
                                .px(px(12.0))
                                .py(px(8.0))
                                .rounded(px(8.0))
                                .bg(accent.opacity(0.12))
                                .border_1()
                                .border_color(accent.opacity(0.45))
                                .text_size(px(12.0))
                                .text_color(accent)
                                .child(tr("app_update_downloading_long", lang)),
                        )
                    })
                    // Footer Buttons
                    .child(
                        div()
                            .w_full()
                            .pt(px(2.0))
                            .flex()
                            .items_center()
                            .justify_end()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .id("modal-update-later")
                                    .px(px(14.0))
                                    .py(px(7.5))
                                    .rounded(px(7.0))
                                    .bg(surface_subtle)
                                    .border_1()
                                    .border_color(border_glass)
                                    .opacity(if downloading { 0.5 } else { 1.0 })
                                    .when(!downloading, |b| {
                                        b.hover(move |s| s.bg(card_hover).border_color(text_muted))
                                            .active(|s| s.opacity(0.85))
                                            .cursor_pointer()
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.close_update_notes_modal(cx);
                                            }))
                                    })
                                    .text_size(px(12.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(text_main)
                                    .child(tr("app_update_later", lang)),
                            )
                            .child(
                                div()
                                    .id("modal-update-install")
                                    .px(px(16.0))
                                    .py(px(7.5))
                                    .rounded(px(7.0))
                                    .bg(btn_primary_bg)
                                    .border_1()
                                    .border_color(btn_primary_border)
                                    .opacity(if downloading { 0.65 } else { 1.0 })
                                    .when(!downloading, |b| {
                                        b.hover(move |s| {
                                            s.bg(btn_primary_hover_bg).border_color(accent)
                                        })
                                        .active(|s| s.opacity(0.85))
                                        .cursor_pointer()
                                        .on_click(
                                            cx.listener(|this, _, _, cx| {
                                                this.start_update_install(cx);
                                            }),
                                        )
                                    })
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .text_size(px(12.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(accent)
                                    .child(
                                        svg()
                                            .path("icons/download.svg")
                                            .size(px(13.0))
                                            .text_color(accent),
                                    )
                                    .child(if downloading {
                                        tr("app_update_installing_btn", lang)
                                    } else {
                                        tr("app_update_install_btn", lang)
                                    }),
                            ),
                    ),
            )
    }

    fn render_splash_overlay(&self) -> impl IntoElement {
        let cyan = rgb(0x00f2fe);
        let purple = rgb(0x9146ff);
        let pct = (self.startup_progress / 100.0).clamp(0.0, 1.0);

        div()
            .id("startup-splash")
            .occlude()
            .window_control_area(WindowControlArea::Drag)
            .absolute()
            .inset_0()
            .bg(rgb(0x080a0f))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            // Pulsing Logo Ring
            .child(
                div()
                    .relative()
                    .size(px(110.0))
                    .mb(px(28.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .rounded_full()
                            .border_3()
                            .border_color(cyan)
                            .with_animation(
                                "splash-pulse-ring",
                                Animation::new(Duration::from_millis(1800))
                                    .repeat()
                                    .with_easing(pulsating_between(0.45, 1.0)),
                                move |this, delta| {
                                    this.opacity(delta).shadow(vec![BoxShadow {
                                        color: rgba(0x00f2fe59).into(),
                                        offset: point(px(0.0), px(0.0)),
                                        blur_radius: px(delta.mul_add(10.0, 16.0)),
                                        spread_radius: px(0.0),
                                        inset: false,
                                    }])
                                },
                            ),
                    )
                    .child(splash_logo_image().map_or_else(
                        || {
                            img("icon.png")
                                .size(px(64.0))
                                .object_fit(ObjectFit::Contain)
                                .into_any_element()
                        },
                        |logo| {
                            img(logo)
                                .size(px(94.0))
                                .object_fit(ObjectFit::Contain)
                                .into_any_element()
                        },
                    )),
            )
            // Title
            .child(
                div()
                    .text_size(px(28.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(0xe0fcff))
                    .mb(px(8.0))
                    .child("Val's YouTube Downloader"),
            )
            // Subtitle
            .child(
                div()
                    .text_size(px(14.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(0x9ca3af))
                    .mb(px(24.0))
                    .child(self.startup_status.clone()),
            )
            // Progress Bar Track
            .child(
                div()
                    .w(px(280.0))
                    .h(px(6.0))
                    .rounded(px(3.0))
                    .bg(rgba(0xffffff0d))
                    .border_1()
                    .border_color(rgba(0xffffff14))
                    .overflow_hidden()
                    .child(
                        div()
                            .h_full()
                            .w(relative(pct))
                            .rounded(px(3.0))
                            .bg(linear_gradient(
                                90.0,
                                linear_color_stop(purple, 0.0),
                                linear_color_stop(cyan, 1.0),
                            ))
                            .shadow(vec![BoxShadow {
                                color: rgba(0x00f2fe59).into(),
                                offset: point(px(0.0), px(0.0)),
                                blur_radius: px(10.0),
                                spread_radius: px(0.0),
                                inset: false,
                            }]),
                    ),
            )
    }
}

impl Render for ValsDownloaderApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let active_mode = self.active_theme_mode();
        let theme = Theme::from_mode(active_mode);
        let lang = self.settings.language;

        let mut active_count = 0usize;
        let mut paused_count = 0usize;
        let mut finished_count = 0usize;
        for d in &self.downloads {
            if d.state == DownloadState::Paused {
                paused_count += 1;
            }
            if d.state.is_active() {
                active_count += 1;
            } else if d.state.is_finished() {
                finished_count += 1;
            }
        }

        let cancel_btn_text = if active_count > 1 {
            tr("btn_cancel_all", lang)
        } else {
            tr("btn_cancel", lang)
        };
        let start_btn_text = if paused_count > 1 {
            format!("{} ({paused_count})", tr("btn_start_all", lang))
        } else {
            tr("btn_start", lang).to_string()
        };

        let input_focused = self.url_input.read(cx).focus_handle(cx).is_focused(window)
            && window.is_window_active();
        let pill_bg = if input_focused {
            theme.bg_input_focus
        } else {
            theme.bg_input
        };
        let pill_border = if input_focused {
            theme.accent_cyan
        } else {
            theme.border_glass
        };

        let accent_cyan = theme.accent_cyan;
        let accent_cyan_subtle = theme.accent_cyan_subtle;
        let btn_primary_bg = theme.btn_primary_gradient();
        let btn_primary_hover_bg = theme.btn_primary_hover_gradient();
        let btn_primary_border = theme.btn_primary_border();
        let btn_secondary_hover_bg = theme.btn_secondary_hover_gradient();

        // Subtle ambient top cyber glow ONLY for Dark Blue (Indigo); Charcoal & Light stay pure neutral
        let bg_ambient = if active_mode == ThemeMode::DarkBlue {
            linear_gradient(
                180.0,
                linear_color_stop(theme.bg_dark.blend(theme.primary_purple.opacity(0.07)), 0.0),
                linear_color_stop(theme.bg_dark, 0.55),
            )
        } else {
            theme.bg_dark.into()
        };

        // Virtualized O(visible_rows) downloads list — zero per-frame Vec<DownloadItem> cloning!
        let list_content = if self.downloads.is_empty() {
            div()
                .id("downloads-empty-area")
                .size_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap(px(16.0))
                        .px(px(32.0))
                        .py(px(64.0))
                        .child(
                            svg()
                                .path("icons/arrow-down.svg")
                                .size(px(38.0))
                                .text_color(theme.text_dim)
                                .opacity(0.6),
                        )
                        .child(
                            div()
                                .text_size(px(13.6))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme.text_dim)
                                .child(tr("empty_state_lbl", lang)),
                        ),
                )
                .into_any_element()
        } else {
            let scroll_handle_for_paint = self.list_scroll_handle.clone();
            let sb_track_color = theme.track_bg;
            let sb_thumb_color = if self.scrollbar_drag_offset.is_some() || self.scrollbar_hovered {
                accent_cyan.opacity(0.80)
            } else {
                accent_cyan.opacity(0.45)
            };

            div()
                .relative()
                .size_full()
                .child(
                    uniform_list(
                        "downloads-scroll-area",
                        self.downloads.len(),
                        cx.processor(move |this, range: Range<usize>, _window, cx| {
                            let row_theme = this.active_theme();
                            let row_lang = this.settings.language;
                            range
                                .filter_map(|ix| this.downloads.get(ix).map(|item| (ix, item)))
                                .map(|(ix, item)| {
                                    let is_hov = this.hovered_row_id.as_ref() == Some(&item.id);
                                    render_download_row(
                                        item,
                                        row_lang,
                                        &row_theme,
                                        is_hov,
                                        ix == 0,
                                        cx,
                                    )
                                })
                                .collect()
                        }),
                    )
                    .size_full()
                    .track_scroll(&self.list_scroll_handle),
                )
                // Custom interactive overlay scrollbar synced directly with uniform_list's ScrollHandle
                .child(
                    div()
                        .id("downloads-scrollbar")
                        .occlude()
                        .absolute()
                        .top(px(6.0))
                        .bottom(px(6.0))
                        .right(px(4.0))
                        .w(px(10.0))
                        .when(self.scrollbar_metrics().is_some(), Styled::cursor_pointer)
                        .on_hover(cx.listener(|this, hovered, _, cx| {
                            if this.scrollbar_hovered != *hovered {
                                this.scrollbar_hovered = *hovered;
                                cx.notify();
                            }
                        }))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(Self::on_scrollbar_mouse_down),
                        )
                        .child(
                            canvas(
                                |_, _, _| {},
                                move |bounds, (), window, _cx| {
                                    let state = scroll_handle_for_paint.0.borrow();
                                    let base = &state.base_handle;
                                    let max_scroll = f32::from(base.max_offset().y);
                                    if max_scroll <= 1.0 {
                                        return;
                                    }
                                    let viewport_h = f32::from(base.bounds().size.height).max(1.0);
                                    let total_h = viewport_h + max_scroll;
                                    let track_h = f32::from(bounds.size.height).max(1.0);
                                    let thumb_h =
                                        ((viewport_h / total_h) * track_h).clamp(28.0, track_h);
                                    let scroll_y =
                                        (-f32::from(base.offset().y)).clamp(0.0, max_scroll);
                                    let travel = (track_h - thumb_h).max(1.0);
                                    let thumb_y = (scroll_y / max_scroll) * travel;

                                    let bar_x = bounds.origin.x + px(2.0);
                                    let bar_w = px(6.0);
                                    let radii = Corners::all(px(3.0));

                                    // Track
                                    let mut track_quad = fill(
                                        Bounds::new(
                                            point(bar_x, bounds.origin.y),
                                            size(bar_w, bounds.size.height),
                                        ),
                                        sb_track_color,
                                    );
                                    track_quad.corner_radii = radii;
                                    window.paint_quad(track_quad);

                                    // Thumb
                                    let mut thumb_quad = fill(
                                        Bounds::new(
                                            point(bar_x, bounds.origin.y + px(thumb_y)),
                                            size(bar_w, px(thumb_h)),
                                        ),
                                        sb_thumb_color,
                                    );
                                    thumb_quad.corner_radii = radii;
                                    window.paint_quad(thumb_quad);
                                },
                            )
                            .size_full(),
                        ),
                )
                .into_any_element()
        };

        let settings_open = self.settings_draft.is_some();
        let is_maximized = window.is_maximized();
        let surface_subtle = theme.surface_subtle;
        let text_main = theme.text_main;
        let text_muted = theme.text_muted;
        let border_glass = theme.border_glass;

        let mut root = div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .font_family("Segoe UI")
            .bg(bg_ambient)
            .text_color(text_main)
            .overflow_hidden()
            .on_mouse_move(cx.listener(Self::on_root_mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_root_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_root_mouse_up))
            // 0. Custom Window Titlebar Header (38px outer accounts cleanly for 1px DWM top edge + 1px bottom border)
            .child(
                div()
                    .w_full()
                    .h(px(38.0))
                    .flex_shrink_0()
                    .bg(theme.bg_card_solid)
                    .border_b_1()
                    .border_color(border_glass)
                    .flex()
                    .items_center()
                    // Draggable title region (native HTCAPTION drag, Aero Snap, double-click maximize)
                    .child(
                        div()
                            .id("custom-titlebar-drag")
                            .flex_1()
                            .h_full()
                            .pl(px(14.0))
                            .pr(px(10.0))
                            .flex()
                            .items_center()
                            .gap(px(9.0))
                            .window_control_area(WindowControlArea::Drag)
                            .child(titlebar_icon_image().map_or_else(
                                || {
                                    img("icon.png")
                                        .size(px(18.0))
                                        .object_fit(ObjectFit::Contain)
                                        .into_any_element()
                                },
                                |icon| {
                                    img(icon)
                                        .size(px(18.0))
                                        .object_fit(ObjectFit::Contain)
                                        .into_any_element()
                                },
                            ))
                            .child(
                                div()
                                    .text_size(px(12.2))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(text_main)
                                    .truncate()
                                    .child(tr("title", lang)),
                            ),
                    )
                    // Right cluster: Options button | Spacer | Minimize / Maximize / Close
                    .child(
                        div()
                            .h_full()
                            .flex()
                            .items_center()
                            .flex_shrink_0()
                            // Options Button left of Minimize (26px centered in 36px visual height)
                            .child(
                                div()
                                    .id("btn-open-settings")
                                    .group("titlebar-settings")
                                    .size(px(26.0))
                                    .mt(px(1.0))
                                    .rounded(px(6.0))
                                    .bg(if settings_open {
                                        btn_primary_bg
                                    } else {
                                        rgba(0x00000000).into()
                                    })
                                    .border_1()
                                    .border_color(if settings_open {
                                        accent_cyan.opacity(0.65)
                                    } else {
                                        rgba(0x00000000).into()
                                    })
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .hover(move |s| {
                                        s.bg(btn_secondary_hover_bg)
                                            .border_color(accent_cyan.opacity(0.6))
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.toggle_settings_view(cx);
                                    }))
                                    .child(
                                        svg()
                                            .path("icons/gear.svg")
                                            .size(px(14.0))
                                            .text_color(if settings_open {
                                                accent_cyan
                                            } else {
                                                text_muted
                                            })
                                            .group_hover("titlebar-settings", move |s| {
                                                s.text_color(accent_cyan)
                                            }),
                                    ),
                            )
                            // Vertical Spacer separating Options from Window Controls
                            .child(div().w(px(1.0)).h(px(16.0)).mx(px(8.0)).bg(border_glass))
                            // Minimize
                            .child(
                                div()
                                    .id("btn-win-min")
                                    .group("win-min")
                                    .w(px(42.0))
                                    .h_full()
                                    .window_control_area(WindowControlArea::Min)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .hover(move |s| s.bg(surface_subtle))
                                    .child(
                                        svg()
                                            .path("icons/win-minimize.svg")
                                            .size(px(11.0))
                                            .text_color(text_muted)
                                            .group_hover("win-min", move |s| {
                                                s.text_color(text_main)
                                            }),
                                    ),
                            )
                            // Maximize / Restore (enables native Windows 11 Snap Layouts)
                            .child(
                                div()
                                    .id("btn-win-max")
                                    .group("win-max")
                                    .w(px(42.0))
                                    .h_full()
                                    .window_control_area(WindowControlArea::Max)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .hover(move |s| s.bg(surface_subtle))
                                    .child(
                                        svg()
                                            .path(if is_maximized {
                                                "icons/win-restore.svg"
                                            } else {
                                                "icons/win-maximize.svg"
                                            })
                                            .size(px(11.0))
                                            .text_color(text_muted)
                                            .group_hover("win-max", move |s| {
                                                s.text_color(text_main)
                                            }),
                                    ),
                            )
                            // Close
                            .child(
                                div()
                                    .id("btn-win-close")
                                    .group("win-close")
                                    .w(px(44.0))
                                    .h_full()
                                    .window_control_area(WindowControlArea::Close)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .hover(|s| s.bg(rgb(0xe81123)))
                                    .child(
                                        svg()
                                            .path("icons/win-close.svg")
                                            .size(px(11.0))
                                            .text_color(text_muted)
                                            .group_hover("win-close", |s| {
                                                s.text_color(rgb(0xffffff))
                                            }),
                                    ),
                            ),
                    ),
            )
            // 1. URL Input Header Bar
            .child(
                div()
                    .w_full()
                    .px(px(32.0))
                    .py(px(14.0))
                    .bg(theme.bg_card)
                    .border_b_1()
                    .border_color(border_glass)
                    .flex()
                    .items_center()
                    .justify_center()
                    .flex_shrink_0()
                    // Center Search / URL Pill Bar
                    .child(
                        div()
                            .flex_1()
                            .max_w(px(520.0))
                            .mx_auto()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .pl(px(14.0))
                            .pr(px(4.0))
                            .py(px(2.0))
                            .rounded(px(20.0))
                            .bg(pill_bg)
                            .border_1()
                            .border_color(pill_border)
                            .child(self.url_input.clone())
                            .child(
                                div()
                                    .id("btn-paste-pill")
                                    .h(px(30.0))
                                    .px(px(16.0))
                                    .rounded(px(15.0))
                                    .bg(btn_primary_bg)
                                    .border_1()
                                    .border_color(btn_primary_border)
                                    .flex()
                                    .items_center()
                                    .gap(px(7.0))
                                    .flex_shrink_0()
                                    .text_size(px(12.8))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(accent_cyan)
                                    .cursor_pointer()
                                    .hover(move |s| {
                                        s.bg(btn_primary_hover_bg).border_color(accent_cyan)
                                    })
                                    .active(|s| s.opacity(0.85))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.paste_from_clipboard(cx);
                                    }))
                                    .child(
                                        svg()
                                            .path("icons/link.svg")
                                            .size(px(13.0))
                                            .text_color(accent_cyan),
                                    )
                                    .child(tr("paste_btn", lang)),
                            ),
                    ),
            );

        // 2. Lower Field: either full-bleed Options View or Controls + Downloads List
        if let Some(ref draft) = self.settings_draft {
            root = root.child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(render_settings_view(draft, &self.ytdlp_status, &theme, cx)),
            );
        } else {
            root = root
                // Control Row
                .child(
                    div()
                        .w_full()
                        .px(px(40.0))
                        .py(px(12.0))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(10.0))
                        .flex_shrink_0()
                        // Left: Start All / Start button when paused tracks (e.g. playlists) are waiting
                        .child(div().flex().items_center().when(paused_count > 0, |d| {
                            d.child(
                                div()
                                    .id("btn-start-all")
                                    .h(px(28.0))
                                    .px(px(13.0))
                                    .rounded(px(8.0))
                                    .bg(btn_primary_bg)
                                    .border_1()
                                    .border_color(btn_primary_border)
                                    .flex()
                                    .items_center()
                                    .gap(px(7.0))
                                    .text_size(px(12.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(accent_cyan)
                                    .cursor_pointer()
                                    .hover(move |s| {
                                        s.bg(btn_primary_hover_bg).border_color(accent_cyan)
                                    })
                                    .active(|s| s.opacity(0.85))
                                    .on_click(cx.listener(|this, _, _, _| {
                                        this.start_all_downloads();
                                    }))
                                    .child(
                                        svg()
                                            .path("icons/play.svg")
                                            .size(px(11.0))
                                            .text_color(accent_cyan),
                                    )
                                    .child(start_btn_text),
                            )
                        }))
                        // Right: Cancel All & Clear List controls
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(
                                    div()
                                        .id("btn-cancel-all")
                                        .px(px(8.0))
                                        .py(px(4.0))
                                        .rounded(px(4.0))
                                        .text_size(px(12.8))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(if active_count > 0 {
                                            accent_cyan
                                        } else {
                                            theme.text_dim
                                        })
                                        .when(active_count > 0, |d| {
                                            d.cursor_pointer()
                                                .hover(move |s| s.bg(accent_cyan_subtle))
                                                .on_click(cx.listener(|this, _, _, _| {
                                                    this.cancel_all_downloads();
                                                }))
                                        })
                                        .child(cancel_btn_text),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(theme.text_dim)
                                        .child("•"),
                                )
                                .child(
                                    div()
                                        .id("btn-clear-list")
                                        .px(px(8.0))
                                        .py(px(4.0))
                                        .rounded(px(4.0))
                                        .text_size(px(12.8))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(if finished_count > 0 {
                                            accent_cyan
                                        } else {
                                            theme.text_dim
                                        })
                                        .when(finished_count > 0, |d| {
                                            d.cursor_pointer()
                                                .hover(move |s| s.bg(accent_cyan_subtle))
                                                .on_click(cx.listener(|this, _, _, _| {
                                                    this.clear_finished();
                                                }))
                                        })
                                        .child(tr("btn_clear_list", lang)),
                                ),
                        ),
                )
                // Downloads Glass List Card
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .px(px(40.0))
                        .pb(px(32.0))
                        .child(
                            div()
                                .size_full()
                                .bg(theme.bg_card)
                                .border_1()
                                .border_color(theme.border_glass)
                                .rounded(px(12.0))
                                .overflow_hidden()
                                .shadow(vec![BoxShadow {
                                    color: rgba(0x0000004d).into(),
                                    offset: point(px(0.0), px(8.0)),
                                    blur_radius: px(32.0),
                                    spread_radius: px(0.0),
                                    inset: false,
                                }])
                                .child(list_content),
                        ),
                );
        }

        // 4. Bottom-Edge Update Notification Pill (placed cleanly at bottom, adapted to all 3 themes)
        if !self.is_app_loading
            && !self.update_banner_dismissed
            && !self.update_notes_open
            && self.settings_draft.is_none()
            && let Some(ref info) = self.update_available
        {
            root = root.child(self.render_update_pill(info, &theme, active_mode, cx));
        }

        // 5. Top-Sliding Floating Toast Notification (smooth slide in from top & back out)
        if let Some(ref msg) = self.toast_message {
            let toast_seq = self.toast_seq;
            let exiting = self.toast_exiting;
            let anim_id = SharedString::from(if exiting {
                format!("toast-slide-out-{toast_seq}")
            } else {
                format!("toast-slide-in-{toast_seq}")
            });
            let anim = if exiting {
                Animation::new(Duration::from_millis(250)).with_easing(|t| t * t * t)
            } else {
                Animation::new(Duration::from_millis(280)).with_easing(|t| 1.0 - (1.0 - t).powi(3))
            };
            let mut toast_bg = theme.bg_card_solid;
            toast_bg.a = 0.98;

            root = root.child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .child(
                        div()
                            .px(px(24.0))
                            .py(px(11.0))
                            .rounded(px(999.0))
                            .bg(toast_bg)
                            .border_1()
                            .border_color(accent_cyan.opacity(0.45))
                            .shadow(vec![BoxShadow {
                                color: rgba(0x00000080).into(),
                                offset: point(px(0.0), px(8.0)),
                                blur_radius: px(24.0),
                                spread_radius: px(0.0),
                                inset: false,
                            }])
                            .flex()
                            .items_center()
                            .gap(px(9.0))
                            .text_size(px(14.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(text_main)
                            .child(
                                svg()
                                    .path("icons/info.svg")
                                    .size(px(17.0))
                                    .text_color(accent_cyan),
                            )
                            .child(msg.clone()),
                    )
                    .with_animation(anim_id, anim, move |this, delta| {
                        let (y, opacity) = if exiting {
                            (delta.mul_add(-96.0, 48.0), (1.0 - delta).clamp(0.0, 1.0))
                        } else {
                            (delta.mul_add(96.0, -48.0), delta.clamp(0.0, 1.0))
                        };
                        this.top(px(y)).opacity(opacity)
                    }),
            );
        }

        // 6. Update Release Notes Modal Overlay
        if self.update_notes_open
            && let Some(ref info) = self.update_available
        {
            root = root.child(self.render_update_notes_modal(info, &theme, active_mode, cx));
        }

        // 7. Startup Splash Screen Overlay
        if self.is_app_loading {
            root = root.child(self.render_splash_overlay());
        }

        root
    }
}
