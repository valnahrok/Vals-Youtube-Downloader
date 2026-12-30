use std::borrow::Cow;

use gpui::{Context, FontWeight, ObjectFit, SharedString, div, img, prelude::*, px, rgba, svg};

use crate::downloader::{DownloadItem, DownloadState};
use crate::i18n::tr;
use crate::settings::{AudioFormat, Language};
use crate::theme::Theme;
use crate::ui::app_view::ValsDownloaderApp;
use crate::ui::circular_progress::render_circular_progress;

pub fn format_duration(sec: u64) -> String {
    if sec == 0 {
        return "00:00".to_string();
    }
    let h = sec / 3600;
    let m = (sec % 3600) / 60;
    let s = sec % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

pub fn format_bytes(bytes: u64) -> String {
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const KB: f64 = 1024.0;

    if bytes == 0 {
        return "0.0 MB".to_string();
    }
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else {
        format!("{:.0} KB", b / KB)
    }
}

pub fn format_subtitle(item: &DownloadItem, lang: Language) -> Cow<'static, str> {
    match item.state {
        DownloadState::Fetching => Cow::Borrowed(tr("fetching", lang)),
        DownloadState::Queued => Cow::Borrowed(tr("queued", lang)),
        DownloadState::Paused => Cow::Borrowed(tr("paused", lang)),
        DownloadState::Converting => Cow::Borrowed(tr("converting", lang)),
        DownloadState::Error => {
            let prefix = tr("error", lang);
            if item.error_msg.is_empty() {
                Cow::Borrowed(prefix)
            } else {
                Cow::Owned(format!("{prefix}: {}", item.error_msg))
            }
        }
        DownloadState::Downloading => {
            if item.downloaded_bytes == 0 && item.total_bytes == 0 && item.progress_percent <= 0.0 {
                return Cow::Borrowed(tr("starting_download", lang));
            }
            let dl_size = format_bytes(item.downloaded_bytes);
            let size_str = if item.total_bytes > 0 {
                format!("{dl_size} / {}", format_bytes(item.total_bytes))
            } else {
                dl_size
            };
            if item.speed.as_ref() == "N/A" {
                Cow::Owned(size_str)
            } else {
                Cow::Owned(format!("{} · {} · {}", item.speed, item.eta, size_str))
            }
        }
        DownloadState::Completed => {
            let dur = format_duration(item.duration);
            let size_str = format_bytes(item.total_bytes);
            let fmt = item.format.upper_str();
            let bitrate: Cow<'_, str> = match item.format {
                AudioFormat::Ogg => {
                    if item.bitrate.contains("128") {
                        Cow::Borrowed("128k")
                    } else if item.bitrate.contains("192") {
                        Cow::Borrowed("192k")
                    } else {
                        Cow::Borrowed("320k")
                    }
                }
                AudioFormat::Mp3 => Cow::Owned(item.bitrate.replace("kbps", "k")),
                AudioFormat::Mp4 => Cow::Borrowed(item.bitrate.as_str()),
            };
            let channel = if item.channel.is_empty() {
                "Creator"
            } else {
                &item.channel
            };
            Cow::Owned(format!(
                "{dur} · {size_str} · {fmt} · {bitrate} · {channel}"
            ))
        }
    }
}

pub fn render_download_row(
    item: &DownloadItem,
    lang: Language,
    theme: &Theme,
    is_hovered: bool,
    is_first: bool,
    cx: &Context<ValsDownloaderApp>,
) -> impl IntoElement + use<> {
    let dl_id = item.id.clone();
    let row_id = SharedString::from(format!("row-{}", item.id));
    let thumb_group = SharedString::from(format!("thumb-{}", item.id));

    let subtitle: SharedString = match format_subtitle(item, lang) {
        Cow::Borrowed(s) => SharedString::new_static(s),
        Cow::Owned(s) => SharedString::from(s),
    };
    let is_completed = item.state == DownloadState::Completed;
    let is_error = item.state == DownloadState::Error;
    let is_finished = item.state.is_finished();

    // Thumbnail widget (80x45, rounded-6, play overlay on hover when completed)
    let id_for_play = dl_id.clone();
    let accent_cyan = theme.accent_cyan;
    let accent_cyan_glow = theme.accent_cyan_glow;
    let mut thumb_box = div()
        .group(thumb_group.clone())
        .relative()
        .w(px(80.0))
        .h(px(45.0))
        .rounded(px(6.0))
        .overflow_hidden()
        .bg(theme.thumb_placeholder)
        .border_1()
        .border_color(theme.border_glass)
        .flex_shrink_0();

    if let Some(ref image) = item.thumbnail {
        thumb_box = thumb_box.child(img(image.clone()).size_full().object_fit(ObjectFit::Cover));
    } else {
        thumb_box = thumb_box.child(
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    svg()
                        .path("icons/music.svg")
                        .size(px(16.0))
                        .text_color(theme.text_dim),
                ),
        );
    }

    if is_completed {
        thumb_box = thumb_box.child(
            div()
                .id(SharedString::from(format!("play-overlay-{}", item.id)))
                .absolute()
                .inset_0()
                .bg(rgba(0x00000080))
                .opacity(0.0)
                .group_hover(thumb_group, |s| s.opacity(1.0))
                .hover(move |s| s.bg(accent_cyan_glow).text_color(accent_cyan))
                .cursor_pointer()
                .flex()
                .items_center()
                .justify_center()
                .text_color(gpui::white())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.play_file(&id_for_play, cx);
                }))
                .child(
                    svg()
                        .path("icons/play.svg")
                        .size(px(16.0))
                        .text_color(gpui::white()),
                ),
        );
    }

    // Right section: progress ring / status label + action icon buttons
    let mut right = div()
        .flex()
        .items_center()
        .gap(px(18.0))
        .ml(px(20.0))
        .flex_shrink_0();

    if matches!(
        item.state,
        DownloadState::Downloading | DownloadState::Converting | DownloadState::Fetching
    ) {
        let is_starting = item.state == DownloadState::Downloading
            && item.downloaded_bytes == 0
            && item.total_bytes == 0
            && item.progress_percent <= 0.0;
        right = right.child(render_circular_progress(
            &item.id,
            item.progress_percent,
            item.state,
            is_starting,
            theme,
        ));
    }

    if is_finished && !is_hovered {
        let (status_text, status_color) = if is_completed {
            (tr("done", lang), theme.status_done)
        } else {
            (tr("error", lang), theme.status_error)
        };
        right = right.child(
            div()
                .min_w(px(70.0))
                .flex()
                .justify_end()
                .text_size(px(12.8))
                .font_weight(FontWeight::BOLD)
                .text_color(status_color)
                .child(status_text),
        );
    }

    let mut actions = div().flex().items_center().gap(px(6.0));
    let accent_hover_bg = theme.accent_cyan_subtle;
    let err_color = theme.status_error;
    let err_bg = theme.status_error_subtle;
    let muted = theme.text_muted;

    if item.state.is_active() {
        if item.state == DownloadState::Downloading {
            let id_pause = dl_id.clone();
            let grp = SharedString::from(format!("grp-pause-{}", item.id));
            actions = actions.child(
                div()
                    .id(SharedString::from(format!("pause-{}", item.id)))
                    .group(grp.clone())
                    .size(px(28.0))
                    .rounded(px(6.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(move |s| s.bg(accent_hover_bg))
                    .on_click(cx.listener(move |this, _, _, _| {
                        this.pause_download(id_pause.clone());
                    }))
                    .child(
                        svg()
                            .path("icons/pause.svg")
                            .size(px(13.0))
                            .text_color(muted)
                            .group_hover(grp, move |s| s.text_color(accent_cyan)),
                    ),
            );
        } else if item.state == DownloadState::Paused {
            let id_resume = dl_id.clone();
            let grp = SharedString::from(format!("grp-resume-{}", item.id));
            actions = actions.child(
                div()
                    .id(SharedString::from(format!("resume-{}", item.id)))
                    .group(grp.clone())
                    .size(px(28.0))
                    .rounded(px(6.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(move |s| s.bg(accent_hover_bg))
                    .on_click(cx.listener(move |this, _, _, _| {
                        this.resume_download(id_resume.clone());
                    }))
                    .child(
                        svg()
                            .path("icons/play.svg")
                            .size(px(13.0))
                            .text_color(muted)
                            .group_hover(grp, move |s| s.text_color(accent_cyan)),
                    ),
            );
        }

        let id_cancel = dl_id.clone();
        let grp = SharedString::from(format!("grp-cancel-{}", item.id));
        actions = actions.child(
            div()
                .id(SharedString::from(format!("cancel-{}", item.id)))
                .group(grp.clone())
                .size(px(28.0))
                .rounded(px(6.0))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(move |s| s.bg(err_bg))
                .on_click(cx.listener(move |this, _, _, _| {
                    this.cancel_download(id_cancel.clone());
                }))
                .child(
                    svg()
                        .path("icons/xmark.svg")
                        .size(px(14.0))
                        .text_color(muted)
                        .group_hover(grp, move |s| s.text_color(err_color)),
                ),
        );
    } else if is_finished && is_hovered {
        if is_completed {
            let id_folder = dl_id.clone();
            let grp = SharedString::from(format!("grp-folder-{}", item.id));
            actions = actions.child(
                div()
                    .id(SharedString::from(format!("folder-{}", item.id)))
                    .group(grp.clone())
                    .size(px(28.0))
                    .rounded(px(6.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(move |s| s.bg(accent_hover_bg))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_folder(&id_folder, cx);
                    }))
                    .child(
                        svg()
                            .path("icons/folder.svg")
                            .size(px(14.0))
                            .text_color(muted)
                            .group_hover(grp, move |s| s.text_color(accent_cyan)),
                    ),
            );
        }

        if is_completed || is_error {
            let id_remove = dl_id.clone();
            let grp = SharedString::from(format!("grp-remove-{}", item.id));
            actions = actions.child(
                div()
                    .id(SharedString::from(format!("remove-{}", item.id)))
                    .group(grp.clone())
                    .size(px(28.0))
                    .rounded(px(6.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(move |s| s.bg(err_bg))
                    .on_click(cx.listener(move |this, _, _, _| {
                        this.remove_download(id_remove.clone());
                    }))
                    .child(
                        svg()
                            .path("icons/trash.svg")
                            .size(px(14.0))
                            .text_color(muted)
                            .group_hover(grp, move |s| s.text_color(err_color)),
                    ),
            );
        }
    }

    right = right.child(actions);

    let id_hover = dl_id;
    let row_bg = if is_hovered {
        theme.bg_card_hover
    } else {
        gpui::transparent_black()
    };

    div()
        .id(row_id)
        .h(px(72.0))
        .w_full()
        .when(is_first, |d| d.rounded_t(px(11.0)))
        .flex()
        .items_center()
        .justify_between()
        .px(px(24.0))
        .bg(row_bg)
        .border_b_1()
        .border_color(theme.border_glass)
        .on_hover(cx.listener(move |this, hovered, _, cx| {
            if *hovered {
                this.set_hovered_row(Some(id_hover.clone()), cx);
            } else if this.hovered_row_id.as_ref() == Some(&id_hover) {
                this.set_hovered_row(None, cx);
            }
        }))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(16.0))
                .flex_1()
                .min_w_0()
                .child(thumb_box)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(3.0))
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .text_size(px(13.6))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.text_main)
                                .truncate()
                                .child(item.title.clone()),
                        )
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(theme.text_muted)
                                .truncate()
                                .child(subtitle),
                        ),
                ),
        )
        .child(right)
}
