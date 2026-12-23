// A window app on Windows: no console opens beside it.
#![cfg_attr(windows, windows_subsystem = "windows")]
//! Hestia, the desktop client: a thin GPUI window over the controllerd API. It holds no credentials for any device and
//! does no polling of hardware itself; it shows what the daemon reports and asks the daemon to act.
//!
//! Configuration is two environment variables: `HESTIA_URL` (default `http://127.0.0.1:7420`) and
//! `HESTIA_API_TOKEN` (default: the file controllerd writes, `.hestia/api-token`).

mod actions;
mod agents;
mod alerts;
mod api;
mod art;
mod assets;
mod chrome;
mod connections;
mod copy;
mod credentials;
mod dashboards;
mod drawer;
mod fleet;
mod format;
mod gateway;
mod github;
mod guide;
mod highlight;
mod history;
mod import;
mod input;
mod jobs;
mod keys;
mod launch;
mod line;
mod links;
mod marks;
mod notifications;
mod palette;
mod remote;
mod rename;
mod reveal;
mod rollup;
mod sessions;
mod shells;
mod terminal;
mod theme;
mod updater;
mod views;
mod web;
mod workspace;

use std::process::ExitCode;

use gpui::{App, AppContext, Bounds, KeyBinding, TitlebarOptions, WindowBackgroundAppearance, WindowBounds, WindowDecorations, WindowOptions, point, px, size};

use crate::assets::Assets;
use crate::theme::Theme;
use crate::views::{Dismiss, Refresh, TogglePalette, ToggleSettings, ToggleSidebar};
use crate::workspace::Workspace;

/// The window's first size, as buun-mail's.
const WINDOW_SIZE: (f32, f32) = (1280.0, 820.0);
/// The smallest the window may be.
const WINDOW_MIN: (f32, f32) = (900.0, 560.0);
/// Collapses or opens the sidebar: Cmd+B on macOS, Ctrl+B elsewhere.
pub(crate) const TOGGLE_SIDEBAR_KEY: &str = if cfg!(target_os = "macos") { "cmd-b" } else { "ctrl-b" };
/// Opens settings, as in most desktop apps: Cmd+, on macOS, Ctrl+, elsewhere.
pub(crate) const SETTINGS_KEY: &str = if cfg!(target_os = "macos") { "cmd-," } else { "ctrl-," };
/// Refreshes now, as in a browser: Cmd+R on macOS, Ctrl+R elsewhere.
pub(crate) const REFRESH_KEY: &str = if cfg!(target_os = "macos") { "cmd-r" } else { "ctrl-r" };
/// Opens the command palette, as in most tools: Cmd+K on macOS, Ctrl+K elsewhere.
pub(crate) const PALETTE_KEY: &str = if cfg!(target_os = "macos") { "cmd-k" } else { "ctrl-k" };
/// The app id window managers group by.
const APP_ID: &str = "com.buungroup.hestia";
/// Where the window's own shortcuts work: everywhere but a terminal, whose keys all go to its shell.
const OUTSIDE_TERMINAL: &str = "!Terminal";

fn main() -> ExitCode {
    // `hestia --start-daemon`, from the Windows Run key: start controllerd with no console, then exit.
    if std::env::args().any(|arg| arg == launch::START_FLAG) {
        return if launch::start_detached() { ExitCode::SUCCESS } else { ExitCode::FAILURE };
    }
    gpui_platform::application().with_assets(Assets).run(|cx: &mut App| {
        if let Err(error) = assets::load_fonts(cx) {
            eprintln!("hestia: cannot load the bundled fonts: {error}");
        }
        cx.set_global(Theme::light());
        cx.bind_keys([
            KeyBinding::new(TOGGLE_SIDEBAR_KEY, ToggleSidebar, Some(OUTSIDE_TERMINAL)),
            KeyBinding::new(SETTINGS_KEY, ToggleSettings, Some(OUTSIDE_TERMINAL)),
            KeyBinding::new(REFRESH_KEY, Refresh, Some(OUTSIDE_TERMINAL)),
            KeyBinding::new(PALETTE_KEY, TogglePalette, Some(OUTSIDE_TERMINAL)),
            KeyBinding::new("escape", Dismiss, Some(OUTSIDE_TERMINAL)),
        ]);
        input::bind_keys(cx);
        views::palette::bind_keys(cx);
        let bounds = Bounds::centered(None, size(px(WINDOW_SIZE.0), px(WINDOW_SIZE.1)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(WINDOW_MIN.0), px(WINDOW_MIN.1))),
            titlebar: Some(TitlebarOptions {
                title: Some(copy::APP_NAME.into()),
                appears_transparent: true,
                traffic_light_position: Some(point(px(16.0), px(15.0))),
            }),
            window_decorations: Some(WindowDecorations::Client),
            // Transparent, so the rounded corners show the desktop behind them.
            window_background: WindowBackgroundAppearance::Transparent,
            app_id: Some(APP_ID.to_owned()),
            ..Default::default()
        };
        let opened = cx.open_window(options, |window, cx| cx.new(|cx| Workspace::new(window, cx)));
        match opened {
            Ok(_) => cx.activate(true),
            Err(error) => {
                eprintln!("hestia: cannot open a window: {error}. On Linux, check a Wayland or X11 session and Vulkan drivers (docs/troubleshooting.md).");
                cx.quit();
            }
        }
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
    });
    ExitCode::SUCCESS
}
