//! The health of the Mac: what needs a step, and what is as expected.

use std::collections::HashSet;

use gpui_kit::{
    AnyElement, App, Context, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, ScrollHandle, SharedString, StatefulInteractiveElement as _,
    StyleRefinement, Styled as _, Subscription, Window,
    component::{
        ActiveTheme as _, Icon, Sizable as _, StyledExt as _, accordion::Accordion, button::Button,
        h_flex, v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    px, text,
};
use pumice_core::{Check, Level, Subject};

use crate::{
    assets::IconName,
    format,
    model::{Destination, Health, Model, Page},
    theme::{BODY, TITLE, level_color, text_width},
    ui::{
        elements::{caption, empty, open_state, paragraph, properties, reading, scroll_area},
        system::System,
    },
};

const LIST_WIDTH: f32 = 720.;
const MACHINE_WIDTH: f32 = 220.;
/// The place of the values that a user compares.
const VALUE_WIDTH: f32 = 160.;

pub struct HealthPage {
    model: Entity<Model>,
    /// The good checks whose explanations are visible.
    open: HashSet<Subject>,
    scroll: ScrollHandle,
    focus: FocusHandle,
    _refresh: Subscription,
}

/// Something that the user can do about a check.
enum Step {
    Page(Page),
    System(System),
}

impl Step {
    fn of(subject: Subject) -> Option<Self> {
        Some(match subject {
            Subject::DiskSpace => Self::Page(Page::DiskSpace),
            Subject::Battery => Self::System(System::BatterySettings),
            Subject::Disk | Subject::Backup => Self::System(System::TimeMachineSettings),
            Subject::Memory | Subject::Swap => Self::System(System::ActivityMonitor),
            Subject::Updates => Self::System(System::SoftwareUpdate),
            Subject::FileVault => Self::System(System::FileVaultSettings),
            // Only the user knows a good time for a restart.
            Subject::Uptime => return None,
        })
    }
}

/// Returns the name of a level. The color alone is not sufficient.
fn level_name(level: Level) -> &'static str {
    match level {
        Level::Good => "Good",
        Level::Unknown => "Not available",
        Level::Attention => "Attention",
        Level::Problem => "Problem",
    }
}

/// Returns the level of all checks together, and its explanation. A missing value
/// does not prove a good condition.
fn summary(checks: &[Check]) -> (Level, String) {
    let level = checks.iter().map(|check| check.level).max();
    let urgent = checks.iter().filter(|check| check.level.is_urgent());
    let unknown = checks.iter().filter(|check| check.level == Level::Unknown);
    let without_result = match unknown.count() {
        0 => None,
        1 => Some("1 check has no result".to_owned()),
        count => Some(format!("{count} checks have no result")),
    };
    let title = match (urgent.count(), without_result) {
        (0, None) => "This Mac is in good condition".to_owned(),
        (0, Some(text)) => format!("No problem found, but {text}"),
        (urgent, text) => {
            let urgent = match urgent {
                1 => "1 check needs your attention".to_owned(),
                count => format!("{count} checks need your attention"),
            };
            text.map_or_else(|| urgent.clone(), |text| format!("{urgent}, and {text}"))
        }
    };
    (level.unwrap_or(Level::Unknown), title)
}

fn level_icon(level: Level) -> IconName {
    match level {
        Level::Good => IconName::CircleCheck,
        Level::Unknown => IconName::CircleQuestionMark,
        Level::Attention => IconName::TriangleAlert,
        Level::Problem => IconName::CircleAlert,
    }
}

impl Focusable for HealthPage {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl HealthPage {
    pub fn new(model: Entity<Model>, cx: &mut Context<Self>) -> Self {
        Self {
            _refresh: cx.observe(&model, |_, _, cx| cx.notify()),
            model,
            open: HashSet::new(),
            scroll: ScrollHandle::new(),
            focus: cx.focus_handle(),
        }
    }

    /// Shows a check that needs a step, or whose value is missing.
    fn render_open_check(&self, check: &Check, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let color = level_color(check.level, cx);
        h_flex()
            .id(check.title)
            .items_start()
            .gap_3()
            .py_4()
            .border_t_1()
            .border_color(theme.border)
            .child(
                div()
                    .flex_none()
                    .pt_0p5()
                    .child(Icon::new(level_icon(check.level)).small().text_color(color)),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .text_size(BODY)
                    .child(
                        h_flex()
                            .gap_3()
                            .child(div().font_semibold().child(text!(check.title)))
                            .child(
                                div()
                                    .text_color(color)
                                    .child(text!(level_name(check.level))),
                            )
                            .child(div().flex_1())
                            // The level already says that the value is missing.
                            .when(check.value != level_name(check.level), |this| {
                                this.child(div().font_semibold().child(text!(check.value.clone())))
                            }),
                    )
                    .child(paragraph(check.reason.clone()))
                    .children(self.render_step(check, cx)),
            )
            .into_any_element()
    }

    fn render_step(&self, check: &Check, cx: &mut Context<Self>) -> Option<AnyElement> {
        let is_backup = check.subject == Subject::Backup;
        let step = if is_backup && check.level == Level::Unknown {
            Step::System(System::FullDiskAccessSettings)
        } else {
            Step::of(check.subject)?
        };
        let button = Button::new(SharedString::from(format!("step-{}", check.title)))
            .outline()
            .small();
        let button = match step {
            Step::Page(page) => button
                .label("Find what uses the space")
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.model
                        .update(cx, |model, cx| model.show(Destination::Page(page), cx));
                })),
            Step::System(system) => button
                .icon(IconName::ExternalLink)
                .label(system.label())
                .on_click(move |_, _, cx| system.open(cx)),
        };
        Some(h_flex().pt_2().child(button).into_any_element())
    }

    /// Shows the good checks in one line each. A click shows the explanation.
    fn render_good_checks(&self, checks: &[Check], cx: &mut Context<Self>) -> impl IntoElement {
        let subjects: Vec<Subject> = checks.iter().map(|check| check.subject).collect();
        let list = Accordion::new("good-checks")
            .multiple(true)
            .h_auto()
            .on_toggle_click(cx.listener(move |this, open: &[usize], _, cx| {
                this.open = open.iter().map(|&index| subjects[index]).collect();
                cx.notify();
            }));
        let muted = cx.theme().muted_foreground;
        checks.iter().fold(list, |list, check| {
            let color = level_color(check.level, cx);
            let title = h_flex()
                .flex_1()
                .min_w_0()
                .gap_2()
                .child(Icon::new(level_icon(check.level)).small().text_color(color))
                .child(div().flex_1().min_w_0().child(check.title))
                .child(
                    div()
                        .max_w(text_width(VALUE_WIDTH))
                        .text_right()
                        .font_normal()
                        .text_color(muted)
                        .child(check.value.clone()),
                );
            let is_open = self.open.contains(&check.subject);
            // The item has no description for VoiceOver, so the name ends with the state.
            let label = format!("{}: {}, {}", check.title, check.value, open_state(is_open));
            list.item(|item| {
                item.open(is_open)
                    .title(title)
                    .accessibility_label(label)
                    .text_size(BODY)
                    .content_style(StyleRefinement::default().pl_9().pb_3())
                    .child(paragraph(check.reason.clone()))
            })
        })
    }

    fn render_checks(&self, health: &Health, cx: &mut Context<Self>) -> impl IntoElement {
        let (level, title) = summary(&health.checks);
        let (good, other): (Vec<Check>, Vec<Check>) = health
            .checks
            .iter()
            .cloned()
            .partition(|check| check.level == Level::Good);
        let other: Vec<AnyElement> = other
            .iter()
            .map(|check| self.render_open_check(check, cx))
            .collect();
        let good =
            (!good.is_empty()).then(|| self.render_good_checks(&good, cx).into_any_element());
        v_flex()
            .flex_1()
            .min_w_0()
            .max_w(px(LIST_WIDTH))
            .child(
                h_flex()
                    .items_start()
                    .gap_3()
                    .pb_6()
                    .child(
                        div()
                            .flex_none()
                            .pt_1()
                            .child(Icon::new(level_icon(level)).text_color(level_color(level, cx))),
                    )
                    .child(
                        v_flex()
                            .gap_0p5()
                            .child(
                                div()
                                    .id("health-title")
                                    .role(gpui_kit::Role::Heading)
                                    .aria_label(title.clone())
                                    .text_size(TITLE)
                                    .font_semibold()
                                    .child(title),
                            )
                            .child(caption(
                                format!(
                                    "Checked at {}. The checks only read.",
                                    format::time_of_day(health.read_at)
                                ),
                                cx,
                            )),
                    ),
            )
            .children(other)
            .children(good)
    }

    /// Shows which Mac this is.
    fn render_machine(&self, health: &Health, cx: &Context<Self>) -> impl IntoElement {
        let machine = self.model.read(cx).machine();
        let unknown = || SharedString::from("Not available");
        let text = |text: Option<&String>| text.map_or_else(unknown, |text| text.clone().into());
        let uptime = health
            .checks
            .iter()
            .find(|check| check.subject == Subject::Uptime);
        let value = |value: SharedString, detail: Option<SharedString>| {
            v_flex()
                .gap_0p5()
                .child(div().font_medium().child(text!(value)))
                .children(detail.map(|detail| caption(detail, cx)))
                .into_any_element()
        };
        let machine_name = value(
            text(machine.and_then(|machine| machine.model.as_ref())),
            machine
                .and_then(|machine| machine.chip.clone())
                .map(Into::into),
        );
        let system = text(machine.and_then(|machine| machine.system.as_ref()));
        let uptime = value(
            uptime.map_or_else(unknown, |check| check.value.clone().into()),
            health.started_at.map(|time| {
                format!("Started on {}", format::date_time(format::seconds(time))).into()
            }),
        );
        div()
            .flex_none()
            .w(text_width(MACHINE_WIDTH))
            .pt_1()
            .child(properties([
                ("Model", machine_name),
                ("macOS", value(system, None)),
                ("Time since the last start", uptime),
            ]))
    }
}

impl Render for HealthPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page = div().size_full().track_focus(&self.focus);
        let reading_of_health = self.model.read(cx).health();
        let Some(health) = reading_of_health.value().cloned() else {
            return page.child(match reading_of_health.failure() {
                Some(failure) => empty(
                    IconName::Activity,
                    "Pumice cannot read the values",
                    failure.clone(),
                )
                .into_any_element(),
                None => reading("Reading the values of this Mac…", cx).into_any_element(),
            });
        };
        let content = h_flex()
            .items_start()
            .justify_between()
            .gap_8()
            .p_6()
            .child(self.render_checks(&health, cx))
            .child(self.render_machine(&health, cx));
        page.child(scroll_area("health", &self.scroll, |area| {
            area.child(content)
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_value_is_not_a_good_condition() {
        let summary = |levels: &[Level]| {
            let checks = levels.iter().map(|&level| Check {
                subject: Subject::Disk,
                title: "Disk condition",
                level,
                value: String::new(),
                reason: String::new(),
            });
            summary(&checks.collect::<Vec<_>>())
        };
        let good = Level::Good;
        assert_eq!(
            summary(&[good, good]),
            (good, "This Mac is in good condition".to_owned())
        );
        assert_eq!(
            summary(&[Level::Unknown, good]),
            (
                Level::Unknown,
                "No problem found, but 1 check has no result".to_owned()
            )
        );
        assert_eq!(
            summary(&[Level::Problem, Level::Unknown, Level::Unknown]),
            (
                Level::Problem,
                "1 check needs your attention, and 2 checks have no result".to_owned()
            )
        );
    }
}
