//! The list of the measured locations and their items.

use gpui_kit::{
    AnyElement, App, Context, Div, ElementId, InteractiveElement as _, IntoElement,
    ParentElement as _, Role, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _,
    component::{
        ActiveTheme as _, Disableable as _, Icon, Sizable as _, StyledExt as _,
        button::{Button, ButtonVariants as _},
        checkbox::Checkbox,
        collapsible::Collapsible,
        h_flex, v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    px, text,
};
use pumice_core::{Access, Group, Level, Location, Recovery, Removal, format_size};
use pumice_macos::{Item, LocationReport, LocationState, Usage};

use super::{DiskPage, PERMISSIONS, access_button, trash_folder};
use crate::{
    assets::IconName,
    format,
    model::{Job, Run, RunState, Share},
    theme::{BODY, CAPTION, level_color, text_width},
    ui::{
        dialogs::Confirmation,
        elements::{
            Described as _, alert, banner, caption, code_lines, commands, disclosure, heading,
            icon_button, paragraph, scroll_area,
        },
    },
};

const GROUPS: [(Group, &str); 3] = [
    (Group::Developer, "Developer caches"),
    (Group::Logs, "Logs and reports"),
    (Group::Personal, "Your files"),
];
/// The number of items that a location shows at first.
const ITEM_STEP: usize = 50;
const RECOVERY_WIDTH: f32 = 112.;
const COUNT_WIDTH: f32 = 56.;
const USED_WIDTH: f32 = 96.;
const SIZE_WIDTH: f32 = 80.;
/// The names of the columns. VoiceOver also reads the names before the values.
const COUNT: &str = "Items";
const USED: &str = "Last used";
const SIZE: &str = "Size";
/// The space before the names of the items.
const ITEM_INDENT: f32 = 26.;

/// Returns whether the list has something to say about a location.
fn is_visible(report: &LocationReport) -> bool {
    match report.state {
        LocationState::Missing => false,
        LocationState::Complete => !report.items.is_empty(),
        LocationState::Denied | LocationState::Linked | LocationState::Failed(_) => true,
    }
}

/// Shows the values at the right of a row. A narrow window shows only the number
/// of items and the size. The details explain what a removal means.
fn columns(
    is_narrow: bool,
    recovery: impl IntoElement,
    count: impl IntoElement,
    used: impl IntoElement,
    size: impl IntoElement,
) -> Div {
    let column = |width: f32, value: AnyElement| {
        let column = div().flex_none().w(text_width(width));
        column.text_right().child(value)
    };
    let recovery = div()
        .flex_none()
        .w(text_width(RECOVERY_WIDTH))
        .child(recovery);
    h_flex()
        .flex_none()
        .gap_4()
        .children((!is_narrow).then_some(recovery))
        .child(column(COUNT_WIDTH, count.into_any_element()))
        .children((!is_narrow).then(|| column(USED_WIDTH, used.into_any_element())))
        .child(column(SIZE_WIDTH, size.into_any_element()))
}

/// Returns a value with the name of its column, or nothing for an empty value.
fn named(column: &str, value: &str) -> Option<String> {
    (!value.is_empty()).then(|| format!("{column}: {value}"))
}

/// Shows a value that VoiceOver reads with the name of its column.
fn cell(column: &'static str, value: String) -> Stateful<Div> {
    div()
        .id(column)
        .when_some(named(column, &value), |this, text| {
            this.role(Role::Label).aria_value(text)
        })
        .child(value)
}

fn last_used(usage: &Usage) -> String {
    usage.last_used.map_or_else(String::new, |time| {
        format::age(format::seconds(time), format::now())
    })
}

impl DiskPage {
    /// Opens a location, and moves the list to it.
    pub fn reveal(&mut self, id: &'static str, cx: &mut Context<Self>) {
        self.open.insert(id);
        if let Some(position) = self.positions.get(id) {
            self.scroll.scroll_to_item(*position);
        }
        cx.notify();
    }

    /// Shows the locations in groups. A location opens in its place.
    ///
    /// The component `DataTable` gives all rows one height, and has no place for the
    /// name of a group.
    pub(super) fn render_list(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let model = self.model.clone();
        let reports = model.read(cx).disk().reports().to_vec();
        let mut rows: Vec<AnyElement> = Vec::new();
        rows.extend(self.render_messages(cx));
        rows.push(render_header(self.is_narrow, cx).into_any_element());
        self.positions.clear();
        for (index, (group, title)) in GROUPS.into_iter().enumerate() {
            let size = model.read(cx).disk().group_total(group);
            let mut group: Vec<&LocationReport> = reports
                .iter()
                .filter(|report| report.location.group == group && is_visible(report))
                .collect();
            group.sort_by_key(|report| std::cmp::Reverse(report.usage.size));
            if group.is_empty() {
                continue;
            }
            rows.push(
                h_flex()
                    .id(("group", index))
                    .pt_5()
                    .pb_1()
                    .child(heading(title).flex_1())
                    .child(caption(format_size(size), cx))
                    .into_any_element(),
            );
            for report in group {
                self.positions.insert(report.location.id, rows.len());
                rows.push(self.render_location(report, cx));
            }
        }
        rows.push(self.render_rest(&reports, cx));
        rows.push(self.render_search(cx).into_any_element());
        scroll_area("disk-list", &self.scroll, |area| {
            area.flex().flex_col().pr_6().py_6().children(rows)
        })
    }

    /// Shows the result of the last move, and the reason of a failure.
    fn render_messages(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let disk = self.model.read(cx).disk();
        let mut messages = Vec::new();
        if let Some(failure) = disk.failure() {
            messages.push(
                alert(
                    "measurement-failure",
                    IconName::CircleAlert,
                    Level::Problem,
                    failure.clone(),
                    cx,
                )
                .mb_4()
                .into_any_element(),
            );
        }
        let Some(moved) = disk.moved().cloned() else {
            return messages;
        };
        for (index, failure) in moved.failures.iter().enumerate() {
            messages.push(
                alert(
                    ("move-failure", index),
                    IconName::CircleAlert,
                    Level::Problem,
                    failure.clone(),
                    cx,
                )
                .mb_2()
                .into_any_element(),
            );
        }
        if moved.count == 0 {
            return messages;
        }
        let shares_space = moved.freed < moved.size;
        let space = if shares_space {
            format!(
                "{} become free after you empty the Trash. Other files use the rest of the blocks, for example the copies that APFS stores only once.",
                format_size(moved.freed)
            )
        } else {
            "The free space grows after you empty the Trash.".to_owned()
        };
        let text = format!(
            "{} with {} moved to the Trash. {space}",
            format::count(moved.count, "item"),
            format_size(moved.size)
        );
        let content = h_flex()
            .items_start()
            .gap_3()
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_2()
                    .child(text!(text))
                    .child(
                        h_flex().pb_1().child(
                            Button::new("open-trash")
                                .outline()
                                .small()
                                .label("Open the Trash")
                                .on_click(|_, _, cx| cx.open_with_system(&trash_folder())),
                        ),
                    ),
            )
            .child(
                icon_button("hide-message", IconName::X, "Hide the message").on_click(cx.listener(
                    |this, _, _, cx| {
                        this.model.update(cx, |model, cx| model.forget_move(cx));
                    },
                )),
            );
        messages.push(
            banner(
                IconName::CircleCheck,
                level_color(Level::Good, cx),
                content,
                cx,
            )
            .mb_4()
            .into_any_element(),
        );
        messages
    }

    fn render_location(&self, report: &LocationReport, cx: &mut Context<Self>) -> AnyElement {
        let location = report.location;
        let id = location.id;
        let is_open = self.open.contains(id);
        let disk = self.model.read(cx).disk();
        let share = disk.share(report);
        let is_locked = disk.activity().is_some();
        let theme = cx.theme();
        let (muted, border) = (theme.muted_foreground, theme.border);
        let has_items = report.state == LocationState::Complete;
        let attention = level_color(Level::Attention, cx);
        let (recovery, color) = match (&report.state, location.recovery) {
            (LocationState::Complete, Recovery::Automatic) => ("Comes back", muted),
            (LocationState::Complete, Recovery::Partial) => ("Partly returns", attention),
            (LocationState::Complete, Recovery::Never) => ("Never returns", attention),
            (LocationState::Denied, _) => ("Not readable", attention),
            _ => ("Not measured", muted),
        };
        let checkbox = (location.removal == Removal::Trash && has_items).then(|| {
            let items = report.items.clone();
            Checkbox::new(SharedString::from(format!("select-{id}")))
                .checked(share == Share::All)
                .indeterminate(share == Share::Some)
                .disabled(is_locked)
                .accessibility_label(format!("Select {}", location.title))
                .on_change(cx.listener(move |this, _: &bool, _, cx| {
                    let items = items.clone();
                    this.model.update(cx, |model, cx| {
                        model.select_items(&items, share != Share::All, cx);
                    });
                }))
        });
        let (count, used, size) = if has_items {
            (
                format::digits(report.items.len()),
                last_used(&report.usage),
                format_size(report.usage.size),
            )
        } else {
            Default::default()
        };
        let count_text = named(COUNT, &count);
        let description: Vec<String> = if self.is_narrow {
            count_text.into_iter().collect()
        } else {
            let texts = [Some(recovery.to_owned()), count_text, named(USED, &used)];
            texts.into_iter().flatten().collect()
        };
        let recovery = div().text_color(color).child(recovery);
        let values = columns(self.is_narrow, recovery, count, used, size);
        let title = h_flex()
            .flex_1()
            .min_w_0()
            .gap_2()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_medium()
                    .child(location.title),
            )
            .child(values);
        let label = match has_items {
            true => format!("{}, {}", location.title, format_size(report.usage.size)),
            // The row shows no size.
            false => location.title.to_owned(),
        };
        let row = h_flex()
            .h_9()
            .gap_1()
            .border_t_1()
            .border_color(border)
            .child(div().flex_none().w_6().children(checkbox))
            .child(
                disclosure(
                    SharedString::from(format!("open-{id}")),
                    is_open,
                    label,
                    title,
                    cx,
                )
                .flex_1()
                .min_w_0()
                .min_h_8()
                .pr_0()
                .when(!description.is_empty(), |this| {
                    this.accessibility_description(description.join(", "))
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !this.open.remove(id) {
                        this.open.insert(id);
                    }
                    cx.notify();
                })),
            );
        Collapsible::new()
            .open(is_open)
            .child(row)
            .when(is_open, |this| {
                this.content(self.render_open_location(report, cx))
            })
            .into_any_element()
    }

    fn render_open_location(
        &self,
        report: &LocationReport,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let location = report.location;
        let explanation = match &report.state {
            LocationState::Denied => {
                "macOS does not let Pumice read this folder. Give Full Disk Access to Pumice, then measure again."
                    .to_owned()
            }
            LocationState::Linked => {
                "The folder is a link to another place. Pumice does not touch the other place."
                    .to_owned()
            }
            LocationState::Failed(reason) => format!("Pumice cannot read the folder. {reason}"),
            LocationState::Complete | LocationState::Missing => location.effect.to_owned(),
        };
        let content = v_flex()
            .id((ElementId::from(location.id), "details"))
            .pl(px(24. + ITEM_INDENT))
            .pb_4()
            .gap_3()
            .child(paragraph(explanation));
        if report.state == LocationState::Denied {
            return content.child(h_flex().child(access_button("full-disk-access")));
        }
        if report.state != LocationState::Complete {
            return content;
        }
        let content = match location.removal {
            Removal::Trash => content,
            Removal::ShowOnly(text) => content.child(paragraph(text)),
            Removal::Command(command) => {
                content.child(self.render_command(location, command.display(), cx))
            }
        };
        content.child(self.render_items(report, cx))
    }

    /// Shows the command of a tool that removes the data of a location.
    fn render_command(
        &self,
        location: &'static Location,
        command: String,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let model = self.model.read(cx);
        let job = Job::Clean(location.id);
        let run = model.run(job);
        let is_running = run.is_some_and(Run::is_running);
        let lines: Vec<SharedString> = run.map_or_else(Vec::new, |run| {
            run.lines.iter().rev().take(6).cloned().collect()
        });
        let failure = run.and_then(|run| match &run.state {
            RunState::Failed(reason) => Some(reason.clone()),
            _ => None,
        });
        let is_locked = model.disk().activity().is_some();
        let lines_of_dialog = vec![command.clone()];
        let button = Button::new(SharedString::from(format!("clean-{}", location.id)))
            .outline()
            .small()
            .icon(IconName::Play)
            .label("Clean with this command…")
            .loading(is_running)
            .disabled(is_locked)
            .on_click(cx.listener(move |this, _, window, cx| {
                let model = this.model.clone();
                Confirmation::new(format!("Clean {}?", location.title), "Clean")
                    .fact("Changes", location.effect)
                    .fact(
                        "To return",
                        "Not possible. The command deletes the data at once, and the Trash does not receive it.",
                    )
                    .commands(lines_of_dialog.clone())
                    .dangerous()
                    .open(
                        move |cx| model.update(cx, |model, cx| model.start(job, cx)),
                        window,
                        cx,
                    );
            }));
        let stop = is_running.then(|| {
            Button::new("stop-clean")
                .outline()
                .small()
                .icon(IconName::Square)
                .label("Stop")
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.model.update(cx, |model, cx| model.stop(job, cx));
                }))
        });
        v_flex()
            .gap_2()
            .child(paragraph(
                "The tool itself removes this data, because it knows which files it still needs.",
            ))
            .child(commands("copy-clean", &[command], cx))
            .child(h_flex().gap_3().child(button).children(stop))
            .children((!lines.is_empty()).then(|| {
                let lines = code_lines(lines.iter().rev().cloned(), cx);
                v_flex()
                    .text_size(CAPTION)
                    .children(lines.map(|line| line.truncate()))
            }))
            .children(failure.map(|failure| {
                alert(
                    "clean-failure",
                    IconName::CircleAlert,
                    Level::Problem,
                    failure,
                    cx,
                )
            }))
    }

    fn render_items(
        &self,
        report: &LocationReport,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let id = report.location.id;
        let limit = self.limits.get(id).copied().unwrap_or(ITEM_STEP);
        let rest = report.items.len().saturating_sub(limit);
        let rows: Vec<AnyElement> = report
            .items
            .iter()
            .take(limit)
            .enumerate()
            .map(|(index, item)| self.render_item(index, item, cx))
            .collect();
        v_flex().children(rows).when(rest > 0, |this| {
            let more = rest.min(ITEM_STEP);
            this.child(
                h_flex().pt_2().child(
                    Button::new(SharedString::from(format!("more-{id}")))
                        .ghost()
                        .small()
                        .label(format!(
                            "Show {} more of {}",
                            format::digits(more),
                            format::digits(report.items.len())
                        ))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.limits.insert(id, limit + ITEM_STEP);
                            cx.notify();
                        })),
                ),
            )
        })
    }

    fn render_item(&self, index: usize, item: &Item, cx: &mut Context<Self>) -> AnyElement {
        let disk = self.model.read(cx).disk();
        let is_locked = disk.activity().is_some();
        let is_selected = disk.is_selected(item);
        let usage = item.usage();
        let path = format::path(item.path());
        // The searched items come from many folders, so their folder matters.
        let has_folder = item.location().path.is_empty();
        let folder = item
            .path()
            .parent()
            .map(format::path)
            .filter(|_| has_folder);
        let place = match (folder, item.owner()) {
            (Some(folder), Some(owner)) => Some(format!("Belongs to {owner}, in {folder}")),
            (folder, _) => folder,
        };
        let name = if item.location().id == "cargo-targets" {
            item.path()
                .parent()
                .map_or_else(|| path.clone(), format::name)
        } else {
            format::name(item.path())
        };
        let checkbox = item.can_trash().then(|| {
            let item = item.clone();
            Checkbox::new(SharedString::from(format!(
                "item-{}",
                item.path().display()
            )))
            .checked(is_selected)
            .disabled(is_locked)
            .accessibility_label(format!("Select {name}"))
            .on_change(cx.listener(move |this, is_on: &bool, _, cx| {
                let (item, is_on) = (item.clone(), *is_on);
                this.model
                    .update(cx, |model, cx| model.select_items(&[item], is_on, cx));
            }))
        });
        // The user can only remove the file in another app, and needs its place.
        let reveal = item.owner().map(|_| {
            let file = item.path().to_owned();
            icon_button(
                (
                    SharedString::from(format!("reveal-{}", item.location().id)),
                    index,
                ),
                IconName::FolderOpen,
                // The row has not enough space for a long path.
                format!("Show {path} in the Finder"),
            )
            .xsmall()
            .flex_none()
            .on_click(move |_, _, cx| cx.reveal_path(&file))
        });
        // Most items have several files. One file is not interesting.
        let files = if usage.files > 1 {
            format::digits(usage.files as usize)
        } else {
            String::new()
        };
        let muted = cx.theme().muted_foreground;
        h_flex()
            .id((SharedString::from(item.location().id), index))
            .h_7()
            .gap_2()
            .text_size(BODY)
            .children(checkbox)
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_2()
                    .child(div().flex_none().max_w_3_5().truncate().child(text!(name)))
                    .children(place.map(|place| caption(place, cx).min_w_0().truncate()))
                    .children(reveal),
            )
            .child(
                columns(
                    self.is_narrow,
                    div(),
                    cell(COUNT, files),
                    cell(USED, last_used(&usage)),
                    cell(SIZE, format_size(usage.size)),
                )
                .text_color(muted),
            )
            .into_any_element()
    }

    /// Shows the locations without a size, and why they have none.
    fn render_rest(&self, reports: &[LocationReport], cx: &mut Context<Self>) -> AnyElement {
        let disk = self.model.read(cx).disk();
        let is_scanning = disk.activity().is_some();
        let hidden = reports.iter().filter(|report| !is_visible(report)).count();
        let protected: Vec<&'static Location> = disk.protected().collect();
        let theme = cx.theme();
        let (muted, border) = (theme.muted_foreground, theme.border);
        let row = |location: &'static Location| {
            h_flex()
                .id((ElementId::from(location.id), "row"))
                .h_9()
                .gap_2()
                .border_t_1()
                .border_color(border)
                .text_size(BODY)
                .child(
                    div()
                        .flex_none()
                        .w_6()
                        .child(Icon::new(IconName::Lock).xsmall().text_color(muted)),
                )
                .child(div().child(text!(location.title)))
                .child(caption(format!("~/{}", location.path), cx).truncate())
                .child(div().flex_1())
                .child(
                    Button::new(SharedString::from(format!("measure-{}", location.id)))
                        .outline()
                        .small()
                        .label("Measure")
                        .accessibility_label(format!("Measure {}", location.title))
                        .disabled(is_scanning)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.model
                                .update(cx, |model, cx| model.measure(vec![location], cx));
                        })),
                )
        };
        let groups: Vec<_> = PERMISSIONS
            .into_iter()
            .filter_map(|(access, text)| {
                let rows = protected
                    .iter()
                    .filter(|location| location.access == access);
                let rows: Vec<_> = rows.map(|location| row(location)).collect();
                let is_closed = access == Access::FullDisk;
                (!rows.is_empty()).then(|| {
                    v_flex()
                        .id(text)
                        .pt_2()
                        .child(caption(text, cx).pb_2())
                        .children(rows)
                        .when(is_closed, |this| {
                            let button = access_button("give-full-disk-access");
                            this.child(h_flex().pt_1().child(button))
                        })
                })
            })
            .collect();
        v_flex()
            .when(hidden > 0 && !is_scanning, |this| {
                this.child(
                    caption(
                        format!(
                            "{} without content or without their tool on this Mac",
                            format::count(hidden, "more folder")
                        ),
                        cx,
                    )
                    .pt_3(),
                )
            })
            .when(!groups.is_empty(), |this| {
                this.child(heading("Protected folders").pt_6())
                    .children(groups)
            })
            .into_any_element()
    }
}

/// Shows the names of the columns.
fn render_header(is_narrow: bool, cx: &App) -> impl IntoElement + use<> {
    h_flex()
        .text_size(CAPTION)
        .text_color(cx.theme().muted_foreground)
        .child(div().flex_1().child(text!("Folder")))
        .child(columns(
            is_narrow,
            text!("After a removal"),
            text!(COUNT),
            text!(USED),
            text!(SIZE),
        ))
}
