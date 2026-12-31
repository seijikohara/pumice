//! Everything that Pumice did, with the way back.

use std::collections::HashSet;

use gpui_kit::{
    AnyElement, App, Context, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, ScrollHandle, SharedString, StatefulInteractiveElement as _,
    Styled as _, Subscription, Window,
    component::{ActiveTheme as _, Sizable as _, StyledExt as _, button::Button, h_flex, v_flex},
    div,
    prelude::FluentBuilder as _,
    px, relative,
};
use pumice_core::{
    Action, AgentStatus, Entry, Level, Outcome, Overview, Place, TrashedItem, format_size, location,
};

use super::settings::values;
use crate::{
    assets::IconName,
    format,
    model::Model,
    theme::{BODY, CAPTION, is_narrow, level_color, text_width},
    ui::{
        dialogs::Confirmation,
        elements::{
            alert, caption, code, commands, disclosure, empty, facts, reading, scroll_area,
        },
    },
};

const LIST_WIDTH: f32 = 920.;
const TIME_WIDTH: f32 = 176.;
const RESULT_WIDTH: f32 = 84.;
const UNDO_WIDTH: f32 = 72.;
/// The highest output without a scroll bar.
const OUTPUT_HEIGHT: f32 = 240.;
/// The widest list of the items of a move.
const ITEMS_WIDTH: f32 = 720.;

pub struct HistoryPage {
    model: Entity<Model>,
    /// The numbers of the entries with visible details.
    open: HashSet<u64>,
    /// Whether the last drawing had no space for all columns.
    is_narrow: bool,
    scroll: ScrollHandle,
    focus: FocusHandle,
    _refresh: Subscription,
}

impl Focusable for HistoryPage {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// Returns what changed, if the title does not say it.
fn summary(entry: &Entry) -> Option<String> {
    match &entry.action {
        Action::Setting { id, before, after } => {
            let label = |value| values::label(id.setting(), value);
            Some(format!(
                "From {} to {}",
                label(before.as_ref()),
                label(after.as_ref())
            ))
        }
        Action::Trash { items } => {
            let size = format_size(items.iter().map(|item| item.size).sum());
            let mut folders = items.iter().map(|item| item.original.parent());
            let folder = folders.next().flatten();
            Some(match folder {
                Some(folder) if folders.all(|other| other == Some(folder)) => {
                    format!("{size} from {}", format::path(folder))
                }
                _ => format!("{size} from several folders"),
            })
        }
        Action::Agent { .. } | Action::Task { .. } | Action::Clean { .. } => None,
    }
}

/// Explains what Undo does.
fn undo_effect(action: &Action) -> Option<String> {
    match action {
        Action::Setting { id, before, .. } => {
            let setting = id.setting();
            let value = values::label(setting, before.as_ref());
            Some(format!("The setting returns to the value {value}."))
        }
        Action::Trash { items } => {
            let mut returning = items.iter().filter(|item| item.can_return());
            Some(match (returning.next(), returning.count()) {
                (Some(item), 0) => return_effect(item),
                (_, others) => format!(
                    "{} move from the Trash to their original folders.",
                    format::count(others + 1, "item")
                ),
            })
        }
        Action::Agent { before, label, .. } => Some(agent_effect(label, *before)),
        Action::Task { .. } | Action::Clean { .. } => None,
    }
}

fn return_effect(item: &TrashedItem) -> String {
    format!(
        "The item moves from the Trash to {}.",
        format::path(&item.original)
    )
}

/// Explains the state that an agent returns to.
fn agent_effect(label: &str, before: AgentStatus) -> String {
    match (before.is_loaded, before.is_enabled) {
        (true, true) => format!("macOS starts {label} again, also at each login."),
        (true, false) => format!("macOS runs {label} only until the end of this session."),
        (false, true) => format!("macOS loads {label} only at the next login."),
        (false, false) => format!("macOS stops {label}, and does not start it again."),
    }
}

/// Explains how the user returns to the state before the operation.
fn way_back(entry: &Entry) -> String {
    match &entry.outcome {
        Outcome::Running => return "Wait for the end of the operation.".to_owned(),
        Outcome::Undone => return "You already undid this operation.".to_owned(),
        Outcome::Failed { .. } => {
            return "Not possible. The operation failed, so Pumice does not know what changed."
                .to_owned();
        }
        Outcome::Done | Outcome::Unknown => {}
    }
    match &entry.action {
        Action::Task { id } => id.task().undo.to_owned(),
        Action::Clean { .. } => {
            "Not possible. The command deleted the data at once, without the Trash.".to_owned()
        }
        action if action.can_undo() => {
            undo_effect(action).map_or_else(String::new, |effect| format!("Select Undo. {effect}"))
        }
        _ => "Search for the items in the Trash, and put them back in the Finder.".to_owned(),
    }
}

/// Returns the result of an operation in one word, and its importance.
fn result(entry: &Entry) -> (&'static str, Option<Level>) {
    match entry.outcome {
        Outcome::Running => ("Running", None),
        Outcome::Unknown => ("Unknown", Some(Level::Attention)),
        Outcome::Done => ("Done", Some(Level::Good)),
        Outcome::Failed { .. } => ("Failed", Some(Level::Problem)),
        Outcome::Undone => ("Undone", None),
    }
}

/// Explains how the user finds out what an interrupted operation changed.
fn check(entry: &Entry) -> Option<String> {
    if entry.outcome != Outcome::Unknown {
        return None;
    }
    match &entry.action {
        Action::Task { id } => Some(id.task().check.to_owned()),
        Action::Clean { location: id } => {
            let title = location(id).map_or(id.as_str(), |location| location.title);
            Some(format!(
                "Measure the disk on the page Disk space. If {title} still has the old size, clean it again."
            ))
        }
        Action::Setting { id, .. } => Some(format!(
            "Look at the value of \u{201c}{}\u{201d} on the page Hidden settings.",
            id.setting().title
        )),
        Action::Agent { label, .. } => Some(format!(
            "Look at the state of {label} on the page Startup items."
        )),
        Action::Trash { .. } => None,
    }
}

/// Returns the place of an item in a few words.
fn place(item: &TrashedItem) -> &'static str {
    match item.place {
        Place::Planned => "Waiting",
        Place::Trash { .. } => "In the Trash",
        Place::Original => "Returned",
        Place::Unknown => "Not found",
    }
}

/// Explains the parts of the history that Pumice cannot show.
fn damage(history: &Overview) -> Vec<String> {
    let mut texts = Vec::new();
    if history.unreadable > 0 {
        texts.push(format!(
            "Pumice cannot read {} of the history. The file keeps them. An update of Pumice can solve this.",
            format::count(history.unreadable, "part")
        ));
    }
    if !history.damaged_files.is_empty() {
        texts.push(format!(
            "Pumice found a damaged history, and started a new one. The old entries and the earlier values of the settings stay in {}.",
            format::count(history.damaged_files.len(), "file")
        ));
    }
    texts
}

impl HistoryPage {
    pub fn new(model: Entity<Model>, cx: &mut Context<Self>) -> Self {
        Self {
            _refresh: cx.observe(&model, |_, _, cx| cx.notify()),
            model,
            open: HashSet::new(),
            is_narrow: false,
            scroll: ScrollHandle::new(),
            focus: cx.focus_handle(),
        }
    }

    /// Shows or hides the details of an entry.
    pub fn toggle(&mut self, id: u64, cx: &mut Context<Self>) {
        if !self.open.remove(&id) {
            self.open.insert(id);
        }
        cx.notify();
    }

    /// Asks before Pumice returns to the state before an operation. `item` selects one
    /// item of a move to the Trash.
    fn confirm_undo(
        &self,
        entry: &Entry,
        item: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let commands = match &entry.action {
            Action::Setting { id, before, .. } => {
                vec![values::command(id.setting(), before.as_ref())]
            }
            _ => Vec::new(),
        };
        let (model, entry) = (self.model.clone(), entry.clone());
        let confirmation = match (&entry.action, item) {
            (Action::Trash { items }, Some(index)) => {
                let name = format::name(&items[index].original);
                Confirmation::new(format!("Put {name} back?"), "Put back")
                    .fact("Changes", return_effect(&items[index]))
            }
            _ => Confirmation::new(format!("Undo \u{201c}{}\u{201d}?", entry.title), "Undo")
                .fact("Changes", undo_effect(&entry.action).unwrap_or_default()),
        };
        confirmation.commands(commands).open(
            move |cx| model.update(cx, |model, cx| model.undo(&entry, item, cx)),
            window,
            cx,
        );
    }

    fn render_entry(&self, entry: &Entry, cx: &mut Context<Self>) -> AnyElement {
        let id = entry.id;
        let is_open = self.open.contains(&id);
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let (result, level) = result(entry);
        let color = level.map_or(muted, |level| level_color(level, cx));
        // The details contain the summary, too.
        let summary = summary(entry).filter(|_| !self.is_narrow);
        let title_share = if summary.is_some() { 0.6 } else { 1. };
        let time = format::date_time(entry.performed_at);
        let undo = entry.can_undo().then(|| {
            let undone = entry.clone();
            Button::new(("undo", id))
                .outline()
                .small()
                .label("Undo")
                .accessibility_label(format!("Undo {}", entry.title))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.confirm_undo(&undone, None, window, cx);
                }))
        });
        v_flex()
            .border_t_1()
            .border_color(theme.border)
            .child(
                h_flex()
                    .py_1()
                    .gap_2()
                    .child(
                        disclosure(("entry", id), is_open, cx)
                            .aria_label(format!("{}, {result}, {time}", entry.title))
                            .flex_1()
                            .min_w_0()
                            .min_h_9()
                            .child(
                                h_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap_3()
                                    .child(
                                        div()
                                            .flex_none()
                                            .max_w(relative(title_share))
                                            .truncate()
                                            .font_medium()
                                            .child(entry.title.clone()),
                                    )
                                    .children(summary.map(|text| {
                                        caption(text, cx).flex_1().min_w_0().truncate()
                                    })),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .w(text_width(RESULT_WIDTH))
                                    .text_color(color)
                                    .child(result),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .w(text_width(TIME_WIDTH))
                                    .text_right()
                                    .text_color(muted)
                                    .child(time),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| this.toggle(id, cx))),
                    )
                    .child(
                        h_flex()
                            .flex_none()
                            .w(text_width(UNDO_WIDTH))
                            .justify_end()
                            .children(undo),
                    ),
            )
            .when(is_open, |this| {
                let items = match &entry.action {
                    // The other rows describe a single item.
                    Action::Trash { items } if items.len() > 1 => {
                        Some(self.render_items(entry, items, cx))
                    }
                    _ => None,
                };
                this.child(details(entry, items, cx))
            })
            .into_any_element()
    }

    /// Shows the items of a move, each with its own way back.
    fn render_items(
        &self,
        entry: &Entry,
        items: &[TrashedItem],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let rows = items.iter().enumerate().map(|(index, item)| {
            let name = format::name(&item.original);
            let button = (entry.can_undo() && item.can_return()).then(|| {
                let entry = entry.clone();
                Button::new(SharedString::from(format!("undo-{}-{index}", entry.id)))
                    .outline()
                    .xsmall()
                    .label("Put back")
                    .accessibility_label(format!("Put {name} back"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.confirm_undo(&entry, Some(index), window, cx);
                    }))
            });
            let place = button.is_none().then(|| caption(place(item), cx));
            h_flex()
                .gap_3()
                .min_h_7()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(format::path(&item.original)),
                )
                .child(
                    div()
                        .flex_none()
                        .text_color(muted)
                        .child(format_size(item.size)),
                )
                .child(
                    h_flex()
                        .flex_none()
                        .w(text_width(UNDO_WIDTH))
                        .justify_end()
                        .children(button)
                        .children(place),
                )
        });
        v_flex()
            .id(("items", entry.id))
            .max_w(text_width(ITEMS_WIDTH))
            .max_h(px(OUTPUT_HEIGHT))
            .overflow_y_scroll()
            .children(rows)
            .into_any_element()
    }
}

/// Explains why the history contains no result. The app can have ended before the
/// operation, or it could not write the result of a complete operation.
fn unknown_result(action: &Action) -> &'static str {
    match action {
        Action::Trash { .. } => "Pumice did not find each item after the move.",
        Action::Task { .. } | Action::Clean { .. } => {
            "Pumice did not record the result. The command can be complete, also if Pumice ended before it."
        }
        Action::Setting { .. } | Action::Agent { .. } => {
            "Pumice did not record the result. The change can be complete."
        }
    }
}

/// Shows the way back, the items, the commands, and the output.
fn details(entry: &Entry, items: Option<AnyElement>, cx: &App) -> impl IntoElement + use<> {
    let mut lines = vec![("To return", SharedString::from(way_back(entry)))];
    if let Some(failure) = entry.failure() {
        lines.insert(0, ("Reason", failure.to_owned().into()));
    }
    if entry.outcome == Outcome::Unknown {
        lines.insert(0, ("Reason", unknown_result(&entry.action).into()));
    }
    if let Some(check) = check(entry) {
        lines.insert(1, ("To check", check.into()));
    }
    if let Some(summary) = summary(entry) {
        lines.insert(0, ("Change", summary.into()));
    }
    if let Action::Trash { items } = &entry.action
        && let [
            TrashedItem {
                place: Place::Trash { path },
                ..
            },
        ] = &items[..]
    {
        lines.push(("In the Trash", format::path(path).into()));
    }
    let theme = cx.theme();
    let commands = (!entry.commands.is_empty()).then(|| {
        let id = SharedString::from(format!("copy-commands-{}", entry.id));
        v_flex()
            .gap_1p5()
            .child(caption("Commands", cx))
            .child(commands(id, &entry.commands, cx))
    });
    let output = entry.output.trim_end();
    let output = (!output.is_empty()).then(|| {
        v_flex().gap_1p5().child(caption("Output", cx)).child(
            div()
                .id(("output", entry.id))
                .max_h(px(OUTPUT_HEIGHT))
                .overflow_y_scroll()
                .px_3()
                .py_2()
                .rounded(theme.radius)
                .border_1()
                .border_color(theme.border)
                .text_size(CAPTION)
                .line_height(relative(1.5))
                .children(output.lines().map(|line| code(line.to_owned(), cx))),
        )
    });
    v_flex()
        .pl_6()
        .pt_1()
        .pb_4()
        .gap_3()
        .child(facts(lines, cx))
        .children(items)
        .children(commands)
        .children(output)
}

impl Render for HistoryPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.is_narrow = is_narrow(window);
        let page = div().size_full().track_focus(&self.focus);
        let reading_of_history = self.model.read(cx).history();
        let Some(history) = reading_of_history.value().cloned() else {
            return page.child(match reading_of_history.failure() {
                Some(failure) => empty(
                    IconName::RotateCcwClock,
                    "Pumice cannot read the history",
                    failure.clone(),
                )
                .into_any_element(),
                None => reading("Reading the history…", cx).into_any_element(),
            });
        };
        let damage: Vec<AnyElement> = damage(&history)
            .into_iter()
            .enumerate()
            .map(|(index, text)| {
                let level = Level::Attention;
                alert(("damage", index), IconName::TriangleAlert, level, text, cx)
                    .into_any_element()
            })
            .collect();
        let file = history.damaged_files.last().cloned().map(|file| {
            Button::new("reveal-damaged-history")
                .outline()
                .small()
                .icon(IconName::FolderOpen)
                .label("Show the file in the Finder")
                .on_click(move |_, _, cx| cx.reveal_path(&file))
        });
        let notices = (!damage.is_empty()).then(|| {
            v_flex()
                .flex_none()
                .items_start()
                .gap_2()
                .pb_4()
                .children(damage)
                .children(file)
        });
        if history.entries.is_empty() {
            let explanation = empty(
                IconName::RotateCcwClock,
                "No operations yet",
                "Pumice lists each change here, with its command, its result, and the way back.",
            );
            return page.child(
                v_flex()
                    .size_full()
                    .children(notices.map(|notices| notices.p_6()))
                    .child(div().flex_1().min_h_0().child(explanation)),
            );
        }
        let entries: Vec<AnyElement> = history
            .entries
            .iter()
            .map(|entry| self.render_entry(entry, cx))
            .collect();
        let border = cx.theme().border;
        page.child(scroll_area("history", &self.scroll, |area| {
            area.child(
                v_flex()
                    .max_w(px(LIST_WIDTH + 48.))
                    .p_6()
                    .text_size(BODY)
                    .children(notices)
                    .children(entries)
                    .child(div().border_t_1().border_color(border)),
            )
        }))
    }
}

#[cfg(test)]
mod tests {
    use pumice_core::{SettingId, TaskId, Value};

    use super::*;

    fn entry(action: Action) -> Entry {
        Entry {
            id: 1,
            performed_at: 0,
            title: String::new(),
            commands: Vec::new(),
            action,
            output: String::new(),
            outcome: Outcome::Done,
        }
    }

    fn item(original: &str, place: Place) -> TrashedItem {
        TrashedItem {
            original: original.into(),
            file_id: 1,
            size: 1_000_000,
            place,
        }
    }

    fn in_trash() -> Place {
        Place::Trash {
            path: "/Users/mina/.Trash/a".into(),
        }
    }

    #[test]
    fn a_change_names_both_values() {
        let entry = entry(Action::Setting {
            id: SettingId::ScreenshotFormat,
            before: None,
            after: Some(Value::Text("jpg".into())),
        });
        assert_eq!(summary(&entry).unwrap(), "From PNG to JPEG");
        assert_eq!(
            way_back(&entry),
            "Select Undo. The setting returns to the value PNG."
        );
    }

    #[test]
    fn an_entry_without_undo_has_a_reason() {
        let task = entry(Action::Task {
            id: TaskId::RestartDock,
        });
        assert!(!way_back(&task).is_empty());
        let clean = entry(Action::Clean {
            location: "go-build".into(),
        });
        assert!(way_back(&clean).starts_with("Not possible"));
        let undone = Entry {
            outcome: Outcome::Undone,
            ..clean
        };
        assert!(way_back(&undone).contains("already"));
    }

    #[test]
    fn an_interrupted_operation_has_a_check() {
        for (action, expected) in [
            (
                Action::Task {
                    id: TaskId::RestartDock,
                },
                "Look at the Dock.",
            ),
            (
                Action::Clean {
                    location: "go-build".into(),
                },
                "Go build cache",
            ),
            (
                Action::Setting {
                    id: SettingId::ScreenshotFormat,
                    before: None,
                    after: None,
                },
                "Hidden settings",
            ),
            (
                Action::Agent {
                    label: "com.example.sync".into(),
                    file: "/Users/mina/Library/LaunchAgents/sync.plist".into(),
                    before: AgentStatus {
                        is_enabled: true,
                        is_loaded: true,
                    },
                    is_on: false,
                },
                "com.example.sync",
            ),
        ] {
            let done = entry(action);
            assert_eq!(check(&done), None);
            let interrupted = Entry {
                outcome: Outcome::Unknown,
                ..done
            };
            // The operation can also be complete without a record of its result.
            assert_eq!(result(&interrupted).0, "Unknown");
            let reason = unknown_result(&interrupted.action);
            assert!(reason.starts_with("Pumice did not record the result."));
            assert!(reason.contains("can be complete"), "{reason}");
            let text = check(&interrupted).unwrap();
            assert!(text.contains(expected), "{text}");
        }
        // Pumice looked for the items itself.
        let lost = Entry {
            outcome: Outcome::Unknown,
            ..entry(Action::Trash {
                items: vec![item("/a/one", Place::Unknown)],
            })
        };
        assert_eq!(result(&lost).0, "Unknown");
        assert_eq!(check(&lost), None);
    }

    #[test]
    fn a_move_counts_only_the_items_in_the_trash() {
        let two = entry(Action::Trash {
            items: vec![
                item("/a/one", in_trash()),
                item("/a/two", in_trash()),
                item("/a/three", Place::Original),
            ],
        });
        assert_eq!(summary(&two).unwrap(), "3.0 MB from /a");
        assert!(way_back(&two).contains("2 items move"));
        let one = entry(Action::Trash {
            items: vec![item("/a/one", in_trash()), item("/b/two", Place::Original)],
        });
        assert_eq!(summary(&one).unwrap(), "2.0 MB from several folders");
        assert!(way_back(&one).ends_with("The item moves from the Trash to /a/one."));
        let lost = entry(Action::Trash {
            items: vec![item("/a/one", Place::Unknown)],
        });
        assert!(way_back(&lost).contains("in the Finder"));
    }

    #[test]
    fn an_undone_agent_returns_to_the_exact_state() {
        let before = |is_enabled, is_loaded| AgentStatus {
            is_enabled,
            is_loaded,
        };
        assert!(agent_effect("sync", before(true, true)).contains("again, also at each login"));
        assert!(agent_effect("sync", before(true, false)).contains("only at the next login"));
        assert!(agent_effect("sync", before(false, false)).contains("does not start it"));
    }

    #[test]
    fn a_damaged_history_is_visible() {
        assert!(damage(&Overview::default()).is_empty());
        let texts = damage(&Overview {
            unreadable: 1,
            damaged_files: vec!["/history-damaged-1.json".into()],
            ..Overview::default()
        });
        assert!(texts[0].starts_with("Pumice cannot read 1 part of the history."));
        assert!(texts[1].ends_with("stay in 1 file."));
    }
}
