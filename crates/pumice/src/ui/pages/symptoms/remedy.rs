//! The steps that help with a symptom.

use gpui_kit::{
    AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, StyleRefinement, Styled as _,
    component::{
        ActiveTheme as _, Disableable as _, Icon, Sizable as _, StyledExt as _,
        accordion::Accordion,
        button::{Button, ButtonVariants as _},
        h_flex,
        spinner::Spinner,
        tag::TagVariant,
        v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    px, text,
};
use pumice_core::{Afterwards, Impact, Level, Remedy, Symptom, Task};
use pumice_macos::{AppReport, DamagedPreferences};

use super::{Answer, SymptomsPage, impact_label};
use crate::{
    assets::IconName,
    format,
    model::{Destination, Job, Page, Run, RunState},
    theme::{BODY, CAPTION, level_color},
    ui::{
        dialogs::Confirmation,
        elements::{
            administrator_note, alert, badge, caption, code_lines, commands, facts, open_state,
            paragraph, sources,
        },
    },
};

const OUTPUT_HEIGHT: f32 = 200.;
const NUMBER_SIZE: f32 = 22.;
/// The space before the content of a step, which starts below the name of the step.
const STEP_INDENT: f32 = 42.;

/// The name of a remedy, and what it does to the Mac.
fn describe(remedy: Remedy) -> (&'static str, Impact) {
    match remedy {
        Remedy::Task(id) => (id.task().title, id.task().impact),
        Remedy::CheckApp => ("Check the app", Impact::ReadsOnly),
        Remedy::CheckPreferences => ("Search for damaged preferences files", Impact::ReadsOnly),
        Remedy::DiskSpace => ("Find what uses the disk space", Impact::ReadsOnly),
        Remedy::StartupItems => ("Look at the startup items", Impact::ReadsOnly),
        Remedy::Health => ("Look at the health of the Mac", Impact::ReadsOnly),
    }
}

impl SymptomsPage {
    /// Shows the remedies in the order in which the user should try them.
    pub(super) fn render_remedies(
        &self,
        symptom: &'static Symptom,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let steps = Accordion::new("remedies")
            .h_auto()
            .on_toggle_click(cx.listener(|this, open: &[usize], _, cx| {
                this.open = open.first().copied();
                this.answer = None;
                cx.notify();
            }));
        let remedies = symptom.remedies.iter().enumerate();
        remedies.fold(steps, |steps, (index, &remedy)| {
            let next = symptom.remedies.get(index + 1);
            let content = self.render_remedy(remedy, next, index, cx);
            let is_open = self.open == Some(index);
            let title = self.render_title(index, remedy, is_open, cx);
            let (name, impact) = describe(remedy);
            let mut label = format!("Step {}: {name}", index + 1);
            if self.shows_impacts() {
                label = format!("{label}, {}", impact_label(impact));
            }
            // The item has no description for VoiceOver, so the name ends with the state.
            label = format!("{label}, {}", open_state(is_open));
            steps.item(|item| {
                item.open(is_open)
                    .title(title)
                    .accessibility_label(label)
                    .text_size(BODY)
                    .content_style(StyleRefinement::default().pl(px(STEP_INDENT)).pb_4())
                    .child(content)
            })
        })
    }

    /// Returns whether the titles of the steps have space for the effects. The
    /// explanation of a step names the effect, too.
    fn shows_impacts(&self) -> bool {
        !self.is_narrow
    }

    /// Shows the number of a step, its name, and its effect.
    fn render_title(
        &self,
        index: usize,
        remedy: Remedy,
        is_open: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let (title, impact) = describe(remedy);
        let theme = cx.theme();
        // The numbers of the component `Stepper` cannot open a step.
        let number = div()
            .flex_none()
            .size(px(NUMBER_SIZE))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .text_size(CAPTION)
            .font_semibold()
            .map(|this| {
                if is_open {
                    this.bg(theme.primary).text_color(theme.primary_foreground)
                } else {
                    this.bg(theme.muted).text_color(theme.muted_foreground)
                }
            })
            .child((index + 1).to_string());
        let variant = match impact {
            Impact::Deletes => TagVariant::Warning,
            _ => TagVariant::Secondary,
        };
        h_flex()
            .flex_1()
            .min_w_0()
            .gap_2()
            .child(number)
            .child(div().flex_1().min_w_0().font_semibold().child(title))
            .when(self.shows_impacts(), |this| {
                this.child(badge(impact_label(impact), variant))
            })
    }

    fn render_remedy(
        &self,
        remedy: Remedy,
        next: Option<&Remedy>,
        index: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match remedy {
            Remedy::Task(id) => v_flex()
                .gap_4()
                .child(self.render_task(id.task(), cx))
                .children(self.render_question(id.task(), next.is_some(), index, cx))
                .into_any_element(),
            Remedy::CheckApp => self.render_app_check(cx),
            Remedy::CheckPreferences => self.render_preferences(cx),
            Remedy::DiskSpace => self.render_page_link(
                "Pumice measures the folders that macOS and your tools can fill again. The measurement only reads.",
                "Show the disk space",
                Page::DiskSpace,
                cx,
            ),
            Remedy::StartupItems => self.render_page_link(
                "The page lists every program that starts by itself. Programs that you do not need slow down the login.",
                "Show the startup items",
                Page::StartupItems,
                cx,
            ),
            Remedy::Health => self.render_page_link(
                "The checks find a full disk, a high memory pressure, and large swap files. All three make a Mac slow.",
                "Show the health",
                Page::Health,
                cx,
            ),
        }
    }

    fn render_page_link(
        &self,
        text: &'static str,
        label: &'static str,
        page: Page,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        v_flex()
            .items_start()
            .gap_3()
            .child(paragraph(text))
            .child(
                Button::new(label)
                    .primary()
                    .small()
                    .label(label)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.model
                            .update(cx, |model, cx| model.show(Destination::Page(page), cx));
                    })),
            )
            .into_any_element()
    }

    /// Explains a task, and runs it.
    pub(super) fn render_task(
        &self,
        task: &'static Task,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        v_flex()
            .gap_4()
            .child(paragraph(task.purpose))
            .child(facts([
                ("Changes", SharedString::from(task.changes)),
                ("You lose", task.loses.into()),
                ("To return", task.undo.into()),
                ("Time", task.duration.into()),
            ]))
            .child(commands("copy-task", &task.shown_commands(), cx))
            .child(sources(task.sources, cx))
            .child(self.render_run(task, cx))
    }

    fn render_run(&self, task: &'static Task, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let model = self.model.read(cx);
        let job = Job::Task(task.id);
        let run = model.run(job);
        let state = run.map(|run| run.state.clone());
        let is_running = run.is_some_and(Run::is_running);
        let lines: Vec<SharedString> =
            run.map_or_else(Vec::new, |run| run.lines.iter().cloned().collect());
        let was_run = state.is_some() && !is_running;
        // Three dots announce the question before a task that deletes data.
        let label = match (was_run, task.impact) {
            (false, Impact::Deletes) => "Run…",
            (false, _) => "Run",
            (true, Impact::Deletes) => "Run again…",
            (true, _) => "Run again",
        };
        let id = task.id;
        let button = Button::new("run")
            .small()
            .icon(IconName::Play)
            .label(label)
            .disabled(is_running)
            .on_click(cx.listener(move |this, _, window, cx| this.start(id, window, cx)));
        let button = match state {
            // The next step matters more than a second run.
            Some(RunState::Done) => button.outline(),
            _ => button.primary(),
        };
        // macOS gives no other program control over a command of an administrator.
        let stop = (is_running && !task.needs_administrator).then(|| {
            Button::new("stop")
                .outline()
                .small()
                .icon(IconName::Square)
                .label("Stop")
                .disabled(state == Some(RunState::Stopping))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.model.update(cx, |model, cx| model.stop(job, cx));
                }))
        });
        let row = h_flex()
            .gap_3()
            .child(button)
            .children(stop)
            .when(is_running, |this| {
                this.child(
                    h_flex()
                        .gap_2()
                        .text_size(BODY)
                        .child(Spinner::new().xsmall())
                        .child(text!(if state == Some(RunState::Stopping) {
                            "Stopping…"
                        } else {
                            "Running…"
                        })),
                )
            })
            .when(task.needs_administrator && !is_running, |this| {
                this.child(administrator_note(cx))
            });
        v_flex()
            .gap_3()
            .child(row)
            .children((!lines.is_empty()).then(|| self.render_output(&lines, cx)))
            .children(state.and_then(|state| render_result(task, &state, lines.is_empty(), cx)))
    }

    /// Shows the output of a command. New lines appear at the end.
    ///
    /// No component shows a text that grows with its end visible.
    fn render_output(&self, lines: &[SharedString], cx: &Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        v_flex()
            .id("output")
            .role(gpui_kit::Role::Log)
            .aria_label("Output of the command")
            .max_h(px(OUTPUT_HEIGHT))
            .overflow_y_scroll()
            .track_scroll(&self.output_scroll)
            .px_3()
            .py_2()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .text_size(CAPTION)
            .children(code_lines(lines.iter().cloned(), cx).map(|line| line.min_h_4()))
    }

    /// Asks whether a task solved the problem.
    fn render_question(
        &self,
        task: &'static Task,
        has_next: bool,
        index: usize,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let run = self.model.read(cx).run(Job::Task(task.id))?;
        if run.is_running() || run.state == RunState::Canceled {
            return None;
        }
        let next = Button::new("next-step")
            .outline()
            .small()
            .label("Try the next step")
            // The button stays visible while its step closes. A second click must not close
            // the next step.
            .on_click(cx.listener(move |this, _, _, cx| this.open(index + 1, cx)));
        // A task that only reads cannot solve a problem.
        if task.impact == Impact::ReadsOnly {
            return has_next.then(|| h_flex().child(next).into_any_element());
        }
        let answer =
            |id: &'static str, label: &'static str, answer: Answer, cx: &mut Context<Self>| {
                Button::new(id)
                    .outline()
                    .small()
                    .label(label)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.answer = Some(answer);
                        cx.notify();
                    }))
            };
        let row = h_flex()
            .pt_4()
            .gap_3()
            .border_t_1()
            .border_color(cx.theme().border)
            .text_size(BODY);
        Some(
            match self.answer {
                Some(Answer::Solved) => row
                    .child(
                        Icon::new(IconName::CircleCheck)
                            .small()
                            .text_color(level_color(Level::Good, cx)),
                    )
                    .child(text!("Solved. The history contains the task.")),
                Some(Answer::NoOtherStep) => row.child(text!(
                    "Pumice has no other step for this symptom. The text at the top names other causes to check."
                )),
                None => row
                    .child(div().font_semibold().child(text!("Did this solve the problem?")))
                    .child(answer("solved", "Yes", Answer::Solved, cx))
                    .child(if has_next {
                        next
                    } else {
                        answer("not-solved", "No", Answer::NoOtherStep, cx)
                    }),
            }
            .into_any_element(),
        )
    }

    fn render_app_check(&self, cx: &mut Context<Self>) -> AnyElement {
        let check = self.model.read(cx).app_check();
        let is_running = check.is_running();
        let (report, failure) = (check.value().cloned(), check.failure().cloned());
        v_flex()
            .gap_4()
            .child(paragraph(
                "Pumice compares every file of the app with the signature of its developer, and looks for missing parts. The check only reads. It takes up to a minute for a large app.",
            ))
            .child(
                h_flex().child(
                    Button::new("select-app")
                        .primary()
                        .small()
                        .icon(IconName::FolderOpen)
                        .label(if is_running { "Checking…" } else { "Select an app…" })
                        .loading(is_running)
                        .on_click(cx.listener(|this, _, window, cx| this.select_app(window, cx))),
                ),
            )
            .children(report.map(|report| render_app(&report, cx)))
            .children(failure.map(|failure| {
                alert(
                    "app-failure",
                    IconName::CircleAlert,
                    Level::Problem,
                    failure,
                    cx,
                )
            }))
            .into_any_element()
    }

    fn render_preferences(&self, cx: &mut Context<Self>) -> AnyElement {
        let search = self.model.read(cx).damaged_preferences();
        let is_running = search.is_running();
        let (files, failure) = (search.value().cloned(), search.failure().cloned());
        let result = files.map(|files| {
            if files.is_empty() {
                return alert(
                    "readable-preferences",
                    IconName::CircleCheck,
                    Level::Good,
                    "Every preferences file is readable.",
                    cx,
                )
                .into_any_element();
            }
            v_flex()
                .children(
                    files
                        .iter()
                        .enumerate()
                        .map(|(index, file)| self.render_damaged_file(index, file, cx)),
                )
                .into_any_element()
        });
        v_flex()
            .gap_4()
            .child(paragraph(
                "Pumice reads all preferences files in your Library folder, and lists the ones that no app can read. The search changes nothing.",
            ))
            .child(
                h_flex().child(
                    Button::new("search-preferences")
                        .primary()
                        .small()
                        .icon(IconName::Search)
                        .label(if is_running { "Searching…" } else { "Search" })
                        .loading(is_running)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.model
                                .update(cx, |model, cx| model.find_damaged_preferences(cx));
                        })),
                ),
            )
            .children(result)
            .children(failure.map(|failure| {
                alert(
                    "preferences-failure",
                    IconName::CircleAlert,
                    Level::Problem,
                    failure,
                    cx,
                )
            }))
            .into_any_element()
    }

    fn render_damaged_file(
        &self,
        index: usize,
        file: &DamagedPreferences,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let item = file.item.clone();
        let button = Button::new(("trash-preferences", index))
            .outline()
            .small()
            .icon(IconName::Trash)
            .label("Move to the Trash…")
            .disabled(self.model.read(cx).is_busy())
            .on_click(cx.listener(move |this, _, window, cx| {
                let (model, item) = (this.model.clone(), item.clone());
                Confirmation::new("Move the preferences file to the Trash?", "Move to the Trash")
                    .text(format::path(item.path()))
                    .fact(
                        "You lose",
                        "The settings of this app. Quit the app first. It creates a new file with its standard settings.",
                    )
                    .fact("To return", "Select Undo in the history.")
                    .open(
                        move |cx| {
                            let item = item.clone();
                            model.update(cx, |model, cx| model.trash_preferences(item, cx));
                        },
                        window,
                        cx,
                    );
            }));
        h_flex()
            .id(("damaged-file", index))
            .gap_4()
            .py_3()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_0p5()
                    .child(
                        div()
                            .text_size(BODY)
                            .font_medium()
                            .truncate()
                            .child(text!(format::name(file.item.path()))),
                    )
                    .child(caption(file.reason.clone(), cx)),
            )
            .child(button)
            .into_any_element()
    }
}

/// Shows the end of a task, and what the user must do next.
fn render_result(
    task: &Task,
    state: &RunState,
    is_silent: bool,
    cx: &Context<SymptomsPage>,
) -> Option<impl IntoElement + use<>> {
    let (icon, level, text) = match state {
        RunState::Running | RunState::Stopping => return None,
        RunState::Failed(reason) => (IconName::CircleAlert, Level::Problem, reason.clone()),
        RunState::Canceled => (
            IconName::CircleAlert,
            Level::Attention,
            "You stopped the task. A part of the change can remain.".into(),
        ),
        RunState::Done => match task.afterwards {
            Afterwards::LogOut => (
                IconName::Power,
                Level::Attention,
                "The command is complete. Log out and log in again to finish the task.".into(),
            ),
            Afterwards::RestartMac => (
                IconName::Power,
                Level::Attention,
                "The command is complete. Restart the Mac to finish the task.".into(),
            ),
            Afterwards::Nothing if is_silent && task.impact == Impact::ReadsOnly => (
                IconName::CircleCheck,
                Level::Good,
                "The task is complete. The command had no output.".into(),
            ),
            Afterwards::Nothing => (
                IconName::CircleCheck,
                Level::Good,
                "The task is complete.".into(),
            ),
        },
    };
    Some(alert("task-result", icon, level, text, cx))
}

fn render_app(report: &AppReport, cx: &Context<SymptomsPage>) -> impl IntoElement + use<> {
    let version = report.version.clone();
    let origin = if report.is_download {
        "A download from the internet"
    } else {
        "Not a download, or macOS checked it before"
    };
    let result = if report.problems.is_empty() {
        vec![alert(
            "complete-app",
            IconName::CircleCheck,
            Level::Good,
            "Pumice found no problem. The app is complete, and its signature is valid.",
            cx,
        )]
    } else {
        let problems = report.problems.iter().enumerate();
        problems
            .map(|(index, problem)| {
                alert(
                    ("app-problem", index),
                    IconName::CircleAlert,
                    Level::Problem,
                    problem.to_string(),
                    cx,
                )
            })
            .collect()
    };
    v_flex()
        .gap_4()
        .child(facts([
            ("App", SharedString::from(report.name.clone())),
            (
                "Version",
                version.map_or_else(|| "Not available".into(), Into::into),
            ),
            ("Signer", format::signer(&report.signer).into()),
            ("Origin", origin.into()),
            ("Path", format::path(&report.path).into()),
        ]))
        .child(v_flex().gap_2().children(result))
}
