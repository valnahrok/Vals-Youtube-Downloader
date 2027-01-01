use std::f32::consts::TAU;
use std::time::Duration;

use gpui::{
    Animation, AnimationExt, FontWeight, Hsla, LineCap, PathBuilder, PathStyle, SharedString,
    StrokeOptions, canvas, div, point, prelude::*, px,
};

use crate::downloader::DownloadState;
use crate::theme::Theme;

/// GPU-accelerated 36x36 circular progress ring and indeterminate spinner drawn via GPUI canvas.
pub fn render_circular_progress(
    id: &str,
    percent: f32,
    state: DownloadState,
    is_starting: bool,
    theme: &Theme,
) -> impl IntoElement {
    let indeterminate =
        is_starting || matches!(state, DownloadState::Fetching | DownloadState::Converting);
    let clamped_pct = percent.clamp(0.0, 100.0);
    let display_pct = clamped_pct.floor() as u32;
    let track_color = theme.track_bg;
    let accent_color = theme.accent_cyan;
    let text_color = theme.text_main;

    if indeterminate {
        let anim_id = SharedString::from(format!("spin-{id}"));
        div()
            .relative()
            .size(px(36.0))
            .flex_shrink_0()
            .child(div().size_full().with_animation(
                anim_id,
                Animation::new(Duration::from_millis(1400)).repeat(),
                move |this, delta| {
                    // Rotate a fixed 122° arc starting at 12 o'clock (-π/2)
                    let start_angle = delta.mul_add(TAU, -std::f32::consts::FRAC_PI_2);
                    let sweep_angle = TAU * 0.34;
                    this.child(paint_ring_canvas(
                        track_color,
                        accent_color,
                        start_angle,
                        sweep_angle,
                    ))
                },
            ))
            .into_any_element()
    } else {
        let start_angle = -std::f32::consts::FRAC_PI_2;
        let sweep_angle = (clamped_pct / 100.0) * TAU;
        div()
            .relative()
            .size(px(36.0))
            .flex_shrink_0()
            .child(paint_ring_canvas(
                track_color,
                accent_color,
                start_angle,
                sweep_angle,
            ))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(10.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(text_color)
                    .child(format!("{display_pct}%")),
            )
            .into_any_element()
    }
}

/// Paints the background track ring and foreground arc in a single GPUI canvas pass.
fn paint_ring_canvas(
    track_color: Hsla,
    accent_color: Hsla,
    start_angle: f32,
    sweep_angle: f32,
) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _cx| {
            let center_x = f32::from(bounds.size.width).mul_add(0.5, f32::from(bounds.origin.x));
            let center_y = f32::from(bounds.size.height).mul_add(0.5, f32::from(bounds.origin.y));
            let radius = 14.5_f32;

            // Background full track ring
            if let Some(bg_path) = build_arc_path(center_x, center_y, radius, 0.0, TAU, 40) {
                window.paint_path(bg_path, track_color);
            }

            // Foreground progress / spinner arc (segment count scales smoothly with arc length)
            if sweep_angle > 0.01 {
                let segments = ((sweep_angle / TAU) * 48.0).ceil().clamp(6.0, 48.0) as usize;
                if let Some(fg_path) = build_arc_path(
                    center_x,
                    center_y,
                    radius,
                    start_angle,
                    sweep_angle,
                    segments,
                ) {
                    window.paint_path(fg_path, accent_color);
                }
            }
        },
    )
    .size_full()
}

fn build_arc_path(
    cx: f32,
    cy: f32,
    radius: f32,
    start_angle: f32,
    sweep_angle: f32,
    segments: usize,
) -> Option<gpui::Path> {
    let mut builder = PathBuilder::stroke(px(3.2)).with_style(PathStyle::Stroke(StrokeOptions {
        line_width: 3.2,
        line_cap: LineCap::Round,
        ..Default::default()
    }));

    let steps = segments.max(4);
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let angle = t.mul_add(sweep_angle, start_angle);
        let pt = point(
            px(radius.mul_add(angle.cos(), cx)),
            px(radius.mul_add(angle.sin(), cy)),
        );
        if i == 0 {
            builder.move_to(pt);
        } else {
            builder.line_to(pt);
        }
    }
    builder.build().ok()
}
