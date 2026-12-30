//! Messages about finished operations.

use gpui_kit::{
    App, SharedString, Window,
    component::{
        Sizable as _, WindowExt as _,
        button::Button,
        notification::{Notification, NotificationType},
    },
};

use super::system::System;

/// The identity of the messages. A new message replaces the previous one.
struct OperationNotice;

/// Informs the user about a finished operation.
pub fn inform(title: impl Into<SharedString>, window: &mut Window, cx: &mut App) {
    let notice = Notification::new()
        .id::<OperationNotice>()
        .with_type(NotificationType::Success)
        .message(title);
    window.push_notification(notice, cx);
}

/// Informs the user about a failure. The message stays until the user closes it.
/// `step` is the part of macOS that solves the problem.
pub fn warn(
    title: impl Into<SharedString>,
    reason: impl Into<SharedString>,
    step: Option<System>,
    window: &mut Window,
    cx: &mut App,
) {
    let notice = Notification::new()
        .id::<OperationNotice>()
        .with_type(NotificationType::Error)
        .title(title)
        .message(reason)
        .autohide(false);
    let notice = match step {
        Some(step) => notice.action(move |_, _, _| {
            Button::new("solve")
                .outline()
                .small()
                .label(step.label())
                .on_click(move |_, _, cx| step.open(cx))
        }),
        None => notice,
    };
    window.push_notification(notice, cx);
}
