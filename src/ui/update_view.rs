use gpui::{
    AnyElement, BoxShadow, Context, FontWeight, MouseButton, ScrollHandle, div, point, prelude::*,
    px, rgba, svg,
};

use crate::app_updater::{
    CURRENT_VERSION, CachedReleaseNote, UpdateReleaseInfo, builtin_current_patchnote,
    format_bytes_mb, localized_release_notes, release_notes_preview, strip_inline_markdown,
};
use crate::i18n::{tr, tr_app_update_available, tr_app_update_ready_size};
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
/// and the Options Update tab (including cached patch notes history).
pub struct AppUpdateState {
    pub release: Option<UpdateReleaseInfo>,
    pub banner_dismissed: bool,
    pub notes_open: bool,
    pub downloading: bool,
    pub error: Option<String>,
    pub check_state: AppUpdateCheckState,
    pub patchnotes: Vec<CachedReleaseNote>,
    pub notes_scroll_handle: ScrollHandle,
}

impl AppUpdateState {
    pub fn new() -> Self {
        Self {
            release: None,
            banner_dismissed: false,
            notes_open: false,
            downloading: false,
            error: None,
            check_state: AppUpdateCheckState::Idle,
            patchnotes: vec![builtin_current_patchnote()],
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

pub fn render_markdown_note_line(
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
            .child(strip_inline_markdown(heading.trim()))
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
                    .child(strip_inline_markdown(bullet.trim())),
            )
            .into_any_element();
    }

    div()
        .text_size(px(12.0))
        .text_color(text_muted)
        .child(strip_inline_markdown(line))
        .into_any_element()
}

fn update_pill_subtitle(
    error: Option<&str>,
    downloading: bool,
    release_notes: &str,
    size_label: &str,
    lang: Language,
) -> String {
    if let Some(err) = error {
        return err.to_string();
    }
    if downloading {
        return tr("app_update_downloading_short", lang).to_string();
    }
    if let Some(line) = release_notes_preview(release_notes, lang) {
        return if size_label.is_empty() {
            line
        } else {
            format!("{line} • {size_label}")
        };
    }
    if !size_label.is_empty() {
        return tr_app_update_ready_size(lang, size_label);
    }
    tr("app_update_ready", lang).to_string()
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
    let downloading = state.downloading;
    let error = state.error.as_deref();
    let size_label = format_bytes_mb(info.installer_size);
    let version_text = tr_app_update_available(lang, &info.version);
    let sub_text = update_pill_subtitle(error, downloading, &info.release_notes, &size_label, lang);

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
                                    .on_click(cx.listener(
                                        |this, _, _, cx| {
                                            this.start_update_install(cx);
                                        },
                                    ))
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
                                    tr("update_btn", lang)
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

/// Centered Release Notes & Update confirmation overlay adapted to all three app themes.
pub fn render_update_notes_modal(
    state: &AppUpdateState,
    info: &UpdateReleaseInfo,
    lang: Language,
    theme: &Theme,
    mode: ThemeMode,
    cx: &Context<ValsDownloaderApp>,
) -> impl IntoElement {
    let downloading = state.downloading;
    let size_label = format_bytes_mb(info.installer_size);
    let has_checksum = info.checksums_url.is_some();
    let header_title = tr_app_update_available(lang, &info.version);
    let version_transition = format!("v{CURRENT_VERSION}  →  v{}", info.version);
    let localized_notes = localized_release_notes(&info.release_notes, lang);
    let notes_lines: Vec<String> = localized_notes
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect();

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
                                        .children(notes_lines.iter().map(|line| {
                                            render_markdown_note_line(
                                                line, accent, text_main, text_muted,
                                            )
                                        }))
                                        .into_any_element()
                                }),
                        ),
                )
                // Error or Downloading Status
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
                                    .on_click(cx.listener(
                                        |this, _, _, cx| {
                                            this.start_update_install(cx);
                                        },
                                    ))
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
