//! The Pumice user interface.
#![allow(
    missing_docs,
    missing_debug_implementations,
    reason = "the library exists only for the app and its tests"
)]

pub mod actions;
pub mod assets;
pub mod format;
pub mod mac;
pub mod model;
pub mod settings;
#[cfg(any(test, feature = "testing"))]
pub mod testing;
pub mod theme;
pub mod ui;

use std::sync::Arc;

use futures_channel::mpsc::{self, UnboundedReceiver};
use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, AsyncApp, Entity, Pixels, QuitMode, Result, Size,
    TaskExt as _, TitlebarOptions, Window, WindowBounds, WindowOptions, component::TitleBar, point,
    px, size,
};
use pumice_macos::{Engine, WindowFrame};

use crate::{assets::Assets, settings::Settings, ui::Shell};

/// The folder for the history, below the folder for the data of all apps.
const DATA_FOLDER: &str = "Library/Application Support/Pumice";
const WINDOW_SIZE: Size<Pixels> = size(px(1_280.), px(800.));
const MIN_WINDOW_SIZE: Size<Pixels> = size(px(960.), px(600.));
/// The distance of the window buttons from the corner. The buttons are in the
/// middle of the title bar.
const WINDOW_BUTTONS: (f32, f32) = (16., 17.);

/// Runs the app until the user closes its window.
///
/// A second start shows the window of the first one.
pub fn run() {
    if pumice_macos::show_earlier_instance() {
        return;
    }
    let home = std::env::home_dir().unwrap_or_default();
    let engine = match Engine::new(home.join(DATA_FOLDER)) {
        Ok(engine) => Arc::new(engine),
        Err(error) => {
            log::error!("Pumice cannot start: {error}");
            return;
        }
    };
    let requests = quit_requests(&engine);
    let app = gpui_kit::application()
        .with_assets(Assets)
        .with_quit_mode(QuitMode::Explicit);
    app.run(move |cx| {
        gpui_kit::init(cx);
        theme::init(cx);
        Settings::load(cx);
        actions::init(cx);
        // No command opens the window again.
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        let window = gpui_kit::open_window(window_options(cx), cx, |window, cx| {
            cx.new(|cx| Shell::new(engine, window, cx))
        });
        cx.spawn(async move |cx| -> Result<()> {
            let (window, shell) = window.await?;
            show(window, &shell, cx)?;
            close_on_request(requests, window, &shell, cx).await;
            Ok(())
        })
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}

/// Receives a message each time that macOS wants to quit the app during an operation.
///
/// All ways to quit lead to this question: the Dock, a logout, and also the Quit
/// command while a dialog is open.
fn quit_requests(engine: &Arc<Engine>) -> UnboundedReceiver<()> {
    let (sender, requests) = mpsc::unbounded();
    let engine = Arc::clone(engine);
    let will_ask = pumice_macos::wait_before_quit(
        move || engine.is_busy(),
        // The receiver is gone only after the end of the app.
        move || drop(sender.unbounded_send(())),
    );
    if !will_ask {
        log::error!("The Quit command of the Dock does not wait for a running operation");
    }
    requests
}

/// Closes the window after the running operation. The end of the window quits the
/// app.
async fn close_on_request(
    mut requests: UnboundedReceiver<()>,
    window: AnyWindowHandle,
    shell: &Entity<Shell>,
    cx: &mut AsyncApp,
) {
    while requests.recv().await.is_ok() {
        let result = window.update(cx, |_, window, cx| {
            shell.update(cx, |shell, cx| shell.close(window, cx));
        });
        if result.is_err() {
            // The user closed the window during the operation and did not wait.
            cx.update(|cx| cx.quit());
        }
    }
}

/// Shows the window at its previous position, and saves all later positions.
fn show(window: AnyWindowHandle, shell: &Entity<Shell>, cx: &mut AsyncApp) -> Result<()> {
    let frame = window.update(cx, |_, window, _| WindowFrame::new(window))?;
    if let Some(frame) = frame {
        let minimum = (
            f64::from(MIN_WINDOW_SIZE.width),
            f64::from(MIN_WINDOW_SIZE.height),
        );
        frame.restore(minimum);
        frame.show();
    }
    window.update(cx, |_, window, cx| {
        shell.update(cx, |_, cx| {
            cx.observe_window_bounds(window, |_, window, _| save_frame(window))
                .detach();
        });
    })
}

/// A window in full-screen mode has no position, so the last frame stays saved.
fn save_frame(window: &Window) {
    if !window.is_fullscreen()
        && let Some(frame) = WindowFrame::new(window)
    {
        frame.save();
    }
}

fn window_options(cx: &App) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::centered(None, WINDOW_SIZE, cx)),
        // The window appears after it has the position of the previous start.
        show: false,
        window_min_size: Some(MIN_WINDOW_SIZE),
        titlebar: Some(TitlebarOptions {
            title: Some("Pumice".into()),
            traffic_light_position: Some(point(px(WINDOW_BUTTONS.0), px(WINDOW_BUTTONS.1))),
            ..TitleBar::title_bar_options()
        }),
        ..TitleBar::window_options()
    }
}
