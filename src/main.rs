#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app_updater;
mod assets;
mod downloader;
mod i18n;
mod metadata;
mod platform;
mod settings;
mod theme;
mod ui;
mod updater;

use gpui::{
    App, Bounds, QuitMode, TitlebarOptions, WindowBounds, WindowOptions, point, prelude::*, px,
    size,
};

use crate::assets::AppAssets;
use crate::platform::init_platform;
use crate::settings::{
    DEFAULT_WINDOW_HEIGHT, DEFAULT_WINDOW_WIDTH, MIN_WINDOW_HEIGHT, MIN_WINDOW_WIDTH, load_settings,
};
use crate::ui::app_view::ValsDownloaderApp;
use crate::ui::text_input::bind_text_input_keys;

fn main() {
    init_platform();
    let initial_settings = load_settings();

    gpui_platform::application()
        .with_assets(AppAssets)
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx: &mut App| {
            bind_text_input_keys(cx);

            let width = initial_settings
                .window_width
                .unwrap_or(DEFAULT_WINDOW_WIDTH)
                .max(MIN_WINDOW_WIDTH);
            let height = initial_settings
                .window_height
                .unwrap_or(DEFAULT_WINDOW_HEIGHT)
                .max(MIN_WINDOW_HEIGHT);
            let win_size = size(px(width), px(height));

            let bounds = match (initial_settings.window_x, initial_settings.window_y) {
                (Some(x), Some(y)) => Bounds::new(point(px(x), px(y)), win_size),
                _ => Bounds::centered(None, win_size, cx),
            };

            let opening = cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    window_min_size: Some(size(px(MIN_WINDOW_WIDTH), px(MIN_WINDOW_HEIGHT))),
                    titlebar: Some(TitlebarOptions {
                        title: Some("Val's YouTube Downloader".into()),
                        appears_transparent: true,
                        traffic_light_position: None,
                    }),
                    app_id: Some("valnahrok.vals.youtube.downloader.1.0".to_string()),
                    ..Default::default()
                },
                move |window, cx| {
                    let view = cx.new(|cx| ValsDownloaderApp::new(initial_settings, window, cx));

                    // Save window geometry, release GPU textures & cleanly stop child processes on close
                    let view_for_close = view.clone();
                    window.on_window_should_close(cx, move |_window, cx| {
                        view_for_close.update(cx, |app, cx| {
                            app.shutdown_and_save(cx);
                        });
                        true
                    });

                    view
                },
            );

            cx.spawn(async move |cx| {
                if let Ok(window) = opening.await {
                    cx.update(|cx| {
                        let _ = window.update(cx, |_view, _window, cx| {
                            cx.activate(true);
                        });
                    });
                }
            })
            .detach();
        });
}
