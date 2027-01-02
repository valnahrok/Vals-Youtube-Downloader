use gpui::{
    AnyElement, BoxShadow, Context, FontWeight, MouseButton, ScrollHandle, SharedString, div,
    linear_color_stop, linear_gradient, point, prelude::*, px, relative, rgba, svg,
};

use crate::app_updater::{
    CURRENT_VERSION, UpdateReleaseInfo, format_bytes_mb, localized_release_notes,
    release_notes_preview, strip_inline_markdown,
};
use crate::i18n::{t, tr_app_update_available, tr_app_update_ready_size};
use crate::settings::{Language, ThemeMode};
use crate::theme::Theme;
use crate::ui::app_view::ValsDownloaderApp;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppUpdateCheckState {
    Idle,
    Checking,
    UpToDate,
    UpdateAvailable,
    Error(String),
}

/// Encapsulates all UI state for the in-app auto-updater pill, release notes modal,
/// and the Options Update tab.
pub struct AppUpdateState {
    pub release: Option<UpdateReleaseInfo>,
    pub banner_dismissed: bool,
    pub notes_open: bool,
    pub downloading: bool,
    pub download_progress: f32,
    pub error: Option<String>,
    pub check_state: AppUpdateCheckState,
    pub notes_scroll_handle: ScrollHandle,
}

impl AppUpdateState {
    pub fn new() -> Self {
        Self {
            release: None,
            banner_dismissed: false,
            notes_open: false,
            downloading: false,
            download_progress: 0.0,
            error: None,
            check_state: AppUpdateCheckState::Idle,
            notes_scroll_handle: ScrollHandle::new(),
        }
    }

    pub const fn visible_pill_release(&self) -> Option<&UpdateReleaseInfo> {
        if self.banner_dismissed || self.notes_open {
            return None;
        }
        self.release.as_ref()
    }

    pub const fn visible_modal_release(&self) -> Option<&UpdateReleaseInfo> {
        if !self.notes_open {
            return None;
        }
        self.release.as_ref()
    }
}

/// Formats a single Markdown line (heading, bullet, or plain paragraph) into a GPUI element.
/// Owning the stripped text at the GPUI boundary is required because `line` borrows a transient frame buffer.
fn render_markdown_note_line(
    line: &str,
    accent: gpui::Hsla,
    text_main: gpui::Hsla,
    text_muted: gpui::Hsla,
) -> AnyElement {
    if let Some(heading) = line
        .strip_prefix("### ")
        .or_else(|| line.strip_prefix("## "))
        .or_else(|| line.strip_prefix("# "))
    {
        return div()
            .pt(px(3.0))
            .text_size(px(12.2))
            .font_weight(FontWeight::BOLD)
            .text_color(text_main)
            .child(strip_inline_markdown(heading.trim()).into_owned())
            .into_any_element();
    }

    if let Some(bullet) = line
        .strip_prefix("- ")
        .or_else(|| line.strip_prefix("* "))
        .or_else(|| line.strip_prefix("• "))
    {
        return div()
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
                    .child(strip_inline_markdown(bullet.trim()).into_owned()),
            )
            .into_any_element();
    }

    div()
        .text_size(px(12.0))
        .text_color(text_muted)
        .child(strip_inline_markdown(line).into_owned())
        .into_any_element()
}

/// Compact or full-width horizontal download progress bar shared by the bottom update pill,
/// the Release Notes modal, and the Options Update tab.
pub fn render_update_progress_bar(progress: f32, theme: &Theme, compact: bool) -> impl IntoElement {
    let clamped = progress.clamp(0.0, 1.0);
    // Keep a small visible lead sliver as soon as the download starts for immediate visual feedback
    let fill_frac = clamped.max(0.04);
    let pct_display = (clamped * 100.0).round() as u32;
    let bar_h = if compact { px(6.0) } else { px(7.0) };

    div()
        .flex()
        .items_center()
        .gap(px(10.0))
        .when(compact, |d| d.w(px(170.0)).flex_shrink_0())
        .when(!compact, Styled::w_full)
        .child(
            div()
                .flex_1()
                .h(bar_h)
                .rounded(px(999.0))
                .bg(theme.track_bg)
                .border_1()
                .border_color(theme.border_glass)
                .overflow_hidden()
                .child(div().h_full().w(relative(fill_frac)).rounded(px(999.0)).bg(
                    linear_gradient(
                        90.0,
                        linear_color_stop(theme.primary_purple, 0.0),
                        linear_color_stop(theme.accent_cyan, 1.0),
                    ),
                )),
        )
        .child(
            div()
                .min_w(px(34.0))
                .flex()
                .justify_end()
                .text_size(if compact { px(11.0) } else { px(12.0) })
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.accent_cyan)
                .child(format!("{pct_display}%")),
        )
}

fn update_pill_subtitle(
    error: Option<&str>,
    release_notes: &str,
    size_label: Option<&str>,
    lang: Language,
) -> SharedString {
    let s = t(lang);
    if let Some(err) = error {
        return SharedString::from(err.to_string());
    }
    if let Some(line) = release_notes_preview(release_notes, lang) {
        return match size_label {
            Some(sz) => SharedString::from(format!("{line} • {sz}")),
            None => SharedString::from(line),
        };
    }
    size_label.map_or_else(
        || SharedString::new_static(s.updater_ready),
        |sz| SharedString::from(tr_app_update_ready_size(lang, sz)),
    )
}

/// Compact bottom-edge notification pill styled for Dark Blue, Charcoal, and Light themes.
pub fn render_update_pill(
    state: &AppUpdateState,
    info: &UpdateReleaseInfo,
    lang: Language,
    theme: &Theme,
    mode: ThemeMode,
    cx: &Context<ValsDownloaderApp>,
) -> impl IntoElement {
    let s = t(lang);
    let downloading = state.downloading;
    let error = state.error.as_deref();
    let size_label = format_bytes_mb(info.installer_size);
    let version_text = tr_app_update_available(lang, &info.version);
    let sub_text = (!downloading)
        .then(|| update_pill_subtitle(error, &info.release_notes, size_label.as_deref(), lang));

    let mut pill_bg = theme.bg_card_solid;
    pill_bg.a = 0.98;
    let accent = theme.accent_cyan;
    let border_col = if error.is_some() {
        theme.status_error.opacity(0.85)
    } else {
        accent.opacity(0.55)
    };
    let shadow_col = if mode == ThemeMode::Light {
        rgba(0x0f17_2a28)
    } else {
        rgba(0x0000_0090)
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
                // Version title (+ single-line preview when idle; hidden during download for clarity)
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
                        .when_some(sub_text, |col, text| {
                            col.child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(if error.is_some() {
                                        theme.status_error
                                    } else {
                                        text_muted
                                    })
                                    .truncate()
                                    .child(text),
                            )
                        }),
                )
                // Right area: live progress bar while downloading, or action buttons when idle
                .child(if downloading {
                    render_update_progress_bar(state.download_progress, theme, true)
                        .into_any_element()
                } else {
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
                                .child(s.updater_release_notes_btn),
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
                                .hover(move |s| s.bg(btn_primary_hover_bg).border_color(accent))
                                .active(|s| s.opacity(0.85))
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.start_update_install(cx);
                                }))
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
                                .child(s.common_update),
                        )
                        .child(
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
                        .into_any_element()
                }),
        )
}

/// Centered Release Notes & Update confirmation overlay adapted to all three app themes.
pub fn render_update_notes_modal(
    state: &AppUpdateState,
    info: &UpdateReleaseInfo,
    lang: Language,
    theme: &Theme,
    mode: ThemeMode,
    cx: &Context<ValsDownloaderApp>,
) -> impl IntoElement {
    let s = t(lang);
    let downloading = state.downloading;
    let size_label = format_bytes_mb(info.installer_size);
    let has_checksum = info.checksums_url.is_some();
    let header_title = tr_app_update_available(lang, &info.version);
    let version_transition = format!("v{CURRENT_VERSION}  →  v{}", info.version);
    let localized_notes = localized_release_notes(&info.release_notes, lang);
    let mut notes_lines = localized_notes
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .peekable();

    let mut modal_bg = theme.bg_card_solid;
    modal_bg.a = 1.0;
    let backdrop_bg = if mode == ThemeMode::Light {
        rgba(0x0f17_2a59)
    } else {
        rgba(0x0000_0099)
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
                    color: rgba(0x0000_0080).into(),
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
                                        .when_some(size_label, |row, sz| {
                                            row.child(
                                                div()
                                                    .text_size(px(11.0))
                                                    .text_color(text_muted)
                                                    .child(sz),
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
                                .child(s.updater_whats_new),
                        )
                        .child(
                            div()
                                .id("update-notes-scroll")
                                .track_scroll(&state.notes_scroll_handle)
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
                                .child(if notes_lines.peek().is_none() {
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(text_muted)
                                        .child(s.updater_no_notes)
                                        .into_any_element()
                                } else {
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(5.0))
                                        .children(notes_lines.map(|line| {
                                            render_markdown_note_line(
                                                line, accent, text_main, text_muted,
                                            )
                                        }))
                                        .into_any_element()
                                }),
                        ),
                )
                // Error Banner
                .when_some(state.error.clone(), |d, err| {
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
                // Footer: live progress bar while downloading, or Later / Install buttons when idle
                .child(if downloading {
                    div()
                        .w_full()
                        .pt(px(6.0))
                        .child(render_update_progress_bar(
                            state.download_progress,
                            theme,
                            false,
                        ))
                        .into_any_element()
                } else {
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
                                .hover(move |s| s.bg(card_hover).border_color(text_muted))
                                .active(|s| s.opacity(0.85))
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.close_update_notes_modal(cx);
                                }))
                                .text_size(px(12.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(text_main)
                                .child(s.common_later),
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
                                .hover(move |s| s.bg(btn_primary_hover_bg).border_color(accent))
                                .active(|s| s.opacity(0.85))
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.start_update_install(cx);
                                }))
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
                                .child(s.updater_install_btn),
                        )
                        .into_any_element()
                }),
        )
}
