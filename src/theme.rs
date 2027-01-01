use gpui::{Background, Hsla, linear_color_stop, linear_gradient, rgb, rgba};

use crate::settings::ThemeMode;

#[derive(Debug, Clone, Copy)]
pub struct Theme {
    pub bg_dark: Hsla,
    pub bg_card: Hsla,
    pub bg_card_solid: Hsla,
    pub bg_card_hover: Hsla,
    pub bg_input: Hsla,
    pub bg_input_focus: Hsla,
    pub border_glass: Hsla,

    pub primary_purple: Hsla,
    pub accent_cyan: Hsla,
    pub accent_cyan_glow: Hsla,
    pub accent_cyan_subtle: Hsla,

    pub text_main: Hsla,
    pub text_muted: Hsla,
    pub text_dim: Hsla,

    pub status_done: Hsla,
    pub status_error: Hsla,
    pub status_error_subtle: Hsla,

    pub surface_subtle: Hsla,
    pub sidebar_bg: Hsla,
    pub thumb_placeholder: Hsla,
    pub track_bg: Hsla,
    pub dropdown_option_hover: Hsla,
}

impl Theme {
    /// Subtle horizontal accent gradient matching the active "Allgemein" options tab.
    pub fn tab_active_gradient(&self) -> Background {
        linear_gradient(
            90.0,
            linear_color_stop(self.accent_cyan.opacity(0.20), 0.0),
            linear_color_stop(self.accent_cyan.opacity(0.05), 1.0),
        )
    }

    /// Primary button gradient in the same translucent accent style as the active options tab.
    pub fn btn_primary_gradient(&self) -> Background {
        linear_gradient(
            135.0,
            linear_color_stop(self.accent_cyan.opacity(0.24), 0.0),
            linear_color_stop(self.accent_cyan.opacity(0.09), 1.0),
        )
    }

    pub fn btn_primary_hover_gradient(&self) -> Background {
        linear_gradient(
            135.0,
            linear_color_stop(self.accent_cyan.opacity(0.34), 0.0),
            linear_color_stop(self.accent_cyan.opacity(0.15), 1.0),
        )
    }

    pub fn btn_primary_border(&self) -> Hsla {
        self.accent_cyan.opacity(0.65)
    }

    /// Secondary button gradient in the same accent family, slightly softer than primary.
    pub fn btn_secondary_gradient(&self) -> Background {
        linear_gradient(
            135.0,
            linear_color_stop(self.accent_cyan.opacity(0.13), 0.0),
            linear_color_stop(self.accent_cyan.opacity(0.04), 1.0),
        )
    }

    pub fn btn_secondary_hover_gradient(&self) -> Background {
        linear_gradient(
            135.0,
            linear_color_stop(self.accent_cyan.opacity(0.24), 0.0),
            linear_color_stop(self.accent_cyan.opacity(0.09), 1.0),
        )
    }

    pub fn btn_secondary_border(&self) -> Hsla {
        self.accent_cyan.opacity(0.35)
    }

    /// Distinct emerald-green gradient for primary update/install action buttons.
    pub fn btn_success_gradient(&self) -> Background {
        linear_gradient(
            135.0,
            linear_color_stop(self.status_done.opacity(0.26), 0.0),
            linear_color_stop(self.status_done.opacity(0.10), 1.0),
        )
    }

    pub fn btn_success_hover_gradient(&self) -> Background {
        linear_gradient(
            135.0,
            linear_color_stop(self.status_done.opacity(0.38), 0.0),
            linear_color_stop(self.status_done.opacity(0.17), 1.0),
        )
    }

    pub fn from_mode(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::DarkBlue => Self {
                bg_dark: rgb(0x080a0f).into(),
                bg_card: rgba(0x161b28b3).into(),
                bg_card_solid: rgba(0x161b28f2).into(),
                bg_card_hover: rgba(0x21283acc).into(),
                bg_input: rgba(0x10141f99).into(),
                bg_input_focus: rgba(0x161b28d9).into(),
                border_glass: rgba(0xffffff14).into(),

                primary_purple: rgb(0x9146ff).into(),
                accent_cyan: rgb(0x00f2fe).into(),
                accent_cyan_glow: rgba(0x00f2fe59).into(),
                accent_cyan_subtle: rgba(0x00f2fe14).into(),

                text_main: rgb(0xf3f4f6).into(),
                text_muted: rgb(0x9ca3af).into(),
                text_dim: rgb(0x6b7280).into(),

                status_done: rgb(0x10b981).into(),
                status_error: rgb(0xef4444).into(),
                status_error_subtle: rgba(0xef44441a).into(),

                surface_subtle: rgba(0xffffff0d).into(),
                sidebar_bg: rgba(0x00000026).into(),
                thumb_placeholder: rgb(0x1c2030).into(),
                track_bg: rgba(0xffffff10).into(),
                dropdown_option_hover: rgba(0x00f2fe14).into(),
            },
            ThemeMode::Dark => Self {
                bg_dark: rgb(0x121212).into(),
                bg_card: rgba(0x222222e6).into(),
                bg_card_solid: rgba(0x202020fa).into(),
                bg_card_hover: rgba(0x2f2f2fe6).into(),
                bg_input: rgba(0x181818e0).into(),
                bg_input_focus: rgba(0x222222f2).into(),
                border_glass: rgba(0xffffff12).into(),

                primary_purple: rgb(0x3b82f6).into(),
                accent_cyan: rgb(0x60a5fa).into(),
                accent_cyan_glow: rgba(0x60a5fa40).into(),
                accent_cyan_subtle: rgba(0x60a5fa18).into(),

                text_main: rgb(0xffffff).into(),
                text_muted: rgb(0xa0a0a5).into(),
                text_dim: rgb(0x71717a).into(),

                status_done: rgb(0x10b981).into(),
                status_error: rgb(0xef4444).into(),
                status_error_subtle: rgba(0xef44441a).into(),

                surface_subtle: rgba(0xffffff0d).into(),
                sidebar_bg: rgba(0x00000030).into(),
                thumb_placeholder: rgb(0x1e1e1e).into(),
                track_bg: rgba(0xffffff12).into(),
                dropdown_option_hover: rgba(0x60a5fa18).into(),
            },
            ThemeMode::Light => Self {
                bg_dark: rgb(0xf1f5f9).into(),
                bg_card: rgba(0xffffffcc).into(),
                bg_card_solid: rgba(0xfffffff7).into(),
                bg_card_hover: rgba(0xf8fafcf2).into(),
                bg_input: rgba(0xf1f5f9e6).into(),
                bg_input_focus: rgb(0xffffff).into(),
                border_glass: rgba(0x0f172a14).into(),

                primary_purple: rgb(0x7c3aed).into(),
                accent_cyan: rgb(0x0284c7).into(),
                accent_cyan_glow: rgba(0x0284c740).into(),
                accent_cyan_subtle: rgba(0x0284c714).into(),

                text_main: rgb(0x0f172a).into(),
                text_muted: rgb(0x475569).into(),
                text_dim: rgb(0x64748b).into(),

                status_done: rgb(0x059669).into(),
                status_error: rgb(0xdc2626).into(),
                status_error_subtle: rgba(0xdc262614).into(),

                surface_subtle: rgba(0x0f172a0a).into(),
                sidebar_bg: rgba(0x0f172a08).into(),
                thumb_placeholder: rgb(0xe2e8f0).into(),
                track_bg: rgba(0x0f172a14).into(),
                dropdown_option_hover: rgba(0x0284c714).into(),
            },
        }
    }
}
