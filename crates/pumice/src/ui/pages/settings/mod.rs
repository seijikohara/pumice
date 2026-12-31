//! The hidden settings with their values, in the order of the parts of macOS.

mod row;
pub(super) mod values;

use std::collections::HashSet;

use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, ScrollHandle, Styled as _,
    Subscription, Window,
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _,
        button::Button,
        h_flex,
        input::{Input, InputEvent, InputState},
        v_flex,
    },
    div, px,
};
use pumice_core::{Area, Setting, SettingId, Value};
use pumice_macos::SettingState;

use crate::{
    actions::{ResetHiddenSettings, WINDOW_CONTEXT, dispatch},
    assets::IconName,
    format,
    model::Model,
    ui::{
        commands::area_label,
        dialogs::Confirmation,
        elements::{caption, empty, heading, quiet_icon, reading, scroll_area},
        notices,
    },
};

const LIST_WIDTH: f32 = 920.;
const SEARCH_WIDTH: f32 = 320.;

pub struct SettingsPage {
    model: Entity<Model>,
    query: Entity<InputState>,
    /// The settings with visible details.
    open: HashSet<SettingId>,
    scroll: ScrollHandle,
    focus: FocusHandle,
    _subscriptions: [Subscription; 2],
}

/// A row of the list.
enum Row<'a> {
    Heading(Area),
    Setting(&'a SettingState),
}

impl Focusable for SettingsPage {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// Returns whether a setting contains every word of the search.
fn matches(setting: &Setting, query: &str) -> bool {
    let text = [
        setting.title,
        setting.description,
        setting.key,
        setting.domain,
        area_label(setting.area),
    ]
    .join("\n")
    .to_lowercase();
    query
        .to_lowercase()
        .split_whitespace()
        .all(|word| text.contains(word))
}

/// Returns the settings that match, below the names of their areas.
fn rows<'a>(settings: &'a [SettingState], query: &str) -> Vec<Row<'a>> {
    let mut rows = Vec::new();
    let mut area = None;
    // The catalog keeps the settings of an area together.
    for state in settings {
        if !matches(state.setting, query) {
            continue;
        }
        if area != Some(state.setting.area) {
            area = Some(state.setting.area);
            rows.push(Row::Heading(state.setting.area));
        }
        rows.push(Row::Setting(state));
    }
    rows
}

impl SettingsPage {
    pub fn new(model: Entity<Model>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let query = cx.new(|cx| InputState::new(window, cx).placeholder("Search the settings"));
        let subscriptions = [
            cx.observe(&model, |_, _, cx| cx.notify()),
            cx.subscribe(&query, |this, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    this.scroll = ScrollHandle::new();
                    cx.notify();
                }
            }),
        ];
        Self {
            model,
            query,
            open: HashSet::new(),
            scroll: ScrollHandle::new(),
            focus: cx.focus_handle(),
            _subscriptions: subscriptions,
        }
    }

    /// Shows a setting with its details. A search could hide it.
    pub fn show_setting(&mut self, id: SettingId, window: &mut Window, cx: &mut Context<Self>) {
        self.query
            .update(cx, |query, cx| query.set_value("", window, cx));
        self.open.insert(id);
        if let Some(settings) = self.model.read(cx).settings().value() {
            let position = rows(settings, "")
                .iter()
                .position(|row| matches!(row, Row::Setting(state) if state.setting.id == id));
            if let Some(position) = position {
                self.scroll.scroll_to_top_of_item(position);
            }
        }
        cx.notify();
    }

    /// Moves the focus to the search field.
    pub fn find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.query.update(cx, |query, cx| query.focus(window, cx));
    }

    /// Asks before all settings return to their earlier values.
    pub fn confirm_reset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let settings = self.model.read(cx).settings().value().cloned();
        let changed: Vec<&SettingState> = settings
            .iter()
            .flat_map(|settings| settings.iter())
            .filter(|state| state.is_changed)
            .collect();
        if changed.is_empty() {
            notices::inform("Pumice changed no setting", window, cx);
            return;
        }
        let names: Vec<String> = changed
            .iter()
            .map(|state| {
                let label = |value| values::label(state.setting, value);
                format!(
                    "{}: from {} to {}",
                    state.setting.title,
                    label(state.value.as_ref()),
                    label(state.original.as_ref()),
                )
            })
            .collect();
        let commands = changed
            .iter()
            .map(|state| values::command(state.setting, state.original.as_ref()))
            .collect();
        let model = self.model.clone();
        Confirmation::new(
            format!(
                "Reset {} to the earlier values?",
                format::count(changed.len(), "setting")
            ),
            "Reset all",
        )
        .text(names.join("\n"))
        .fact(
            "Changes",
            "Each setting gets the value that Pumice found before its first change.",
        )
        .fact("To return", "Select Undo in the history.")
        .commands(commands)
        .open(
            move |cx| model.update(cx, |model, cx| model.restore_all_settings(cx)),
            window,
            cx,
        );
    }

    fn change(&mut self, id: SettingId, value: Option<Value>, cx: &mut Context<Self>) {
        self.model
            .update(cx, |model, cx| model.change_setting(id, value, cx));
    }

    fn toggle_details(&mut self, id: SettingId, cx: &mut Context<Self>) {
        if !self.open.remove(&id) {
            self.open.insert(id);
        }
        cx.notify();
    }

    fn render_header(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let count = self.model.read(cx).changed_settings();
        let state = match count {
            0 => "Pumice changed no setting".to_owned(),
            count => format!("{} changed with Pumice", format::count(count, "setting")),
        };
        h_flex()
            .flex_none()
            .w_full()
            .gap_4()
            .px_6()
            .py_3()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                div().flex_1().min_w_32().max_w(px(SEARCH_WIDTH)).child(
                    Input::new(&self.query)
                        .small()
                        .cleanable(true)
                        .aria_label("Search the settings")
                        .prefix(quiet_icon(IconName::Search, cx)),
                ),
            )
            .child(caption(state, cx).flex_none().ml_auto())
            .child(
                Button::new("reset-all")
                    .outline()
                    .small()
                    .icon(IconName::Undo2)
                    .label("Reset all to the earlier values…")
                    .disabled(count == 0)
                    .tooltip_with_action(
                        "Return to the values that Pumice found before its first change",
                        &ResetHiddenSettings,
                        Some(WINDOW_CONTEXT),
                    )
                    .on_click(dispatch(ResetHiddenSettings)),
            )
    }

    fn render_list(&self, settings: &[SettingState], cx: &mut Context<Self>) -> Vec<AnyElement> {
        let query = self.query.read(cx).value();
        rows(settings, &query)
            .into_iter()
            .enumerate()
            .map(|(index, row)| match row {
                Row::Heading(area) => heading(area_label(area))
                    .pt(px(if index == 0 { 20. } else { 32. }))
                    .pb_2()
                    .into_any_element(),
                Row::Setting(state) => self.render_setting(state, cx),
            })
            .collect()
    }
}

impl Render for SettingsPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page = div().size_full().track_focus(&self.focus);
        let reading_of_settings = self.model.read(cx).settings();
        let Some(settings) = reading_of_settings.value().cloned() else {
            return page.child(match reading_of_settings.failure() {
                Some(failure) => empty(
                    IconName::SlidersHorizontal,
                    "Pumice cannot read the settings",
                    failure.clone(),
                )
                .into_any_element(),
                None => reading("Reading the settings…", cx).into_any_element(),
            });
        };
        let list = self.render_list(&settings, cx);
        let content = if list.is_empty() {
            empty(
                IconName::Search,
                "No setting contains these words",
                "The search reads the names, the descriptions, and the keys.",
            )
            .into_any_element()
        } else {
            scroll_area("settings", &self.scroll, |area| {
                area.flex().flex_col().px_6().pb_6().children(
                    list.into_iter()
                        .map(|row| div().w_full().max_w(px(LIST_WIDTH)).child(row)),
                )
            })
            .into_any_element()
        };
        page.child(
            v_flex()
                .size_full()
                .child(self.render_header(cx))
                .child(div().flex_1().min_h_0().child(content)),
        )
    }
}

#[cfg(test)]
mod tests {
    use pumice_core::SETTINGS;

    use super::*;

    #[test]
    fn the_search_reads_the_keys() {
        let find = |query: &str| -> Vec<SettingId> {
            let found = SETTINGS.iter().filter(|setting| matches(setting, query));
            found.map(|setting| setting.id).collect()
        };
        assert_eq!(find("appleshowallfiles"), [SettingId::ShowHiddenFiles]);
        assert_eq!(find("Dock size"), [SettingId::LockDockSize]);
        assert_eq!(find("").len(), SETTINGS.len());
        assert!(find("no such setting anywhere").is_empty());
    }

    #[test]
    fn the_catalog_keeps_the_areas_together() {
        let states: Vec<SettingState> = SETTINGS
            .iter()
            .map(|setting| SettingState {
                setting,
                value: None,
                is_changed: false,
                original: None,
                is_managed: false,
            })
            .collect();
        let areas: Vec<Area> = rows(&states, "")
            .iter()
            .filter_map(|row| match row {
                Row::Heading(area) => Some(*area),
                Row::Setting(_) => None,
            })
            .collect();
        let unique: HashSet<Area> = areas.iter().copied().collect();
        assert_eq!(areas.len(), unique.len());
    }
}
