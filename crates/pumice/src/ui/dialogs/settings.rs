//! The settings of the app.

use gpui_kit::{
    App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _,
    Subscription, Window,
    component::{
        Disableable as _, Sizable as _, WindowExt as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        label::Label,
        setting::{self, SettingField, SettingGroup, SettingItem, SettingPage, SettingsState},
    },
    div, px,
};

use super::Confirmation;
use crate::{
    assets::IconName,
    format,
    model::Model,
    settings::{Settings, Values},
    theme::BODY,
};

const WIDTH: f32 = 800.;
/// The smallest window has space for the height. A longer page scrolls.
const HEIGHT: f32 = 400.;
const SIDEBAR_WIDTH: f32 = 200.;

struct SettingsView {
    model: Entity<Model>,
    state: Entity<SettingsState>,
    _refresh: [Subscription; 2],
}

/// Shows the settings.
pub fn open(model: &Entity<Model>, window: &mut Window, cx: &mut App) {
    let state = cx.new(|cx| SettingsState::new(window, cx));
    let view = cx.new(|cx| SettingsView {
        _refresh: [
            cx.observe(model, |_, _, cx| cx.notify()),
            cx.observe_global::<Settings>(|_, cx| cx.notify()),
        ],
        model: model.clone(),
        state,
    });
    window.open_dialog(cx, move |dialog, _, _| {
        dialog
            .title("Settings")
            .w(px(WIDTH))
            // The Return key in the search field must not hide the results.
            .on_ok(|_, _, _| false)
            .child(view.clone())
    });
}

impl Render for SettingsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().h(px(HEIGHT)).child(
            setting::Settings::new("settings")
                .state(&self.state)
                .sidebar_width(px(SIDEBAR_WIDTH))
                .page(general())
                .page(self.history(cx)),
        )
    }
}

fn general() -> SettingPage {
    let text_size = SettingItem::new(
        "Text size",
        SettingField::render(|_, _, cx| text_size_buttons(cx)),
    )
    .description("The keys are \u{2318}+, \u{2318}\u{2212}, and \u{2318}0.");
    let sound = SettingItem::new(
        "Sound after a move to the Trash",
        SettingField::switch(
            |cx| Settings::get(cx).plays_trash_sound,
            |is_on, cx| Settings::update(cx, |values| values.plays_trash_sound = is_on),
        ),
    )
    .description("Pumice plays the sound of the Finder.");
    SettingPage::new("General")
        .icon(IconName::SlidersHorizontal)
        .group(SettingGroup::new().item(text_size).item(sound))
}

fn text_size_buttons(cx: &App) -> impl IntoElement + use<> {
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
    h_flex()
        .gap_2()
        .child(step("smaller-text", "\u{2212}", "Smaller text", false))
        .child(
            Label::new(format!("{}%", values.text_percent()))
                .id("text-size")
                .w_10()
                .text_center()
                .text_size(BODY),
        )
        .child(step("larger-text", "+", "Larger text", true))
        .child(
            Button::new("reset-text")
                .ghost()
                .small()
                .label("Reset")
                .disabled(values.text_size == Values::default().text_size)
                .on_click(|_, _, cx| Settings::update(cx, Values::reset_text_size)),
        )
}

impl SettingsView {
    fn history(&self, cx: &App) -> SettingPage {
        let model = self.model.read(cx);
        let count = model
            .history()
            .value()
            .map_or(0, |history| history.entries.len());
        let is_disabled = count == 0 || model.is_busy();
        let model = self.model.clone();
        let entries = SettingItem::new(
            "Number of entries",
            SettingField::render(move |_, _, _| div().text_size(BODY).child(format::digits(count))),
        )
        .description("The history contains commands, paths, and output.");
        let clear = SettingItem::new(
            "Clear the history",
            SettingField::render(move |_, _, _| {
                let model = model.clone();
                Button::new("clear-history")
                    .outline()
                    .small()
                    .label("Clear history…")
                    .disabled(is_disabled)
                    .on_click(move |_, window, cx| confirm_clear(&model, window, cx))
            }),
        )
        .description("Pumice asks before it deletes the entries.");
        SettingPage::new("History")
            .icon(IconName::RotateCcwClock)
            .group(SettingGroup::new().item(entries).item(clear))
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
