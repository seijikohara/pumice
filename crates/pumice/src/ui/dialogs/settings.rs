//! The settings of the app.

use gpui_kit::{
    App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, SharedString,
    Styled as _, Subscription, Window,
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _, StyledExt as _, WindowExt as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        switch::Switch,
        v_flex,
    },
    div, px,
};

use super::Confirmation;
use crate::{
    format,
    model::Model,
    settings::{Settings, Values},
    theme::{BODY, CAPTION},
    ui::elements::caption,
};

const WIDTH: f32 = 520.;

struct SettingsView {
    model: Entity<Model>,
    _refresh: [Subscription; 2],
}

/// Shows the settings.
pub fn open(model: &Entity<Model>, window: &mut Window, cx: &mut App) {
    let view = cx.new(|cx| SettingsView {
        _refresh: [
            cx.observe(model, |_, _, cx| cx.notify()),
            cx.observe_global::<Settings>(|_, cx| cx.notify()),
        ],
        model: model.clone(),
    });
    window.open_dialog(cx, move |dialog, _, _| {
        dialog.title("Settings").w(px(WIDTH)).child(view.clone())
    });
}

/// Shows a setting with its explanation at the left and its control at the right.
fn row(
    title: &'static str,
    explanation: impl Into<SharedString>,
    control: impl IntoElement,
    cx: &App,
) -> impl IntoElement {
    h_flex()
        .gap_6()
        .py_3()
        .border_t_1()
        .border_color(cx.theme().border)
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap_0p5()
                .child(div().text_size(BODY).font_medium().child(title))
                .child(caption(explanation, cx)),
        )
        .child(div().flex_none().child(control))
}

impl Render for SettingsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let values = Settings::get(cx).clone();
        let step = |id: &'static str, sign: &'static str, name: &'static str, is_larger: bool| {
            let mut next = values.clone();
            next.change_text_size(is_larger);
            Button::new(id)
                .outline()
                .small()
                .label(sign)
                .accessibility_label(name)
                .disabled(next == values)
                .on_click(move |_, _, cx: &mut App| {
                    Settings::update(cx, |values| values.change_text_size(is_larger));
                })
        };
        let text_size = h_flex()
            .gap_2()
            .child(step("smaller-text", "\u{2212}", "Smaller text", false))
            .child(
                div()
                    .w_10()
                    .text_center()
                    .text_size(BODY)
                    .child(format!("{}%", values.text_percent())),
            )
            .child(step("larger-text", "+", "Larger text", true))
            .child(
                Button::new("reset-text")
                    .ghost()
                    .small()
                    .label("Reset")
                    .disabled(values.text_size == Values::default().text_size)
                    .on_click(|_, _, cx| Settings::update(cx, Values::reset_text_size)),
            );
        let sound = Switch::new("trash-sound")
            .checked(values.plays_trash_sound)
            .accessibility_label("Sound after a move to the Trash")
            .on_change(|is_on, _, cx| {
                Settings::update(cx, |values| values.plays_trash_sound = *is_on);
            });
        let model = self.model.read(cx);
        let count = model
            .history()
            .value()
            .map_or(0, |history| history.entries.len());
        let clear = Button::new("clear-history")
            .outline()
            .small()
            .label("Clear history…")
            .disabled(count == 0 || model.is_busy())
            .on_click(cx.listener(|this, _, window, cx| {
                confirm_clear(&this.model, window, cx);
            }));
        v_flex()
            .child(row(
                "Text size",
                "The keys are \u{2318}+, \u{2318}\u{2212}, and \u{2318}0.",
                text_size,
                cx,
            ))
            .child(row(
                "Sound after a move to the Trash",
                "Pumice plays the sound of the Finder.",
                sound,
                cx,
            ))
            .child(row(
                "History",
                format!(
                    "{} on this Mac. The history contains commands, paths, and output.",
                    format::count(count, "entry")
                ),
                clear,
                cx,
            ))
            .text_size(CAPTION)
    }
}

/// Asks before Pumice forgets everything that it did.
fn confirm_clear(model: &Entity<Model>, window: &mut Window, cx: &mut App) {
    let model = model.clone();
    Confirmation::new("Clear the history?", "Clear history")
        .text("Pumice deletes the list of everything that it did.")
        .fact(
            "You lose",
            "The button Undo for all earlier operations. The list never returns.",
        )
        .fact(
            "What stays",
            "The changes on your Mac, the files in the Trash, and the earlier values of the hidden settings. The button Reset still works.",
        )
        .dangerous()
        .open(
            move |cx| model.update(cx, |model, cx| model.clear_history(cx)),
            window,
            cx,
        );
}
