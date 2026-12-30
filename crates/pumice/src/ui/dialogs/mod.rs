//! Dialogs that explain an operation before it changes the Mac.

pub mod about;
pub mod settings;

use std::rc::Rc;

use gpui_kit::{
    App, InteractiveElement as _, ParentElement as _, SharedString, Styled as _, Window,
    component::{
        WindowExt as _,
        button::{Button, ButtonVariants as _},
        dialog::{DialogEntrance, DialogFooter},
        v_flex,
    },
    px,
};

use super::elements::{caption, commands, facts, paragraph};

const WIDTH: f32 = 560.;

/// An operation that waits for the decision of the user.
#[derive(Clone, Debug, Default)]
pub struct Confirmation {
    title: SharedString,
    button: SharedString,
    text: SharedString,
    facts: Vec<(&'static str, SharedString)>,
    commands: Vec<String>,
    is_dangerous: bool,
}

impl Confirmation {
    /// `button` is the verb on the button that performs the operation.
    pub fn new(title: impl Into<SharedString>, button: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            button: button.into(),
            ..Self::default()
        }
    }

    pub fn text(mut self, text: impl Into<SharedString>) -> Self {
        self.text = text.into();
        self
    }

    /// Adds a consequence, such as what the user loses.
    pub fn fact(mut self, name: &'static str, text: impl Into<SharedString>) -> Self {
        self.facts.push((name, text.into()));
        self
    }

    /// Shows the commands that will run.
    pub fn commands(mut self, commands: Vec<String>) -> Self {
        self.commands = commands;
        self
    }

    /// Marks an operation that Pumice cannot undo.
    pub fn dangerous(mut self) -> Self {
        self.is_dangerous = true;
        self
    }

    /// Opens the dialog. The button and the Return key call `perform`. For a
    /// dangerous operation, the Return key cancels until the user moves the focus.
    pub fn open(self, perform: impl Fn(&mut App) + 'static, window: &mut Window, cx: &mut App) {
        let perform = Rc::new(perform);
        let (perform_focus, cancel_focus) = (cx.focus_handle(), cx.focus_handle());
        let first_focus = if self.is_dangerous {
            cancel_focus.clone()
        } else {
            perform_focus.clone()
        };
        window.open_dialog(cx, move |dialog, _, cx| {
            let button = Button::new("perform")
                .label(self.button.clone())
                .track_focus(&perform_focus)
                // The key that opened the dialog can still be down. Its release must
                // not click the button.
                .capture_key_down(|event, window, _| {
                    if event.is_held && matches!(event.keystroke.key.as_str(), "enter" | "space") {
                        window.prevent_default();
                    }
                });
            let button = if self.is_dangerous {
                button.danger()
            } else {
                button.primary()
            };
            let mut content = v_flex().gap_4();
            if !self.text.is_empty() {
                content = content.child(paragraph(self.text.clone()));
            }
            if !self.facts.is_empty() {
                content = content.child(facts(self.facts.clone(), cx));
            }
            if !self.commands.is_empty() {
                let title = match self.commands.len() {
                    1 => "Pumice runs this command",
                    _ => "Pumice runs these commands",
                };
                content =
                    content.child(v_flex().gap_1p5().child(caption(title, cx)).child(commands(
                        "copy-commands",
                        &self.commands,
                        cx,
                    )));
            }
            let is_dangerous = self.is_dangerous;
            let (on_key, on_click) = (perform.clone(), perform.clone());
            dialog
                .title(self.title.clone())
                .w(px(WIDTH))
                .entrance(DialogEntrance::FadeSlide)
                .child(content)
                // The library calls this for the Return key while no button has the
                // focus. A dangerous operation needs its button.
                .on_ok(move |_, _, cx| {
                    if !is_dangerous {
                        on_key(cx);
                    }
                    !is_dangerous
                })
                // The buttons have their own handlers. The wrappers of the library
                // ignore the keyboard, so Return on Cancel would confirm.
                .footer(
                    DialogFooter::new()
                        .child(
                            Button::new("cancel")
                                .outline()
                                .label("Cancel")
                                .track_focus(&cancel_focus)
                                .on_click(|_, window, cx| window.close_dialog(cx)),
                        )
                        .child(button.on_click(move |_, window, cx| {
                            window.close_dialog(cx);
                            on_click(cx);
                        })),
                )
        });
        // The library would focus the first button, which can be the one that copies
        // the commands.
        first_focus.focus(window, cx);
    }
}
