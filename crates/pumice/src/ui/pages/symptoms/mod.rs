//! The problems of the user, and the tasks that help.

mod remedy;

use std::path::PathBuf;

use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, ParentElement as _, PathPromptOptions, Render, Role,
    ScrollHandle, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Window,
    component::{
        ActiveTheme as _, Sizable as _, StyledExt as _,
        empty::{Empty, EmptyHeader},
        input::{Input, InputEvent, InputState},
        v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    px, relative,
};
use pumice_core::{
    BACKGROUND_JOBS, Impact, PERIODIC_EXPLANATION, Remedy, SYMPTOMS, Symptom, TASKS, Task, TaskId,
};

use crate::{
    actions::{LIST_CONTEXT, SelectNext, SelectPrevious},
    assets::IconName,
    model::{Job, Model},
    theme::{BODY, TITLE, is_narrow},
    ui::{
        dialogs::Confirmation,
        elements::{
            caption, empty_description, facts, heading, paragraph, quiet_icon, scroll_area,
        },
    },
};

const LIST_WIDTH: f32 = 360.;
const DETAILS_WIDTH: f32 = 760.;

/// The kinds of tasks. The kind with the smallest effect is the first.
const IMPACTS: [Impact; 4] = [
    Impact::ReadsOnly,
    Impact::Restarts,
    Impact::Rebuilds,
    Impact::Deletes,
];

/// What the right side shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Selection {
    Symptom(&'static Symptom),
    Task(&'static Task),
    /// The reason why no task cleans the Mac on a schedule.
    Schedule,
}

/// A row of the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Row {
    Heading(&'static str),
    Subheading(&'static str),
    Item(Selection),
}

/// The answer to the question whether a task helped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Answer {
    Solved,
    /// The symptom has no other step.
    NoOtherStep,
}

pub struct SymptomsPage {
    model: Entity<Model>,
    query: Entity<InputState>,
    rows: Vec<Row>,
    selection: Option<Selection>,
    /// The position of the visible remedy.
    open: Option<usize>,
    answer: Option<Answer>,
    /// Whether the last drawing had no space for the effects next to the names.
    is_narrow: bool,
    list_scroll: ScrollHandle,
    details_scroll: ScrollHandle,
    output_scroll: ScrollHandle,
    focus: FocusHandle,
    _subscriptions: [Subscription; 2],
}

impl Selection {
    fn title(self) -> &'static str {
        match self {
            Self::Symptom(symptom) => symptom.title,
            Self::Task(task) => task.title,
            Self::Schedule => "Why there is no scheduled cleaning",
        }
    }

    /// Returns whether the entry contains every word of the search. The words can
    /// also be in the explanations of the tasks.
    fn matches(self, query: &str) -> bool {
        let mut text = self.title().to_lowercase();
        let mut add = |part: &str| {
            text.push('\n');
            text.push_str(&part.to_lowercase());
        };
        let mut add_task = |task: &Task| {
            for part in [task.title, task.purpose, task.changes] {
                add(part);
            }
        };
        match self {
            Self::Symptom(symptom) => {
                for remedy in symptom.remedies {
                    if let Remedy::Task(id) = remedy {
                        add_task(id.task());
                    }
                }
                add(symptom.advice);
            }
            Self::Task(task) => add_task(task),
            Self::Schedule => add(PERIODIC_EXPLANATION),
        }
        query.split_whitespace().all(|word| text.contains(word))
    }
}

/// Returns the name of a kind of tasks.
fn impact_label(impact: Impact) -> &'static str {
    match impact {
        Impact::ReadsOnly => "Only reads",
        Impact::Restarts => "Restarts a part of macOS",
        Impact::Rebuilds => "Deletes data that macOS creates again",
        Impact::Deletes => "Deletes data",
    }
}

fn rows(query: &str) -> Vec<Row> {
    let query = query.trim().to_lowercase();
    let mut rows = Vec::new();
    let symptoms = SYMPTOMS.iter().map(Selection::Symptom);
    let symptoms: Vec<Row> = symptoms
        .filter(|symptom| symptom.matches(&query))
        .map(Row::Item)
        .collect();
    // The name of the page is their heading.
    rows.extend(symptoms);
    let mut tasks = Vec::new();
    for impact in IMPACTS {
        let group = TASKS
            .iter()
            .filter(|task| task.impact == impact)
            .map(Selection::Task)
            .filter(|task| task.matches(&query));
        let group: Vec<Row> = group.map(Row::Item).collect();
        if !group.is_empty() {
            tasks.push(Row::Subheading(impact_label(impact)));
            tasks.extend(group);
        }
    }
    if !tasks.is_empty() {
        rows.push(Row::Heading("All tasks"));
        rows.extend(tasks);
    }
    if Selection::Schedule.matches(&query) {
        rows.push(Row::Heading("Background"));
        rows.push(Row::Item(Selection::Schedule));
    }
    rows
}

impl Focusable for SymptomsPage {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl SymptomsPage {
    pub fn new(model: Entity<Model>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let query = cx.new(|cx| InputState::new(window, cx).placeholder("What is wrong?"));
        let subscriptions = [
            cx.observe(&model, |this, _, cx| {
                // The end of the output is the most interesting part.
                this.output_scroll.scroll_to_bottom();
                cx.notify();
            }),
            cx.subscribe_in(&query, window, |this, _, event, window, cx| match event {
                InputEvent::Change => this.search(cx),
                InputEvent::PressEnter { .. } => this.focus.focus(window, cx),
                _ => {}
            }),
        ];
        Self {
            model,
            query,
            selection: SYMPTOMS.first().map(Selection::Symptom),
            rows: rows(""),
            open: Some(0),
            answer: None,
            is_narrow: false,
            list_scroll: ScrollHandle::new(),
            details_scroll: ScrollHandle::new(),
            output_scroll: ScrollHandle::new(),
            focus: cx.focus_handle().tab_stop(true),
            _subscriptions: subscriptions,
        }
    }

    pub fn show_symptom(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let symptom = SYMPTOMS.iter().find(|symptom| symptom.id == id);
        if let Some(symptom) = symptom {
            self.show(Selection::Symptom(symptom), window, cx);
        }
    }

    pub fn show_task(&mut self, id: TaskId, window: &mut Window, cx: &mut Context<Self>) {
        self.show(Selection::Task(id.task()), window, cx);
    }

    /// Shows an entry that a search could hide.
    fn show(&mut self, selection: Selection, window: &mut Window, cx: &mut Context<Self>) {
        self.query
            .update(cx, |query, cx| query.set_value("", window, cx));
        self.rows = rows("");
        self.select(selection, cx);
        self.scroll_to_selection();
    }

    /// Moves the focus to the search field.
    pub fn find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.query.update(cx, |query, cx| query.focus(window, cx));
    }

    fn search(&mut self, cx: &mut Context<Self>) {
        self.rows = rows(&self.query.read(cx).value());
        let is_visible = items(&self.rows).any(|item| Some(item) == self.selection);
        if !is_visible {
            let first = items(&self.rows).next();
            match first {
                Some(first) => self.select(first, cx),
                None => self.selection = None,
            }
        }
        cx.notify();
    }

    fn select(&mut self, selection: Selection, cx: &mut Context<Self>) {
        if self.selection != Some(selection) {
            self.selection = Some(selection);
            self.open = Some(0);
            self.answer = None;
            self.details_scroll = ScrollHandle::new();
        }
        cx.notify();
    }

    fn step(&mut self, distance: isize, cx: &mut Context<Self>) {
        let items: Vec<Selection> = items(&self.rows).collect();
        let position = items.iter().position(|item| Some(*item) == self.selection);
        let target = position.map_or(0, |position| {
            let last = items.len().saturating_sub(1);
            position.saturating_add_signed(distance).min(last)
        });
        if let Some(&item) = items.get(target) {
            self.select(item, cx);
            self.scroll_to_selection();
        }
    }

    fn scroll_to_selection(&self) {
        let position = self
            .rows
            .iter()
            .position(|row| Some(*row) == self.selection.map(Row::Item));
        if let Some(position) = position {
            self.list_scroll.scroll_to_item(position);
        }
    }

    /// Opens a remedy, and closes the other ones.
    fn open(&mut self, index: usize, cx: &mut Context<Self>) {
        self.open = Some(index);
        self.answer = None;
        cx.notify();
    }

    /// Runs a task. A task that deletes data starts after a confirmation, because
    /// the user cannot undo it.
    fn start(&mut self, id: TaskId, window: &mut Window, cx: &mut Context<Self>) {
        let task = id.task();
        if task.impact != Impact::Deletes {
            self.run(id, cx);
            return;
        }
        let page = cx.entity().downgrade();
        Confirmation::new(format!("{}?", task.title), "Run the task")
            .fact("Changes", task.changes)
            .fact("You lose", task.loses)
            .fact("To return", task.undo)
            .commands(task.shown_commands())
            .dangerous()
            .open(
                move |cx| {
                    // The window can be closed.
                    let _ = page.update(cx, |page, cx| page.run(id, cx));
                },
                window,
                cx,
            );
    }

    fn run(&mut self, id: TaskId, cx: &mut Context<Self>) {
        self.answer = None;
        self.model
            .update(cx, |model, cx| model.start(Job::Task(id), cx));
    }

    /// Asks for an app, and checks it.
    fn select_app(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let selection = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Check".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = selection.await else {
                return;
            };
            if let Some(app) = paths.into_iter().next() {
                // The window can be closed.
                let _ = this.update(cx, |this, cx| this.check_app(app, cx));
            }
        })
        .detach();
    }

    fn check_app(&mut self, app: PathBuf, cx: &mut Context<Self>) {
        self.model.update(cx, |model, cx| model.check_app(app, cx));
    }

    fn render_row(
        &self,
        index: usize,
        row: Row,
        has_ring: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let item = match row {
            Row::Heading(text) => {
                return heading(text)
                    .px_2()
                    .pt(px(if index == 0 { 4. } else { 20. }))
                    .pb_1()
                    .into_any_element();
            }
            Row::Subheading(text) => {
                return caption(text, cx)
                    .id(("subheading", index))
                    .px_2()
                    .pt_2()
                    .pb_1()
                    .into_any_element();
            }
            Row::Item(item) => item,
        };
        let is_selected = Some(item) == self.selection;
        let theme = cx.theme();
        div()
            .id(("symptom", index))
            .role(Role::ListItem)
            .aria_label(item.title())
            .aria_selected(is_selected)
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
            .line_height(relative(1.4))
            .cursor_default()
            .when(is_selected, |this| this.bg(theme.list_active))
            .when(!is_selected, |this| {
                this.hover(|this| this.bg(theme.list_hover))
                    .active(|this| this.bg(theme.muted))
            })
            .child(item.title())
            .on_click(cx.listener(move |this, _, window, cx| {
                this.select(item, cx);
                this.focus.focus(window, cx);
            }))
            .into_any_element()
    }

    /// Shows the symptoms and the tasks.
    ///
    /// The component `List` measures one height for all headings. The first group
    /// here has no heading, and the group of the tasks has headings of two levels.
    fn render_list(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let has_ring = self.focus.is_focused(window) && window.last_input_was_keyboard();
        let rows = self.rows.clone();
        let is_empty = rows.is_empty();
        let rows: Vec<AnyElement> = rows
            .into_iter()
            .enumerate()
            .map(|(index, row)| self.render_row(index, row, has_ring, cx))
            .collect();
        let theme = cx.theme();
        let list = v_flex()
            .id("symptoms")
            .role(Role::List)
            .aria_label("Symptoms and tasks")
            .key_context(LIST_CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &SelectNext, _, cx| this.step(1, cx)))
            .on_action(cx.listener(|this, _: &SelectPrevious, _, cx| this.step(-1, cx)))
            .flex_1()
            .min_h_0()
            .child(if is_empty {
                Empty::new()
                    .header(EmptyHeader::new().description(empty_description(
                        "No symptom and no task contains these words",
                    )))
                    .into_any_element()
            } else {
                scroll_area("symptoms-scroll", &self.list_scroll, |area| {
                    area.flex().flex_col().px_2().pb_4().children(rows)
                })
                .into_any_element()
            });
        v_flex()
            .flex_none()
            .w(px(LIST_WIDTH))
            .h_full()
            .border_r_1()
            .border_color(theme.border)
            .child(
                div().p_3().child(
                    Input::new(&self.query)
                        .small()
                        .cleanable(true)
                        .aria_label("What is wrong?")
                        .prefix(quiet_icon(IconName::Search, cx)),
                ),
            )
            .child(list)
    }

    fn render_details(&self, selection: Selection, cx: &mut Context<Self>) -> impl IntoElement {
        let title = div()
            .id("symptom-title")
            .role(Role::Heading)
            .aria_label(selection.title())
            .text_size(TITLE)
            .font_semibold()
            .line_height(relative(1.25))
            .child(selection.title());
        let content = v_flex().max_w(px(DETAILS_WIDTH)).p_6().gap_4().child(title);
        match selection {
            Selection::Symptom(symptom) => content
                .child(paragraph(symptom.advice))
                .child(self.render_remedies(symptom, cx)),
            Selection::Task(task) => content.child(self.render_task(task, cx)),
            Selection::Schedule => {
                content
                    .child(paragraph(PERIODIC_EXPLANATION))
                    .child(
                        v_flex()
                            .gap_4()
                            .children(BACKGROUND_JOBS.iter().enumerate().map(|(index, job)| {
                                v_flex()
                                    .id(("job", index))
                                    .gap_2()
                                    .pt_4()
                                    .border_t_1()
                                    .border_color(cx.theme().border)
                                    .child(heading(job.name))
                                    .child(facts([
                                        ("Work", SharedString::from(job.purpose)),
                                        ("Schedule", job.schedule.into()),
                                    ]))
                            })),
                    )
            }
        }
    }
}

fn items(rows: &[Row]) -> impl Iterator<Item = Selection> {
    rows.iter().filter_map(|row| match row {
        Row::Item(item) => Some(*item),
        Row::Heading(_) | Row::Subheading(_) => None,
    })
}

impl Render for SymptomsPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.is_narrow = is_narrow(window);
        let details = self
            .selection
            .map(|selection| self.render_details(selection, cx).into_any_element());
        div()
            .flex()
            .size_full()
            .child(self.render_list(window, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .children(details.map(|details| {
                        scroll_area("symptom-details", &self.details_scroll, |area| {
                            area.child(details)
                        })
                    })),
            )
    }
}
