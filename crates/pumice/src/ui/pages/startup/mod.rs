//! The programs that macOS starts by itself.

mod details;
mod texts;

use std::path::PathBuf;

use gpui_kit::{
    AnyElement, App, Context, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Role, ScrollHandle, SharedString, StatefulInteractiveElement as _,
    Styled as _, Subscription, Window,
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _, StyledExt as _, button::Button, h_flex,
        switch::Switch, v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    px, text,
};
use pumice_core::{Level, StartupItem, StartupKind};
use pumice_macos::StartupReport;

use crate::{
    actions::{LIST_CONTEXT, SelectNext, SelectPrevious, Toggle},
    assets::IconName,
    format,
    model::Model,
    theme::{BODY, CAPTION, is_narrow, level_color, text_width},
    ui::{
        dialogs::Confirmation,
        elements::{banner, caption, empty, heading, reading, scroll_area},
        notices,
        system::System,
    },
};

const DETAILS_WIDTH: f32 = 340.;
const SIGNER_WIDTH: f32 = 136.;
const TRIGGER_WIDTH: f32 = 120.;
const STATE_WIDTH: f32 = 80.;
const SWITCH_WIDTH: f32 = 40.;
/// The names of the columns. VoiceOver also reads the names before the values.
const SIGNER: &str = "Signed by";
const TRIGGER: &str = "Starts";

/// Identifies an item after a new reading.
type Key = (StartupKind, Option<PathBuf>, String);

/// A row of the list.
enum Row<'a> {
    Heading(&'static str),
    Item(&'a StartupItem),
}

pub struct StartupPage {
    model: Entity<Model>,
    selection: Option<Key>,
    /// Whether the last drawing had no space for all columns.
    is_narrow: bool,
    list_scroll: ScrollHandle,
    details_scroll: ScrollHandle,
    focus: FocusHandle,
    _refresh: Subscription,
}

fn key(item: &StartupItem) -> Key {
    (item.kind, item.file.clone(), item.title.clone())
}

/// Returns the broken items first, and then the groups.
fn rows(items: &[StartupItem]) -> Vec<Row<'_>> {
    let mut rows = Vec::new();
    let broken: Vec<_> = items.iter().filter(|item| item.problem.is_some()).collect();
    if !broken.is_empty() {
        rows.push(Row::Heading("Broken"));
        rows.extend(broken.into_iter().map(Row::Item));
    }
    let mut others: Vec<_> = items.iter().filter(|item| item.problem.is_none()).collect();
    // The sort keeps the order of the names in each group.
    others.sort_by_key(|item| (item.kind, item.owner == pumice_core::Owner::AllUsers));
    let mut group = None;
    for item in others {
        let name = texts::group(item.kind, item.owner);
        if group != Some(name) {
            group = Some(name);
            rows.push(Row::Heading(name));
        }
        rows.push(Row::Item(item));
    }
    rows
}

impl Focusable for StartupPage {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl StartupPage {
    pub fn new(model: Entity<Model>, cx: &mut Context<Self>) -> Self {
        Self {
            _refresh: cx.observe(&model, |_, _, cx| cx.notify()),
            model,
            selection: None,
            is_narrow: false,
            list_scroll: ScrollHandle::new(),
            details_scroll: ScrollHandle::new(),
            focus: cx.focus_handle().tab_stop(true),
        }
    }

    /// Returns the selected item. The first item is selected at the start.
    fn selected<'a>(&self, report: &'a StartupReport) -> Option<&'a StartupItem> {
        let items = || {
            rows(&report.items).into_iter().filter_map(|row| match row {
                Row::Item(item) => Some(item),
                Row::Heading(_) => None,
            })
        };
        let selected = items().find(|item| self.selection == Some(key(item)));
        selected.or_else(|| items().next())
    }

    fn step(&mut self, distance: isize, cx: &mut Context<Self>) {
        let Some(report) = self.model.read(cx).startup_items().value().cloned() else {
            return;
        };
        let selected = self.selected(&report).map(key);
        let rows = rows(&report.items);
        let items: Vec<(usize, Key)> = rows
            .iter()
            .enumerate()
            .filter_map(|(index, row)| match row {
                Row::Item(item) => Some((index, key(item))),
                Row::Heading(_) => None,
            })
            .collect();
        let position = items
            .iter()
            .position(|(_, key)| Some(key) == selected.as_ref());
        let target = position.unwrap_or(0).saturating_add_signed(distance);
        if let Some((index, key)) = items.into_iter().nth(target) {
            self.list_scroll.scroll_to_item(index);
            self.select(key, cx);
        }
    }

    fn select(&mut self, key: Key, cx: &mut Context<Self>) {
        self.selection = Some(key);
        self.details_scroll = ScrollHandle::new();
        cx.notify();
    }

    fn toggle_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let report = self.model.read(cx).startup_items().value().cloned();
        let item = report.as_ref().and_then(|report| self.selected(report));
        let Some(item) = item else {
            return;
        };
        match texts::lock(item) {
            Some(reason) => {
                notices::warn("Pumice cannot change this item", reason, None, window, cx)
            }
            None => self.confirm(item, window, cx),
        }
    }

    /// Asks before an agent starts or stops.
    fn confirm(&self, item: &StartupItem, window: &mut Window, cx: &mut Context<Self>) {
        let is_on = !texts::is_on(item);
        let commands = match self.model.read(cx).agent_commands(item, is_on) {
            Ok(commands) => commands,
            Err(reason) => {
                notices::warn("Pumice cannot change this item", reason, None, window, cx);
                return;
            }
        };
        let is_loaded = item.status().is_some_and(|status| status.is_loaded);
        let verb = if is_on { "Start" } else { "Stop" };
        let changes = match (is_on, is_loaded) {
            (true, false) => {
                "macOS loads the agent now and at each login. The program runs at its next event."
            }
            (true, true) => "macOS loads the agent at each login. The program is already loaded.",
            (false, true) => {
                "The program ends now, and macOS does not start it again. The file stays. The features that need the program stop."
            }
            (false, false) => {
                "macOS does not load the agent at the next login. The file stays. The features that need the program stop."
            }
        };
        let (model, item) = (self.model.clone(), item.clone());
        Confirmation::new(format!("{verb} {}?", item.title), verb)
            .fact("Changes", changes)
            .fact(
                "To return",
                "Select Undo in the history. The agent returns to its present state.",
            )
            .commands(commands)
            .open(
                move |cx| {
                    let item = item.clone();
                    model.update(cx, |model, cx| model.set_agent(item, is_on, cx));
                },
                window,
                cx,
            );
    }

    fn render_columns(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let column = |name: &'static str, width: f32| {
            let column = caption(name, cx).id(name);
            column.flex_none().w(text_width(width))
        };
        h_flex()
            .flex_none()
            .gap_3()
            .pl_6()
            .pr_6()
            .pt_4()
            .pb_2()
            .child(caption("Name and program", cx).flex_1())
            // The details contain both values.
            .when(!self.is_narrow, |this| {
                this.child(column(SIGNER, SIGNER_WIDTH))
                    .child(column(TRIGGER, TRIGGER_WIDTH))
            })
            .child(column("State", STATE_WIDTH))
            .child(div().flex_none().w(text_width(SWITCH_WIDTH)))
    }

    fn render_item(
        &self,
        index: usize,
        item: &StartupItem,
        is_selected: bool,
        has_ring: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let key = key(item);
        let program = match (&item.problem, &item.program) {
            (Some(problem), _) => texts::short_problem(problem).into(),
            (None, Some(program)) => format::path(program),
            (None, None) => "No program".to_owned(),
        };
        let color = match &item.problem {
            Some(_) => level_color(Level::Attention, cx),
            None => muted,
        };
        let (signer, triggers) = (texts::signer(&item.signer), texts::triggers(item));
        let description = if self.is_narrow {
            program.clone()
        } else {
            format!("{program}, {SIGNER}: {signer}, {TRIGGER}: {triggers}")
        };
        let cell = |text: SharedString, width: f32| {
            div()
                .flex_none()
                .w(text_width(width))
                .truncate()
                .text_color(muted)
                .child(text)
        };
        let is_changing = item
            .label
            .as_deref()
            .is_some_and(|label| self.model.read(cx).is_changing(label));
        let switch = item.can_change().then(|| {
            let changed = item.clone();
            Switch::new(("startup-switch", index))
                .checked(texts::is_on(item))
                .disabled(is_changing || texts::lock(item).is_some())
                // The Space key changes the selected row.
                .tab_stop(false)
                .accessibility_label(format!("Start {} automatically", item.title))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.confirm(&changed, window, cx);
                }))
        });
        h_flex()
            .id(("startup-item", index))
            .role(Role::ListItem)
            .aria_label(format!("{}, {}", item.title, texts::state(item)))
            .aria_description(description)
            .aria_selected(is_selected)
            .gap_3()
            .px_2()
            .py_1p5()
            .rounded(theme.radius)
            .border_1()
            .border_color(if is_selected && has_ring {
                theme.ring
            } else {
                gpui_kit::transparent_black()
            })
            .text_size(BODY)
            .cursor_default()
            .when(is_selected, |this| this.bg(theme.list_active))
            .when(!is_selected, |this| {
                this.hover(|this| this.bg(theme.list_hover))
                    .active(|this| this.bg(theme.muted))
            })
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().font_medium().child(item.title.clone()))
                    .child(
                        div()
                            .truncate()
                            .text_size(CAPTION)
                            .text_color(color)
                            .child(program),
                    ),
            )
            .when(!self.is_narrow, |this| {
                this.child(cell(signer.into(), SIGNER_WIDTH))
                    .child(cell(triggers.into(), TRIGGER_WIDTH))
            })
            .child(cell(texts::state(item).into(), STATE_WIDTH))
            .child(
                h_flex()
                    .flex_none()
                    .w(text_width(SWITCH_WIDTH))
                    .justify_end()
                    .children(switch),
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.select(key.clone(), cx);
                this.focus.focus(window, cx);
            }))
            .into_any_element()
    }

    /// Shows the items below the names of their groups.
    ///
    /// The component `DataTable` cannot show a name between its rows. The component
    /// `List` has no columns.
    fn render_list(
        &self,
        report: &StartupReport,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let has_ring = self.focus.is_focused(window) && window.last_input_was_keyboard();
        let selected = self.selected(report).map(key);
        let rows: Vec<AnyElement> = rows(&report.items)
            .into_iter()
            .enumerate()
            .map(|(index, row)| match row {
                Row::Heading(name) => heading(name)
                    .px_2()
                    .pt(px(if index == 0 { 4. } else { 20. }))
                    .pb_1()
                    .into_any_element(),
                Row::Item(item) => {
                    let is_selected = Some(key(item)) == selected;
                    self.render_item(index, item, is_selected, has_ring, cx)
                }
            })
            .collect();
        let notice = (!report.has_login_items).then(|| {
            div().px_6().pt_4().child(banner(
                IconName::Lock,
                level_color(Level::Unknown, cx),
                h_flex()
                    .gap_3()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(text!("macOS did not let Pumice read the login items.")),
                    )
                    .child(
                        Button::new("login-items-access")
                            .outline()
                            .small()
                            .icon(IconName::ExternalLink)
                            .label(System::LoginItemsSettings.label())
                            .on_click(|_, _, cx| System::LoginItemsSettings.open(cx)),
                    ),
                cx,
            ))
        });
        v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .children(notice)
            .child(self.render_columns(cx))
            .child(
                div()
                    .id("startup-items")
                    .role(Role::List)
                    .aria_label("Startup items")
                    .key_context(LIST_CONTEXT)
                    .track_focus(&self.focus)
                    .on_action(cx.listener(|this, _: &SelectNext, _, cx| this.step(1, cx)))
                    .on_action(cx.listener(|this, _: &SelectPrevious, _, cx| this.step(-1, cx)))
                    .on_action(cx.listener(|this, _: &Toggle, window, cx| {
                        this.toggle_selected(window, cx);
                    }))
                    .flex_1()
                    .min_h_0()
                    .child(scroll_area("startup-scroll", &self.list_scroll, |area| {
                        area.flex().flex_col().px_4().pb_4().children(rows)
                    })),
            )
    }
}

impl Render for StartupPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.is_narrow = is_narrow(window);
        let page = div().flex().size_full();
        let reading_of_items = self.model.read(cx).startup_items();
        let Some(report) = reading_of_items.value().cloned() else {
            return page
                .track_focus(&self.focus)
                .child(match reading_of_items.failure() {
                    Some(failure) => empty(
                        IconName::Power,
                        "Pumice cannot read the startup items",
                        failure.clone(),
                    )
                    .into_any_element(),
                    None => reading("Reading the startup items and their signatures…", cx)
                        .into_any_element(),
                });
        };
        let details = self
            .selected(&report)
            .map(|item| self.render_details(item, cx));
        let Some(details) = details else {
            return page.track_focus(&self.focus).child(empty(
                IconName::Power,
                "No startup items",
                "No app and no tool starts by itself. The parts of macOS do not appear here.",
            ));
        };
        let border = cx.theme().border;
        page.child(self.render_list(&report, window, cx)).child(
            div()
                .flex_none()
                .w(px(DETAILS_WIDTH))
                .h_full()
                .border_l_1()
                .border_color(border)
                .child(scroll_area(
                    "startup-details",
                    &self.details_scroll,
                    |area| area.child(details),
                )),
        )
    }
}
