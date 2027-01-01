//! One hidden setting: the explanation, the control, and the details.

use gpui_kit::{
    AnyElement, Context, ElementId, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, Styled as _,
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _, StyledExt as _,
        button::{Button, ButtonVariants as _},
        collapsible::Collapsible,
        description_list::DescriptionList,
        h_flex,
        menu::{DropdownMenu as _, PopupMenuItem},
        switch::Switch,
        v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    px, relative, text,
};
use pumice_core::{Kind, Reload};
use pumice_macos::SettingState;

use super::{SettingsPage, values};
use crate::{
    assets::IconName,
    model::{Job, Run},
    theme::{BODY, text_width},
    ui::elements::{caption, commands, disclosure, facts, quiet_icon, sources},
};

const DESCRIPTION_WIDTH: f32 = 580.;
/// The width of the names in the list of commands, with the space after them.
const VALUE_WIDTH: f32 = 172.;
/// The size of the mark next to a changed setting.
const MARK: f32 = 6.;

impl SettingsPage {
    pub(super) fn render_setting(
        &self,
        state: &SettingState,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let setting = state.setting;
        let id = setting.id;
        let is_open = self.open.contains(&id);
        // The component `Badge` puts its dot only at the corner of another element.
        let mark = state.is_changed.then(|| {
            div()
                .absolute()
                .left(px(-14.))
                .top(px(24.))
                .size(px(MARK))
                .rounded_full()
                .bg(cx.theme().primary)
        });
        let title = div().flex_1().min_w_0().font_medium().child(setting.title);
        let title = disclosure(setting.key, is_open, setting.title, None, title, cx)
            .w_full()
            .ml_neg_1()
            .min_h_7()
            .on_click(cx.listener(move |this, _, _, cx| this.toggle_details(id, cx)));
        let description = div()
            .max_w(text_width(DESCRIPTION_WIDTH))
            .pl_5()
            .text_size(BODY)
            .line_height(relative(1.45))
            .text_color(cx.theme().muted_foreground)
            .child(text!(setting.description));
        Collapsible::new()
            .open(is_open)
            .relative()
            .py_3()
            .border_t_1()
            .border_color(cx.theme().border)
            .children(mark)
            .child(
                h_flex()
                    .id((ElementId::from(setting.key), "row"))
                    .items_start()
                    .gap_4()
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_0p5()
                            .child(title)
                            .child(description)
                            .children(self.render_state(state, cx)),
                    )
                    .child(self.render_control(state, cx)),
            )
            .when(is_open, |this| this.content(details(state, cx)))
            .into_any_element()
    }

    fn render_control(&self, state: &SettingState, cx: &mut Context<Self>) -> impl IntoElement {
        let setting = state.setting;
        let id = setting.id;
        let is_locked = state.is_managed || self.model.read(cx).is_changing(setting.key);
        let current = SharedString::from(values::label(setting, state.value.as_ref()));
        let choices = values::choices(setting);
        let control = if setting.kind == Kind::Switch {
            // The switch and the list of values use the same names.
            let is_on = current == "On";
            let target = if is_on { "Off" } else { "On" };
            let value = choices
                .iter()
                .find(|choice| choice.label == target)
                .and_then(|choice| values::stored(state, choice));
            Switch::new(SharedString::from(format!("value-{}", setting.key)))
                .checked(is_on)
                .disabled(is_locked)
                .accessibility_label(setting.title)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.change(id, value.clone(), cx);
                }))
                .into_any_element()
        } else {
            let page = cx.entity().downgrade();
            let items: Vec<_> = choices
                .iter()
                .map(|choice| {
                    let is_current = values::is_choice(setting, state.value.as_ref(), choice);
                    (choice.label, values::stored(state, choice), is_current)
                })
                .collect();
            Button::new(SharedString::from(format!("value-{}", setting.key)))
                .outline()
                .small()
                .label(current.clone())
                .accessibility_label(format!("{}: {current}", setting.title))
                .dropdown_caret(true)
                .disabled(is_locked)
                .dropdown_menu_with_anchor(gpui_kit::Anchor::TopRight, move |menu, _, _| {
                    items
                        .iter()
                        .cloned()
                        .fold(menu, |menu, (label, value, is_current)| {
                            let page = page.clone();
                            menu.item(PopupMenuItem::new(label).checked(is_current).on_click(
                                move |_, _, cx| {
                                    if is_current {
                                        return;
                                    }
                                    // The page exists as long as the window.
                                    let _ = page.update(cx, |page, cx| {
                                        page.change(id, value.clone(), cx);
                                    });
                                },
                            ))
                        })
                })
                .into_any_element()
        };
        let reset = state.is_changed.then(|| {
            let earlier = values::label(setting, state.original.as_ref());
            Button::new(SharedString::from(format!("reset-{}", setting.key)))
                .ghost()
                .small()
                .label("Reset")
                .accessibility_label(format!("Reset {}", setting.title))
                .tooltip(format!("Return to the earlier value: {earlier}"))
                .disabled(is_locked)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.model
                        .update(cx, |model, cx| model.restore_setting(id, cx));
                }))
        });
        h_flex()
            .flex_none()
            .min_h_7()
            .justify_end()
            .gap_2()
            .children(reset)
            .child(control)
    }

    /// Shows the step that makes a change visible, or who controls the setting.
    fn render_state(
        &self,
        state: &SettingState,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let setting = state.setting;
        let line = h_flex().pl_5().pt_2().gap_3().text_size(BODY);
        if state.is_managed {
            return Some(
                line.gap_1p5()
                    .child(quiet_icon(IconName::Lock, cx).xsmall())
                    .child(caption("Your organization controls this setting", cx)),
            );
        }
        let model = self.model.read(cx);
        if model.needs_reload(setting.id) {
            return match setting.reload {
                Reload::Nothing => None,
                Reload::LogOut => Some(line.child(text!("Log out to see the change"))),
                Reload::ReopenApps => {
                    Some(line.child(text!("Open your apps again to see the change")))
                }
                Reload::Task(id) => {
                    let task = id.task();
                    let job = Job::Task(id);
                    let is_running = model.run(job).is_some_and(Run::is_running);
                    let button = Button::new(SharedString::from(format!("reload-{}", setting.key)))
                        .outline()
                        .small()
                        .label(task.title)
                        .loading(is_running)
                        .tooltip(task.changes)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.model.update(cx, |model, cx| model.start(job, cx));
                        }));
                    Some(
                        line.child(text!(format!("{} to see the change", task.title)))
                            .child(button),
                    )
                }
            };
        }
        values::is_foreign(state).then(|| {
            line.child(caption(
                "Not the standard of macOS. You or another app selected this value.",
                cx,
            ))
        })
    }
}

/// Shows the standard, the earlier value, and the command of each value.
fn details(state: &SettingState, cx: &Context<SettingsPage>) -> impl IntoElement {
    let setting = state.setting;
    let mut lines = vec![("Standard", SharedString::from(setting.default))];
    if state.is_changed {
        let earlier = values::label(setting, state.original.as_ref());
        lines.push(("Earlier value", earlier.into()));
    }
    let effect = match setting.reload {
        Reload::Nothing => "At once".to_owned(),
        Reload::Task(id) => format!("After the task \u{201c}{}\u{201d}", id.task().title),
        Reload::ReopenApps => "In each app that you open after the change".to_owned(),
        Reload::LogOut => "After you log out".to_owned(),
    };
    lines.push(("Visible", effect.into()));
    let choices = values::choices(setting);
    let command_list = DescriptionList::horizontal()
        .large()
        .columns(1)
        .bordered(false)
        .label_width(text_width(VALUE_WIDTH));
    let command_list = choices
        .iter()
        .enumerate()
        .fold(command_list, |list, (index, choice)| {
            let lines = [values::command(
                setting,
                values::stored(state, choice).as_ref(),
            )];
            let copy = SharedString::from(format!("copy-{}-{index}", setting.key));
            let name = text!(id = ("choice", index), choice.label);
            let name = div().pt_1p5().text_size(BODY).child(name);
            let command = commands(copy, &lines, cx);
            list.item(name.into_any_element(), command.into_any_element(), 1)
        });
    v_flex()
        .id((ElementId::from(setting.key), "details"))
        .pl_5()
        .pt_3()
        .gap_3()
        .child(facts(lines))
        .child(
            v_flex()
                .gap_1p5()
                .child(caption("Pumice runs one of these commands", cx))
                .child(command_list),
        )
        .child(sources(setting.sources, cx))
}
