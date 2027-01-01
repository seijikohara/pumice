//! Messages about finished operations.

use gpui_kit::{
    App, IntoElement as _, ParentElement as _, SharedString, Styled as _, Window,
    component::{
        Sizable as _, StyledExt as _, WindowExt as _,
        button::Button,
        notification::{Notification, NotificationType},
    },
    div, rems, text,
};

use super::system::System;

/// The identity of the messages. A new message replaces the previous one.
struct OperationNotice;

/// Returns a message whose texts VoiceOver reads.
///
/// The library draws the title and the message of a `Notification` without nodes for
/// VoiceOver. The content has the same appearance.
pub fn notice(title: Option<SharedString>, message: impl Into<SharedString>) -> Notification {
    let message = message.into();
    Notification::new().content(move |_, _, _| {
        let line = || div().text_sm().line_height(rems(1.25));
        let title = title.clone();
        div()
            .children(title.map(|title| line().font_semibold().child(text!(title))))
            .child(line().child(text!(message.clone())))
            .into_any_element()
    })
}

/// Informs the user about a finished operation.
pub fn inform(title: impl Into<SharedString>, window: &mut Window, cx: &mut App) {
    let notice = notice(None, title)
        .id::<OperationNotice>()
        .with_type(NotificationType::Success);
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
    let notice = notice(Some(title.into()), reason)
        .id::<OperationNotice>()
        .with_type(NotificationType::Error)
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
