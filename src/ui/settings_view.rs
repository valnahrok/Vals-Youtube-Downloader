use std::borrow::Cow;

use gpui::{
    Anchor, BoxShadow, Context, FontWeight, ObjectFit, Pixels, SharedString, anchored, deferred,
    div, img, linear_color_stop, linear_gradient, point, prelude::*, px, rgb, rgba, svg,
};

use crate::app_updater::{
    CURRENT_VERSION, format_bytes_mb, is_newer_version, localized_release_notes, parse_semver,
};
use crate::assets::about_icon_image;
use crate::i18n::{
    tr, tr_app_update_available, tr_app_update_up_to_date, tr_update_error, tr_update_finished,
};
use crate::platform::open_url;
use crate::settings::{AppSettings, AudioFormat, Language, ThemeMode};
use crate::theme::Theme;
use crate::ui::app_view::ValsDownloaderApp;
use crate::ui::update_view::{AppUpdateCheckState, AppUpdateState, render_markdown_note_line};
use crate::updater::{YtdlpStatus, YtdlpUpdateState};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    General,
    Themes,
    Ytdlp,
    Update,
    About,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenDropdown {
    None,
    Language,
    Format,
    Bitrate,
    Concurrent,
}

#[derive(Debug, Clone)]
pub struct SettingsDraft {
    pub settings: AppSettings,
    pub active_tab: SettingsTab,
    pub open_dropdown: OpenDropdown,
}

impl SettingsDraft {
    pub fn from_settings(settings: &AppSettings) -> Self {
        Self {
            settings: settings.clone(),
            active_tab: SettingsTab::General,
            open_dropdown: OpenDropdown::None,
        }
    }
}

pub fn render_settings_view(
    draft: &SettingsDraft,
    ytdlp_status: &YtdlpStatus,
    app_update: &AppUpdateState,
    theme: &Theme,
    cx: &Context<ValsDownloaderApp>,
) -> impl IntoElement {
    let lang = draft.settings.language;
    let active_tab = draft.active_tab;

    let accent_cyan = theme.accent_cyan;
    let text_main = theme.text_main;
    let text_muted = theme.text_muted;
    let surface_subtle = theme.surface_subtle;
    let cancel_hover_bg = theme.bg_card_hover;
    let border_glass = theme.border_glass;
    let btn_primary_bg = theme.btn_primary_gradient();
    let btn_primary_hover_bg = theme.btn_primary_hover_gradient();
    let btn_primary_border = theme.btn_primary_border();

    // Full-bleed inline Options view occupying the entire lower field edge-to-edge
    div()
        .id("settings-inline-card")
        .size_full()
        .bg(theme.bg_card)
        .flex()
        .flex_col()
        .overflow_hidden()
        .on_click(cx.listener(|this, _, _, cx| {
            this.close_settings_dropdown(cx);
        }))
        // Top Segmented Tab Bar (Allgemein | YT-DLP | Info)
        .child(
            div()
                .flex_shrink_0()
                .w_full()
                .px(px(28.0))
                .py(px(12.0))
                .border_b_1()
                .border_color(border_glass)
                .child(
                    div()
                        .w_full()
                        .p(px(4.0))
                        .rounded(px(10.0))
                        .bg(theme.bg_input)
                        .border_1()
                        .border_color(border_glass)
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .child(render_top_tab(
                            "tab-general",
                            tr("tab_general", lang),
                            active_tab == SettingsTab::General,
                            theme,
                            cx.listener(|this, _, _, cx| {
                                this.set_settings_tab(SettingsTab::General, cx);
                            }),
                        ))
                        .child(render_top_tab(
                            "tab-themes",
                            tr("tab_themes", lang),
                            active_tab == SettingsTab::Themes,
                            theme,
                            cx.listener(|this, _, _, cx| {
                                this.set_settings_tab(SettingsTab::Themes, cx);
                            }),
                        ))
                        .child(render_top_tab(
                            "tab-ytdlp",
                            tr("tab_ytdlp", lang),
                            active_tab == SettingsTab::Ytdlp,
                            theme,
                            cx.listener(|this, _, _, cx| {
                                this.set_settings_tab(SettingsTab::Ytdlp, cx);
                            }),
                        ))
                        .child(render_top_tab(
                            "tab-update",
                            tr("tab_update", lang),
                            active_tab == SettingsTab::Update,
                            theme,
                            cx.listener(|this, _, _, cx| {
                                this.set_settings_tab(SettingsTab::Update, cx);
                            }),
                        ))
                        .child(render_top_tab(
                            "tab-about",
                            tr("tab_about", lang),
                            active_tab == SettingsTab::About,
                            theme,
                            cx.listener(|this, _, _, cx| {
                                this.set_settings_tab(SettingsTab::About, cx);
                            }),
                        )),
                ),
        )
        // Scrollable Tab Content Area
        .child(
            div()
                .id("settings-content-scroll")
                .flex_1()
                .min_h_0()
                .w_full()
                .overflow_y_scroll()
                .px(px(36.0))
                .py(px(20.0))
                .child(match active_tab {
                    SettingsTab::General => render_general_tab(draft, theme, cx).into_any_element(),
                    SettingsTab::Themes => render_themes_tab(draft, theme, cx).into_any_element(),
                    SettingsTab::Ytdlp => {
                        render_ytdlp_tab(lang, ytdlp_status, theme, cx).into_any_element()
                    }
                    SettingsTab::Update => {
                        render_app_update_tab(lang, app_update, theme, cx).into_any_element()
                    }
                    SettingsTab::About => render_about_tab(lang, theme).into_any_element(),
                }),
        )
        // Footer (pinned flush at the bottom of the lower field)
        .child(
            div()
                .flex_shrink_0()
                .px(px(28.0))
                .py(px(12.0))
                .bg(theme.sidebar_bg)
                .border_t_1()
                .border_color(border_glass)
                .flex()
                .justify_end()
                .items_center()
                .gap(px(8.0))
                .child(
                    div()
                        .id("btn-settings-cancel")
                        .px(px(14.0))
                        .py(px(7.0))
                        .rounded(px(6.0))
                        .bg(surface_subtle)
                        .border_1()
                        .border_color(border_glass)
                        .text_size(px(13.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(text_main)
                        .cursor_pointer()
                        .hover(move |s| s.bg(cancel_hover_bg).border_color(text_muted))
                        .active(|s| s.opacity(0.85))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.close_settings_view(cx);
                        }))
                        .child(tr("cancel_btn", lang)),
                )
                .child(
                    div()
                        .id("btn-settings-save")
                        .px(px(20.0))
                        .py(px(7.0))
                        .rounded(px(6.0))
                        .bg(btn_primary_bg)
                        .border_1()
                        .border_color(btn_primary_border)
                        .text_size(px(13.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(accent_cyan)
                        .cursor_pointer()
                        .hover(move |s| s.bg(btn_primary_hover_bg).border_color(accent_cyan))
                        .active(|s| s.opacity(0.85))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.save_settings_draft(cx);
                        }))
                        .child(tr("save_btn", lang)),
                ),
        )
}

fn render_top_tab(
    id: &'static str,
    label: &'static str,
    active: bool,
    theme: &Theme,
    on_click: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    let text_main = theme.text_main;
    let text_muted = theme.text_muted;
    let surface_subtle = theme.surface_subtle;
    let accent = theme.accent_cyan;
    let active_bg = theme.tab_active_gradient();

    let mut el = div()
        .id(id)
        .flex_1()
        .py(px(7.5))
        .px(px(12.0))
        .rounded(px(7.0))
        .border_1()
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(13.0))
        .font_weight(FontWeight::SEMIBOLD)
        .cursor_pointer()
        .on_click(on_click);

    if active {
        el = el
            .bg(active_bg)
            .border_color(accent.opacity(0.65))
            .text_color(accent);
    } else {
        el = el
            .border_color(rgba(0x00000000))
            .text_color(text_muted)
            .hover(move |s| s.bg(surface_subtle).text_color(text_main));
    }

    el.child(label)
}

fn render_field_label(text: &str, theme: &Theme) -> impl IntoElement {
    div()
        .text_size(px(12.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.text_muted)
        .child(text.trim_end_matches(':').to_string())
}

#[allow(clippy::too_many_arguments)]
fn render_dropdown<T: Copy + PartialEq + 'static>(
    id: &'static str,
    dropdown_kind: OpenDropdown,
    current_open: OpenDropdown,
    selected: T,
    options: &[(T, Cow<'static, str>)],
    menu_width: Pixels,
    theme: &Theme,
    cx: &Context<ValsDownloaderApp>,
    on_select: impl Fn(&mut ValsDownloaderApp, T, &mut Context<ValsDownloaderApp>) + Copy + 'static,
) -> impl IntoElement {
    let is_open = current_open == dropdown_kind;
    let selected_label: SharedString = options.iter().find(|(v, _)| *v == selected).map_or_else(
        SharedString::default,
        |(_, l)| match l {
            Cow::Borrowed(s) => SharedString::new_static(s),
            Cow::Owned(s) => SharedString::from(s.clone()),
        },
    );

    let accent = theme.accent_cyan;
    let border = if is_open { accent } else { theme.border_glass };
    let option_hover = theme.dropdown_option_hover;
    let option_selected = theme.tab_active_gradient();
    let text_main = theme.text_main;

    let mut container = div().flex().flex_col().w_full().child(
        div()
            .id(SharedString::from(format!("select-trigger-{id}")))
            .w_full()
            .px(px(12.0))
            .py(px(8.5))
            .rounded(px(8.0))
            .bg(theme.bg_input)
            .border_1()
            .border_color(border)
            .flex()
            .items_center()
            .justify_between()
            .cursor_pointer()
            .hover(move |s| s.border_color(accent))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.toggle_settings_dropdown(dropdown_kind, cx);
            }))
            .child(
                div()
                    .text_size(px(13.0))
                    .text_color(text_main)
                    .truncate()
                    .child(selected_label),
            )
            .child(
                svg()
                    .path(if is_open {
                        "icons/chevron-up.svg"
                    } else {
                        "icons/chevron-down.svg"
                    })
                    .size(px(12.0))
                    .text_color(theme.text_muted),
            ),
    );

    if is_open {
        let mut menu_bg = theme.bg_card_solid;
        menu_bg.a = 1.0;

        let mut menu = div()
            .id(SharedString::from(format!("select-menu-{id}")))
            .occlude()
            .w(menu_width)
            .bg(menu_bg)
            .border_1()
            .border_color(theme.border_glass)
            .rounded(px(8.0))
            .overflow_hidden()
            .flex()
            .flex_col()
            .shadow(vec![BoxShadow {
                color: rgba(0x0000008c).into(),
                offset: point(px(0.0), px(10.0)),
                blur_radius: px(28.0),
                spread_radius: px(0.0),
                inset: false,
            }])
            .on_click(|_, _, cx| cx.stop_propagation());

        for (idx, (val, label)) in options.iter().enumerate() {
            let val = *val;
            let is_sel = val == selected;
            let opt_id = SharedString::from(format!("select-opt-{id}-{idx}"));
            let label_str: SharedString = match label {
                Cow::Borrowed(s) => SharedString::new_static(s),
                Cow::Owned(s) => SharedString::from(s.clone()),
            };
            let mut opt = div()
                .id(opt_id)
                .w_full()
                .px(px(12.0))
                .py(px(8.0))
                .text_size(px(12.8))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    on_select(this, val, cx);
                }))
                .child(label_str);

            if is_sel {
                opt = opt
                    .bg(option_selected)
                    .border_l_2()
                    .border_color(accent)
                    .text_color(accent)
                    .font_weight(FontWeight::SEMIBOLD);
            } else {
                opt = opt
                    .text_color(text_main)
                    .hover(move |s| s.bg(option_hover).text_color(accent));
            }
            menu = menu.child(opt);
        }

        container = container.child(
            div().h_0().w_full().child(
                deferred(
                    anchored()
                        .anchor(Anchor::TopLeft)
                        .offset(point(px(0.0), px(4.0)))
                        .snap_to_window_with_margin(px(8.0))
                        .child(menu),
                )
                .with_priority(10),
            ),
        );
    }

    container
}

#[allow(clippy::too_many_arguments)]
fn render_theme_card(
    id: &'static str,
    mode: ThemeMode,
    label: &'static str,
    swatch_bg: gpui::Rgba,
    swatch_border: gpui::Rgba,
    selected: bool,
    theme: &Theme,
    cx: &Context<ValsDownloaderApp>,
) -> impl IntoElement {
    let accent = theme.accent_cyan;
    let border_glass = theme.border_glass;
    let text_main = theme.text_main;
    let text_muted = theme.text_muted;
    let active_bg = theme.tab_active_gradient();
    let idle_bg = theme.bg_input;

    let mut card = div()
        .id(id)
        .flex_1()
        .py(px(18.0))
        .px(px(14.0))
        .rounded(px(10.0))
        .border_1()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(10.0))
        .cursor_pointer()
        .hover(move |s| s.border_color(accent.opacity(0.85)))
        .on_click(cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            this.update_draft_theme(mode, cx);
        }));

    if selected {
        card = card.bg(active_bg).border_color(accent);
    } else {
        card = card.bg(idle_bg).border_color(border_glass);
    }

    card.child(
        div()
            .w(px(56.0))
            .h(px(34.0))
            .rounded(px(7.0))
            .bg(swatch_bg)
            .border_1()
            .border_color(swatch_border),
    )
    .child(
        div()
            .text_size(px(12.5))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(if selected { text_main } else { text_muted })
            .truncate()
            .child(label),
    )
}

fn render_themes_tab(
    draft: &SettingsDraft,
    theme: &Theme,
    cx: &Context<ValsDownloaderApp>,
) -> impl IntoElement {
    let s = &draft.settings;
    let lang = s.language;

    div()
        .w_full()
        .max_w(px(620.0))
        .mx_auto()
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(render_field_label(tr("theme_lbl", lang), theme))
                .child(
                    div()
                        .text_size(px(12.5))
                        .text_color(theme.text_dim)
                        .child(tr("themes_desc", lang)),
                ),
        )
        .child(
            div()
                .w_full()
                .flex()
                .gap(px(12.0))
                .child(render_theme_card(
                    "theme-card-light",
                    ThemeMode::Light,
                    tr("theme_light_card", lang),
                    rgb(0xf4f6f9),
                    rgb(0xcbd5e1),
                    s.theme == ThemeMode::Light,
                    theme,
                    cx,
                ))
                .child(render_theme_card(
                    "theme-card-dark",
                    ThemeMode::Dark,
                    tr("theme_dark_card", lang),
                    rgb(0x161618),
                    rgb(0x52525b),
                    s.theme == ThemeMode::Dark,
                    theme,
                    cx,
                ))
                .child(render_theme_card(
                    "theme-card-darkblue",
                    ThemeMode::DarkBlue,
                    tr("theme_dark_blue_card", lang),
                    rgb(0x0b1120),
                    rgb(0x00f2fe),
                    s.theme == ThemeMode::DarkBlue,
                    theme,
                    cx,
                )),
        )
}

fn render_general_tab(
    draft: &SettingsDraft,
    theme: &Theme,
    cx: &Context<ValsDownloaderApp>,
) -> impl IntoElement {
    let s = &draft.settings;
    let lang = s.language;
    let open_dd = draft.open_dropdown;

    let bitrate_options: Vec<(&'static str, Cow<'static, str>)> = match s.audio_format {
        AudioFormat::Mp3 => vec![
            ("128kbps", Cow::Borrowed("128 kbps")),
            ("192kbps", Cow::Borrowed("192 kbps")),
            ("320kbps", Cow::Borrowed("320 kbps")),
        ],
        AudioFormat::Ogg => vec![
            ("128kbps", Cow::Borrowed("Normal (~128 kbps)")),
            (
                "192kbps",
                Cow::Owned(format!("{} (~192 kbps)", tr("high", lang))),
            ),
            (
                "320kbps",
                Cow::Owned(format!("{} (~320 kbps)", tr("very_high", lang))),
            ),
        ],
        AudioFormat::Mp4 => vec![
            ("720p", Cow::Borrowed("HD - 720p")),
            ("1080p", Cow::Borrowed("Full HD - 1080p")),
        ],
    };

    let selected_bitrate: &'static str = match s.bitrate.as_str() {
        "128kbps" => "128kbps",
        "192kbps" => "192kbps",
        "320kbps" => "320kbps",
        "720p" => "720p",
        "1080p" => "1080p",
        _ => s.audio_format.default_bitrate(),
    };

    let language_options: [(Language, Cow<'static, str>); 2] = [
        (Language::De, Cow::Borrowed("Deutsch (German)")),
        (Language::En, Cow::Borrowed("English")),
    ];

    let format_options: [(AudioFormat, Cow<'static, str>); 3] = [
        (AudioFormat::Mp3, Cow::Borrowed("MP3 (Audio)")),
        (AudioFormat::Ogg, Cow::Borrowed("OGG (Audio)")),
        (AudioFormat::Mp4, Cow::Borrowed("MP4 (Video)")),
    ];

    let concurrent_options: [(usize, Cow<'static, str>); 3] = [
        (1usize, Cow::Owned(format!("1 ({})", tr("safe", lang)))),
        (2usize, Cow::Owned(format!("2 ({})", tr("safe", lang)))),
        (3usize, Cow::Owned(format!("3 ({})", tr("stable", lang)))),
    ];

    let accent_cyan = theme.accent_cyan;
    let border_glass = theme.border_glass;
    let btn_secondary_bg = theme.btn_secondary_gradient();
    let btn_secondary_hover_bg = theme.btn_secondary_hover_gradient();
    let btn_secondary_border = theme.btn_secondary_border();
    let cover_text = tr("embed_cover_lbl", lang).trim_end_matches(':');

    // Centered 620px column fits identically at min (750px) and larger window widths
    let full_dd_width = px(620.0);
    let half_dd_width = px(304.0);

    div()
        .w_full()
        .max_w(px(620.0))
        .mx_auto()
        .pb(px(10.0))
        .flex()
        .flex_col()
        .gap(px(16.0))
        // 1. Sprache (ganz oben)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(render_field_label(tr("lang_lbl", lang), theme))
                .child(render_dropdown(
                    "language",
                    OpenDropdown::Language,
                    open_dd,
                    s.language,
                    &language_options,
                    full_dd_width,
                    theme,
                    cx,
                    ValsDownloaderApp::update_draft_language,
                )),
        )
        // 2. Speicherort
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(render_field_label(tr("save_lbl", lang), theme))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .px(px(12.0))
                                .py(px(8.5))
                                .rounded(px(8.0))
                                .bg(theme.bg_input)
                                .border_1()
                                .border_color(border_glass)
                                .text_size(px(13.0))
                                .text_color(theme.text_main)
                                .truncate()
                                .child(s.download_dir.clone()),
                        )
                        .child(
                            div()
                                .id("btn-browse-dir")
                                .px(px(14.0))
                                .py(px(8.5))
                                .rounded(px(8.0))
                                .bg(btn_secondary_bg)
                                .border_1()
                                .border_color(btn_secondary_border)
                                .text_size(px(12.8))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(accent_cyan)
                                .cursor_pointer()
                                .flex_shrink_0()
                                .hover(move |s| {
                                    s.bg(btn_secondary_hover_bg).border_color(accent_cyan)
                                })
                                .active(|s| s.opacity(0.85))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.pick_download_directory(cx);
                                }))
                                .child(tr("browse", lang)),
                        ),
                ),
        )
        // 3. Qualität (Format & Bitrate)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(render_field_label(tr("format_lbl", lang), theme))
                .child(
                    div()
                        .flex()
                        .gap(px(12.0))
                        .child(div().flex_1().min_w_0().child(render_dropdown(
                            "format",
                            OpenDropdown::Format,
                            open_dd,
                            s.audio_format,
                            &format_options,
                            half_dd_width,
                            theme,
                            cx,
                            ValsDownloaderApp::update_draft_format,
                        )))
                        .child(div().flex_1().min_w_0().child(render_dropdown(
                            "bitrate",
                            OpenDropdown::Bitrate,
                            open_dd,
                            selected_bitrate,
                            &bitrate_options,
                            half_dd_width,
                            theme,
                            cx,
                            ValsDownloaderApp::update_draft_bitrate,
                        ))),
                ),
        )
        // 4. Gleichzeitige Downloads
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(render_field_label(tr("concurrent_lbl", lang), theme))
                .child(render_dropdown(
                    "concurrent",
                    OpenDropdown::Concurrent,
                    open_dd,
                    s.max_concurrent_downloads,
                    &concurrent_options,
                    full_dd_width,
                    theme,
                    cx,
                    ValsDownloaderApp::update_draft_concurrent,
                )),
        )
        // 5. Cover-Art Toggle Switch (full width, never truncated)
        .child(
            div()
                .id("toggle-embed-cover")
                .pt(px(2.0))
                .flex()
                .items_center()
                .gap(px(12.0))
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.toggle_draft_embed_cover(cx);
                }))
                .child(
                    // Pill Switch Track
                    div()
                        .w(px(38.0))
                        .h(px(21.0))
                        .px(px(2.5))
                        .rounded(px(999.0))
                        .bg(if s.embed_cover {
                            accent_cyan.opacity(0.22)
                        } else {
                            theme.bg_input
                        })
                        .border_1()
                        .border_color(if s.embed_cover {
                            accent_cyan
                        } else {
                            theme.text_dim
                        })
                        .flex()
                        .items_center()
                        .when(s.embed_cover, Styled::justify_end)
                        .when(!s.embed_cover, Styled::justify_start)
                        .flex_shrink_0()
                        .child(div().size(px(14.0)).rounded_full().bg(if s.embed_cover {
                            accent_cyan
                        } else {
                            theme.text_muted
                        })),
                )
                .child(
                    div()
                        .text_size(px(13.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.text_main)
                        .child(cover_text),
                ),
        )
}

fn render_ytdlp_tab(
    lang: Language,
    ytdlp_status: &YtdlpStatus,
    theme: &Theme,
    cx: &Context<ValsDownloaderApp>,
) -> impl IntoElement {
    let ytdlp_busy = matches!(
        ytdlp_status.state,
        YtdlpUpdateState::Checking | YtdlpUpdateState::Updating
    );

    let ytdlp_msg = match ytdlp_status.state {
        YtdlpUpdateState::Idle => String::new(),
        YtdlpUpdateState::Checking => tr("update_checking", lang).to_string(),
        YtdlpUpdateState::UpToDate => tr("update_up_to_date", lang).to_string(),
        YtdlpUpdateState::UpdateAvailable => {
            format!("{} v{}", tr("update_available", lang), ytdlp_status.version)
        }
        YtdlpUpdateState::Updating => tr("update_updating", lang).to_string(),
        YtdlpUpdateState::Finished => tr_update_finished(lang, &ytdlp_status.version),
        YtdlpUpdateState::Error => tr_update_error(lang, &ytdlp_status.error),
    };

    let version_display = if ytdlp_status.version.is_empty() {
        "0.0.0"
    } else {
        &ytdlp_status.version
    };

    let accent_cyan = theme.accent_cyan;
    let status_done = theme.status_done;
    let border_glass = theme.border_glass;
    let surface_subtle = theme.surface_subtle;
    let check_hover_bg = theme.bg_card_hover;
    let text_main = theme.text_main;
    let text_muted = theme.text_muted;
    let update_bg = linear_gradient(
        135.0,
        linear_color_stop(status_done.opacity(0.26), 0.0),
        linear_color_stop(status_done.opacity(0.10), 1.0),
    );
    let update_hover_bg = linear_gradient(
        135.0,
        linear_color_stop(status_done.opacity(0.38), 0.0),
        linear_color_stop(status_done.opacity(0.17), 1.0),
    );
    let status_is_error = ytdlp_status.state == YtdlpUpdateState::Error;

    div()
        .w_full()
        .max_w(px(620.0))
        .mx_auto()
        .flex()
        .flex_col()
        .gap(px(16.0))
        .child(
            div()
                .w_full()
                .p(px(20.0))
                .rounded(px(10.0))
                .bg(theme.bg_input)
                .border_1()
                .border_color(border_glass)
                .flex()
                .flex_col()
                .gap(px(14.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(12.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(9.0))
                                .child(
                                    svg()
                                        .path("icons/wrench.svg")
                                        .size(px(16.0))
                                        .text_color(accent_cyan),
                                )
                                .child(
                                    div()
                                        .text_size(px(15.0))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(text_main)
                                        .child(tr("update_ytdlp_title", lang)),
                                ),
                        )
                        .child(
                            div()
                                .px(px(10.0))
                                .py(px(3.5))
                                .rounded(px(999.0))
                                .bg(theme.tab_active_gradient())
                                .border_1()
                                .border_color(accent_cyan.opacity(0.45))
                                .text_size(px(11.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(accent_cyan)
                                .child(format!("{} {version_display}", tr("installed_lbl", lang))),
                        ),
                )
                .child(
                    div()
                        .text_size(px(12.8))
                        .text_color(text_muted)
                        .child(tr("ytdlp_desc", lang)),
                )
                .child(div().w_full().h(px(1.0)).bg(border_glass))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            // Neutral secondary Check button
                            div()
                                .id("btn-check-ytdlp")
                                .px(px(16.0))
                                .py(px(8.0))
                                .rounded(px(7.0))
                                .bg(surface_subtle)
                                .border_1()
                                .border_color(border_glass)
                                .opacity(if ytdlp_busy { 0.5 } else { 1.0 })
                                .text_size(px(13.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(text_main)
                                .when(!ytdlp_busy, |d| {
                                    d.cursor_pointer()
                                        .hover(move |s| {
                                            s.bg(check_hover_bg).border_color(text_muted)
                                        })
                                        .active(|s| s.opacity(0.85))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.check_ytdlp_update(cx);
                                        }))
                                })
                                .child(tr("check_btn", lang)),
                        )
                        .child(
                            // Distinct emerald-green primary Update button
                            div()
                                .id("btn-run-ytdlp")
                                .px(px(20.0))
                                .py(px(8.0))
                                .rounded(px(7.0))
                                .bg(update_bg)
                                .border_1()
                                .border_color(status_done.opacity(0.70))
                                .opacity(if ytdlp_busy { 0.5 } else { 1.0 })
                                .text_size(px(13.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(status_done)
                                .when(!ytdlp_busy, |d| {
                                    d.cursor_pointer()
                                        .hover(move |s| {
                                            s.bg(update_hover_bg).border_color(status_done)
                                        })
                                        .active(|s| s.opacity(0.85))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.run_ytdlp_update(cx);
                                        }))
                                })
                                .child(tr("update_btn", lang)),
                        ),
                )
                .when(!ytdlp_msg.is_empty(), |d| {
                    d.child(
                        div()
                            .w_full()
                            .px(px(12.0))
                            .py(px(9.0))
                            .rounded(px(7.0))
                            .bg(if status_is_error {
                                theme.status_error.opacity(0.14)
                            } else {
                                accent_cyan.opacity(0.10)
                            })
                            .border_1()
                            .border_color(if status_is_error {
                                theme.status_error.opacity(0.55)
                            } else {
                                accent_cyan.opacity(0.4)
                            })
                            .text_size(px(12.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if status_is_error {
                                theme.status_error
                            } else {
                                accent_cyan
                            })
                            .child(ytdlp_msg),
                    )
                }),
        )
}

fn app_update_status_banner(
    lang: Language,
    app_update: &AppUpdateState,
    theme: &Theme,
) -> Option<(String, gpui::Hsla)> {
    if let Some(ref err) = app_update.error {
        return Some((err.clone(), theme.status_error));
    }
    if app_update.downloading {
        return Some((
            tr("app_update_downloading_long", lang).to_string(),
            theme.accent_cyan,
        ));
    }
    match &app_update.check_state {
        AppUpdateCheckState::Checking => Some((
            tr("app_update_checking", lang).to_string(),
            theme.accent_cyan,
        )),
        AppUpdateCheckState::UpToDate => Some((
            tr_app_update_up_to_date(lang, CURRENT_VERSION),
            theme.status_done,
        )),
        AppUpdateCheckState::Idle | AppUpdateCheckState::UpdateAvailable => {
            app_update.release.as_ref().map(|rel| {
                let size_lbl = format_bytes_mb(rel.installer_size);
                let msg = if size_lbl.is_empty() {
                    tr_app_update_available(lang, &rel.version)
                } else {
                    format!(
                        "{} • {size_lbl}",
                        tr_app_update_available(lang, &rel.version)
                    )
                };
                (msg, theme.accent_cyan)
            })
        }
        AppUpdateCheckState::Error(err) => Some((err.clone(), theme.status_error)),
    }
}

fn render_app_update_tab(
    lang: Language,
    app_update: &AppUpdateState,
    theme: &Theme,
    cx: &Context<ValsDownloaderApp>,
) -> impl IntoElement {
    let busy = app_update.downloading || app_update.check_state == AppUpdateCheckState::Checking;
    let accent_cyan = theme.accent_cyan;
    let status_done = theme.status_done;
    let border_glass = theme.border_glass;
    let surface_subtle = theme.surface_subtle;
    let check_hover_bg = theme.bg_card_hover;
    let text_main = theme.text_main;
    let text_muted = theme.text_muted;
    let text_dim = theme.text_dim;

    let install_bg = linear_gradient(
        135.0,
        linear_color_stop(status_done.opacity(0.26), 0.0),
        linear_color_stop(status_done.opacity(0.10), 1.0),
    );
    let install_hover_bg = linear_gradient(
        135.0,
        linear_color_stop(status_done.opacity(0.38), 0.0),
        linear_color_stop(status_done.opacity(0.17), 1.0),
    );

    let status_banner = app_update_status_banner(lang, app_update, theme);

    let current_semver = parse_semver(CURRENT_VERSION);

    div()
        .w_full()
        .max_w(px(620.0))
        .mx_auto()
        .pb(px(10.0))
        .flex()
        .flex_col()
        .gap(px(16.0))
        // Card 1: App Update Check & Install
        .child(
            div()
                .w_full()
                .p(px(18.0))
                .rounded(px(10.0))
                .bg(theme.bg_input)
                .border_1()
                .border_color(border_glass)
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(12.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(9.0))
                                .child(
                                    svg()
                                        .path("icons/sparkles.svg")
                                        .size(px(16.0))
                                        .text_color(accent_cyan),
                                )
                                .child(
                                    div()
                                        .text_size(px(15.0))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(text_main)
                                        .child(tr("app_update_tab_title", lang)),
                                ),
                        )
                        .child(
                            div()
                                .px(px(10.0))
                                .py(px(3.5))
                                .rounded(px(999.0))
                                .bg(theme.tab_active_gradient())
                                .border_1()
                                .border_color(accent_cyan.opacity(0.45))
                                .text_size(px(11.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(accent_cyan)
                                .child(format!("{} v{CURRENT_VERSION}", tr("installed_lbl", lang))),
                        ),
                )
                .child(
                    div()
                        .text_size(px(12.6))
                        .text_color(text_muted)
                        .child(tr("app_update_tab_desc", lang)),
                )
                .child(div().w_full().h(px(1.0)).bg(border_glass))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            div()
                                .id("btn-check-app-update")
                                .px(px(16.0))
                                .py(px(8.0))
                                .rounded(px(7.0))
                                .bg(surface_subtle)
                                .border_1()
                                .border_color(border_glass)
                                .opacity(if busy { 0.5 } else { 1.0 })
                                .text_size(px(13.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(text_main)
                                .when(!busy, |d| {
                                    d.cursor_pointer()
                                        .hover(move |s| {
                                            s.bg(check_hover_bg).border_color(text_muted)
                                        })
                                        .active(|s| s.opacity(0.85))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.check_app_update_manual(cx);
                                        }))
                                })
                                .child(tr("app_update_check_btn", lang)),
                        )
                        .when(app_update.release.is_some(), |row| {
                            row.child(
                                div()
                                    .id("btn-install-app-update")
                                    .px(px(18.0))
                                    .py(px(8.0))
                                    .rounded(px(7.0))
                                    .bg(install_bg)
                                    .border_1()
                                    .border_color(status_done.opacity(0.70))
                                    .opacity(if busy { 0.5 } else { 1.0 })
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .text_size(px(13.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(status_done)
                                    .when(!busy, |d| {
                                        d.cursor_pointer()
                                            .hover(move |s| {
                                                s.bg(install_hover_bg).border_color(status_done)
                                            })
                                            .active(|s| s.opacity(0.85))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.start_update_install(cx);
                                            }))
                                    })
                                    .child(
                                        svg()
                                            .path("icons/download.svg")
                                            .size(px(13.0))
                                            .text_color(status_done),
                                    )
                                    .child(if app_update.downloading {
                                        tr("app_update_installing_btn", lang)
                                    } else {
                                        tr("app_update_install_btn", lang)
                                    }),
                            )
                        }),
                )
                .when_some(status_banner, |d, (msg, tone)| {
                    d.child(
                        div()
                            .w_full()
                            .px(px(12.0))
                            .py(px(8.5))
                            .rounded(px(7.0))
                            .bg(tone.opacity(0.12))
                            .border_1()
                            .border_color(tone.opacity(0.45))
                            .text_size(px(12.4))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(tone)
                            .child(msg),
                    )
                }),
        )
        // Card 2: Saved Patchnotes History
        .child(
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(render_field_label(
                    tr("app_update_patchnotes_title", lang),
                    theme,
                ))
                .children(app_update.patchnotes.iter().map(|entry| {
                    let entry_semver = parse_semver(&entry.tag_name);
                    let is_current = current_semver.is_some() && entry_semver == current_semver;
                    let is_newer = is_newer_version(CURRENT_VERSION, &entry.tag_name);
                    let localized = localized_release_notes(&entry.body, lang);
                    let lines: Vec<String> = localized
                        .lines()
                        .map(str::trim)
                        .filter(|l| !l.is_empty())
                        .map(str::to_string)
                        .collect();

                    div()
                        .w_full()
                        .p(px(14.0))
                        .rounded(px(10.0))
                        .bg(theme.bg_input)
                        .border_1()
                        .border_color(if is_newer {
                            accent_cyan.opacity(0.45)
                        } else {
                            border_glass
                        })
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        // Release Header
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .flex()
                                        .items_center()
                                        .gap(px(8.0))
                                        .child(
                                            div()
                                                .flex_shrink_0()
                                                .px(px(8.0))
                                                .py(px(2.0))
                                                .rounded(px(999.0))
                                                .bg(theme.tab_active_gradient())
                                                .border_1()
                                                .border_color(accent_cyan.opacity(0.45))
                                                .text_size(px(11.0))
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(accent_cyan)
                                                .child(entry.tag_name.clone()),
                                        )
                                        .when(is_current, |row| {
                                            row.child(
                                                div()
                                                    .flex_shrink_0()
                                                    .px(px(7.0))
                                                    .py(px(2.0))
                                                    .rounded(px(999.0))
                                                    .bg(status_done.opacity(0.16))
                                                    .border_1()
                                                    .border_color(status_done.opacity(0.45))
                                                    .text_size(px(10.0))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(status_done)
                                                    .child(tr("app_update_badge_current", lang)),
                                            )
                                        })
                                        .when(is_newer, |row| {
                                            row.child(
                                                div()
                                                    .flex_shrink_0()
                                                    .px(px(7.0))
                                                    .py(px(2.0))
                                                    .rounded(px(999.0))
                                                    .bg(accent_cyan.opacity(0.18))
                                                    .border_1()
                                                    .border_color(accent_cyan.opacity(0.55))
                                                    .text_size(px(10.0))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(accent_cyan)
                                                    .child(tr("app_update_badge_new", lang)),
                                            )
                                        })
                                        .child(
                                            div()
                                                .text_size(px(12.5))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(text_main)
                                                .truncate()
                                                .child(entry.name.clone()),
                                        ),
                                )
                                .when(!entry.published_at.is_empty(), |row| {
                                    row.child(
                                        div()
                                            .flex_shrink_0()
                                            .text_size(px(11.0))
                                            .text_color(text_dim)
                                            .child(entry.published_at.clone()),
                                    )
                                }),
                        )
                        // Release Patchnotes Lines
                        .child(if lines.is_empty() {
                            div()
                                .text_size(px(12.0))
                                .text_color(text_muted)
                                .child(tr("app_update_no_notes", lang))
                                .into_any_element()
                        } else {
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(4.5))
                                .children(lines.iter().map(|line| {
                                    render_markdown_note_line(
                                        line,
                                        accent_cyan,
                                        text_main,
                                        text_muted,
                                    )
                                }))
                                .into_any_element()
                        })
                })),
        )
}

fn render_about_tab(lang: Language, theme: &Theme) -> impl IntoElement {
    let accent_cyan = theme.accent_cyan;
    let btn_primary_bg = theme.btn_primary_gradient();
    let btn_primary_hover_bg = theme.btn_primary_hover_gradient();
    let btn_primary_border = theme.btn_primary_border();

    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(10.0))
        .py(px(16.0))
        .child(about_icon_image().map_or_else(
            || {
                img("icon.png")
                    .size(px(84.0))
                    .object_fit(ObjectFit::Contain)
                    .into_any_element()
            },
            |icon| {
                img(icon)
                    .size(px(84.0))
                    .object_fit(ObjectFit::Contain)
                    .into_any_element()
            },
        ))
        .child(
            div()
                .text_size(px(20.0))
                .font_weight(FontWeight::BOLD)
                .text_color(theme.text_main)
                .child("Val's YouTube Downloader"),
        )
        .child(
            div()
                .text_size(px(13.0))
                .text_color(theme.text_muted)
                .child(tr("about_build_by", lang)),
        )
        .child(
            div()
                .text_size(px(12.0))
                .text_color(theme.text_dim)
                .child(format!("Version {CURRENT_VERSION}")),
        )
        .child(
            div()
                .id("btn-support-kofi")
                .mt(px(4.0))
                .px(px(16.0))
                .py(px(8.0))
                .rounded(px(7.0))
                .bg(btn_primary_bg)
                .border_1()
                .border_color(btn_primary_border)
                .text_size(px(13.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(accent_cyan)
                .cursor_pointer()
                .hover(move |s| s.bg(btn_primary_hover_bg).border_color(accent_cyan))
                .active(|s| s.opacity(0.85))
                .on_click(|_, _, _| {
                    open_url("https://ko-fi.com/valnahrok");
                })
                .child(tr("about_support_btn", lang)),
        )
}
