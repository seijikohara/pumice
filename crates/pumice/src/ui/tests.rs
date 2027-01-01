//! Tests of the window with an invented Mac.

use std::{cell::RefCell, rc::Rc, sync::Arc, time::Duration};

use futures_channel::mpsc;
use gpui_kit::{
    AnyWindowHandle, AppContext as _, Context, ElementId, Entity, ScrollDelta, SharedString,
    TestAppContext, VisualTestContext, base::Root, component::WindowExt as _, point, px, size,
    test::TestWindowExt as _,
};
use pumice_core::{Action, Level, SettingId, StartupState, TaskId, Value};
use pumice_macos::FileQuery;

use super::Shell;
use crate::{
    actions,
    model::{Destination, Job, Model, ModelEvent, Page, RunState},
    settings::{Settings, Values},
    testing::InventedMac,
    theme,
};

/// The window of the app.
struct TestApp<'a> {
    cx: &'a mut TestAppContext,
    window: AnyWindowHandle,
    shell: Entity<Shell>,
    mac: Arc<InventedMac>,
}

impl<'a> TestApp<'a> {
    fn new(cx: &'a mut TestAppContext) -> Self {
        Self::with(InventedMac::default(), cx)
    }

    fn with(mac: InventedMac, cx: &'a mut TestAppContext) -> Self {
        cx.update(|cx| {
            gpui_kit::init(cx);
            theme::init(cx);
            Settings::temporary(Values::default(), cx);
            actions::init(cx);
            cx.set_reduce_motion(true);
        });
        let mac = Arc::new(mac);
        let mut shell = None;
        let window = cx.open_window(size(px(1_280.), px(800.)), |window, cx| {
            let view = cx.new(|cx| Shell::new(mac.clone(), window, cx));
            shell = Some(view.clone());
            Root::new(view, window, cx)
        });
        cx.run_until_parked();
        Self {
            cx,
            window: window.into(),
            shell: shell.unwrap(),
            mac,
        }
    }

    fn press(&mut self, key: &str) {
        self.cx
            .update_window(self.window, |_, window, cx| {
                window.render_frame(cx);
                window.press(key, cx);
            })
            .unwrap();
        self.cx.run_until_parked();
    }

    fn input(&mut self, text: &str) {
        self.cx
            .update_window(self.window, |_, window, cx| {
                window.render_frame(cx);
                window.input(text, cx);
            })
            .unwrap();
        self.cx.run_until_parked();
    }

    fn click(&mut self, id: impl Into<ElementId>) {
        self.cx
            .update_window(self.window, |_, window, cx| window.click(id, cx))
            .unwrap();
        self.cx.run_until_parked();
    }

    /// Clicks an item in the sidebar with an ID.
    fn click_item(&mut self, sidebar: &'static str, position: usize) {
        self.cx
            .update_window(self.window, |_, window, cx| {
                window.render_frame(cx);
                let mut items = window.find_all("sidebar-item");
                items.retain(|item| item.path().contains(&sidebar.into()));
                let [.., row, _] = items[position].path() else {
                    panic!("the item is in no row");
                };
                window.click(row.clone(), cx);
            })
            .unwrap();
        self.cx.run_until_parked();
    }

    fn scroll(&mut self, id: impl Into<ElementId>, distance: f32) {
        let delta = ScrollDelta::Pixels(point(px(0.), px(distance)));
        self.cx
            .update_window(self.window, |_, window, cx| {
                window.render_frame(cx);
                window.scroll(id, delta, cx);
            })
            .unwrap();
        self.cx.run_until_parked();
    }

    /// Waits until a closed dialog has returned the focus.
    fn wait_for_dialog(&mut self) {
        self.has("window");
        self.cx.executor().advance_clock(Duration::from_secs(1));
        self.cx.run_until_parked();
    }

    fn has(&mut self, id: impl Into<ElementId>) -> bool {
        self.cx
            .update_window(self.window, |_, window, cx| {
                window.render_frame(cx);
                window.try_find(id).is_some()
            })
            .unwrap()
    }

    /// Returns the tree that VoiceOver reads.
    fn accessibility_tree(&mut self) -> serde_json::Value {
        VisualTestContext::from_window(self.window, self.cx).simulate_accessibility_activation();
        let tree = self.cx.update_window(self.window, |_, window, cx| {
            window.render_frame(cx);
            window.debug_a11y_tree_json().unwrap()
        });
        serde_json::from_str(&tree.unwrap()).unwrap()
    }

    /// Returns what VoiceOver reads for the elements with a role. The text of an
    /// alert is in its child.
    fn accessible_texts(&mut self, role: &str) -> Vec<String> {
        let tree = self.accessibility_tree();
        let nodes = tree["nodes"].as_object().unwrap();
        let text = |node: &serde_json::Value| {
            let aria = &node["aria"];
            let text = aria["label"].as_str().or(aria["value"].as_str());
            text.map(ToOwned::to_owned)
        };
        nodes
            .values()
            .filter(|node| node["aria"]["role"] == role)
            .filter_map(|node| {
                let child = node["children"][0].as_str().map(|child| &nodes[child]);
                text(node).or_else(|| child.and_then(text))
            })
            .collect()
    }

    /// Checks that VoiceOver reads texts as a name, a value, or a description.
    fn expect_spoken(&mut self, texts: &[&str]) {
        let tree = self.accessibility_tree();
        let nodes = tree["nodes"].as_object().unwrap().values();
        let spoken: Vec<&str> = nodes
            .flat_map(|node| ["label", "value", "description"].map(|key| &node["aria"][key]))
            .filter_map(serde_json::Value::as_str)
            .collect();
        for text in texts {
            assert!(
                spoken.contains(text),
                "VoiceOver does not read {text:?}: {spoken:#?}"
            );
        }
    }

    /// Returns the role of the element with the focus, as VoiceOver reads it.
    fn focused_role(&mut self) -> Option<String> {
        let tree = self.accessibility_tree();
        let focus = tree["gpui_focus"].as_str()?;
        let role = tree["nodes"][focus]["aria"]["role"].as_str();
        role.map(ToOwned::to_owned)
    }

    /// Presses the Tab key until an element with a role has the focus.
    fn focus_next(&mut self, role: &str) {
        for _ in 0..200 {
            self.press("tab");
            if self.focused_role().as_deref() == Some(role) {
                return;
            }
        }
        panic!("the Tab key reaches no {role}");
    }

    /// Returns whether a control shows its details.
    fn is_open(&mut self, id: impl Into<ElementId>) -> bool {
        self.cx
            .update_window(self.window, |_, window, cx| {
                window.render_frame(cx);
                window.find(id).expanded()
            })
            .unwrap()
            .expect("the control announces its state")
    }

    fn show(&mut self, destination: Destination) {
        let shell = self.shell.clone();
        self.cx
            .update_window(self.window, |_, window, cx| {
                shell.update(cx, |shell, cx| shell.show(destination, window, cx));
            })
            .unwrap();
        self.cx.run_until_parked();
    }

    fn page(&self) -> Page {
        self.shell.read_with(self.cx, |shell, _| shell.page())
    }

    fn read<T>(&self, read: impl FnOnce(&Model) -> T) -> T {
        self.shell
            .read_with(self.cx, |shell, cx| read(shell.model().read(cx)))
    }

    /// Collects the titles of the failures from now on.
    fn failures(&mut self) -> Rc<RefCell<Vec<String>>> {
        let failures = Rc::new(RefCell::new(Vec::new()));
        let model = self
            .shell
            .read_with(self.cx, |shell, _| shell.model().clone());
        let titles = failures.clone();
        self.cx.update(|cx| {
            cx.subscribe(&model, move |_, event, _| {
                if let ModelEvent::Failed { title, .. } = event {
                    titles.borrow_mut().push(title.to_string());
                }
            })
            .detach();
        });
        failures
    }

    fn model(&mut self, act: impl FnOnce(&mut Model, &mut Context<Model>)) {
        let model = self
            .shell
            .read_with(self.cx, |shell, _| shell.model().clone());
        model.update(self.cx, act);
        self.cx.run_until_parked();
    }
}

#[gpui_kit::test]
fn the_keys_show_the_pages(cx: &mut TestAppContext) {
    let mut app = TestApp::new(cx);
    assert_eq!(app.page(), Page::Health);
    for (key, page) in (1..).zip(Page::ALL) {
        app.press(&format!("cmd-{key}"));
        assert_eq!(app.page(), page);
    }
}

#[gpui_kit::test]
fn the_keys_of_the_sidebar_open_a_page(cx: &mut TestAppContext) {
    let mut app = TestApp::new(cx);
    app.focus_next("Tree");
    app.press("down");
    assert_eq!(app.page(), Page::Health);
    app.press("enter");
    assert_eq!(app.page(), Page::Symptoms);
    // The focus stays in the sidebar for the next page.
    assert_eq!(app.focused_role().as_deref(), Some("Tree"));
    app.press("down");
    app.press("space");
    assert_eq!(app.page(), Page::DiskSpace);
    app.press("end");
    app.press("enter");
    assert_eq!(app.page(), Page::History);
}

#[gpui_kit::test]
fn the_keys_of_the_sidebar_start_at_the_open_page(cx: &mut TestAppContext) {
    let mut app = TestApp::new(cx);
    app.focus_next("Tree");
    for key in ["down", "down", "enter"] {
        app.press(key);
    }
    assert_eq!(app.page(), Page::DiskSpace);
    app.press("cmd-6");
    app.focus_next("Tree");
    app.press("enter");
    assert_eq!(app.page(), Page::History);
}

#[gpui_kit::test]
fn a_click_in_the_sidebar_moves_the_focus_to_the_page(cx: &mut TestAppContext) {
    let mut app = TestApp::new(cx);
    let (third, last) = (2, 5);
    app.click_item("pages", third);
    assert_eq!(app.page(), Page::DiskSpace);
    assert_ne!(app.focused_role().as_deref(), Some("Tree"));
    app.click_item("pages", last);
    assert_eq!(app.page(), Page::History);
}

#[gpui_kit::test]
fn the_sidebar_reads_its_numbers(cx: &mut TestAppContext) {
    let mut app = TestApp::new(cx);
    let pages = app.accessible_texts("TreeItem");
    assert_eq!(pages.len(), Page::ALL.len());
    assert!(pages.contains(&"Health, 2 need attention".to_owned()));
    assert!(pages.contains(&"Symptoms".to_owned()));
}

#[gpui_kit::test]
fn the_most_urgent_check_is_the_first(cx: &mut TestAppContext) {
    let mut app = TestApp::new(cx);
    app.read(|model| {
        let health = model.health().value().unwrap();
        assert_eq!(health.urgent(), 2);
        let levels: Vec<Level> = health.checks.iter().map(|check| check.level).collect();
        assert!(levels.is_sorted_by(|a, b| a >= b));
    });
    app.click("step-Disk space");
    assert_eq!(app.page(), Page::DiskSpace);
}

#[gpui_kit::test]
fn a_hidden_value_stays_visible_as_a_check(cx: &mut TestAppContext) {
    let mut app = TestApp::new(cx);
    app.mac.hide_values();
    app.press("cmd-r");
    app.read(|model| {
        let health = model.health().value().unwrap();
        assert_eq!(health.urgent(), 0);
        let unknown = health.checks.iter();
        let unknown = unknown.filter(|check| check.level == Level::Unknown);
        assert_eq!(unknown.count(), 2);
    });
    // The missing permission has a step.
    assert!(app.has("step-Last backup"));
}

#[gpui_kit::test]
fn a_task_runs_only_after_the_button(cx: &mut TestAppContext) {
    let mut app = TestApp::new(cx);
    app.show(Destination::Symptom("icon"));
    assert_eq!(app.mac.calls(), Vec::<String>::new());
    app.click("run");
    assert_eq!(app.mac.calls(), ["run Restart the Finder"]);
    app.read(|model| {
        let run = model.run(Job::Task(TaskId::RestartFinder)).unwrap();
        assert_eq!(run.state, RunState::Done);
    });

    app.click("next-step");
    app.click("run");
    assert_eq!(app.mac.calls().last().unwrap(), "run Restart the Dock");
    app.click("solved");
    assert!(!app.has("solved"));
}

#[gpui_kit::test]
fn a_symptom_shows_one_step_at_a_time(cx: &mut TestAppContext) {
    let mut app = TestApp::new(cx);
    app.show(Destination::Symptom("icon"));
    let (first, second) = (("trigger", 0_usize), ("trigger", 1_usize));
    assert!(app.is_open(first) && !app.is_open(second));
    app.click(second);
    assert!(!app.is_open(first) && app.is_open(second));
    app.click("run");
    assert_eq!(app.mac.calls(), ["run Restart the Dock"]);
    app.click(first);
    for key in ["space", "enter"] {
        app.press(key);
        assert!(!app.is_open(first), "{key}");
        app.press(key);
        assert!(app.is_open(first), "{key}");
    }
}

#[gpui_kit::test]
fn a_double_click_opens_only_the_next_step(cx: &mut TestAppContext) {
    let mut app = TestApp::new(cx);
    app.cx.update(|cx| cx.set_reduce_motion(false));
    app.show(Destination::Symptom("icon"));
    app.click("run");
    // The button stays visible while its step closes with a motion.
    for _ in 0..2 {
        app.click("next-step");
    }
    let is_open = [0_usize, 1].map(|index| app.is_open(("trigger", index)));
    assert_eq!(is_open, [false, true]);
}

#[gpui_kit::test]
fn a_good_check_shows_its_explanation(cx: &mut TestAppContext) {
    let mut app = TestApp::new(cx);
    let (first, second) = (("trigger", 0_usize), ("trigger", 1_usize));
    assert!(!app.is_open(first));
    app.click(first);
    app.press("tab");
    app.press("space");
    assert!(app.is_open(first) && app.is_open(second));
    app.press("enter");
    assert!(app.is_open(first) && !app.is_open(second));
}

#[gpui_kit::test]
fn a_task_that_deletes_data_asks_first(cx: &mut TestAppContext) {
    let mut app = TestApp::new(cx);
    app.show(Destination::Task(TaskId::ResetFontDatabases));
    app.click("run");
    assert_eq!(app.mac.calls(), Vec::<String>::new());
    // The Return key cancels an operation without a way back.
    app.press("enter");
    assert!(!app.has("perform"));
    assert_eq!(app.mac.calls(), Vec::<String>::new());
    app.click("run");
    app.click("perform");
    assert_eq!(app.mac.calls(), ["run Reset the font databases"]);
}

#[gpui_kit::test]
fn the_search_reads_the_explanations(cx: &mut TestAppContext) {
    let mut app = TestApp::new(cx);
    app.press("cmd-2");
    app.press("cmd-f");
    // Only the purpose of a task contains the name of the program.
    app.input("coreaudiod");
    app.press("enter");
    app.click("run");
    assert_eq!(app.mac.calls(), ["run Restart the audio system"]);
}

#[gpui_kit::test]
fn a_failure_has_a_reason(cx: &mut TestAppContext) {
    let mut app = TestApp::new(cx);
    app.mac
        .fail("No matching processes belonging to you were found");
    app.show(Destination::Task(TaskId::RestartDock));
    app.click("run");
    app.read(|model| {
        let run = model.run(Job::Task(TaskId::RestartDock)).unwrap();
        let RunState::Failed(reason) = &run.state else {
            panic!("the task did not fail");
        };
        assert!(reason.contains("No matching processes"), "{reason}");
    });
    let alerts = app.accessible_texts("Alert");
    assert!(alerts[0].contains("No matching processes"), "{alerts:?}");
}

#[gpui_kit::test]
fn a_damaged_file_moves_after_a_confirmation(cx: &mut TestAppContext) {
    let mut app = TestApp::new(cx);
    app.show(Destination::Symptom("app-settings"));
    app.click("search-preferences");
    app.click(("trash-preferences", 0_usize));
    assert_eq!(app.mac.calls(), Vec::<String>::new());
    app.click("perform");
    assert_eq!(
        app.mac.calls(),
        ["trash com.example.sketchbook.plist", "sound"]
    );
    assert!(!app.has(("trash-preferences", 0_usize)));
}

#[gpui_kit::test]
fn the_palette_finds_a_symptom(cx: &mut TestAppContext) {
    let mut app = TestApp::new(cx);
    app.press("cmd-k");
    app.input("printer");
    app.press("enter");
    assert_eq!(app.page(), Page::Symptoms);
    app.click("run");
    assert_eq!(app.mac.calls(), ["run Show the print jobs"]);
}

#[gpui_kit::test]
fn the_text_size_has_keys(cx: &mut TestAppContext) {
    let mut app = TestApp::new(cx);
    let size = |app: &TestApp| app.cx.read(|cx| Settings::get(cx).text_size);
    let original = size(&app);
    app.press("cmd-=");
    assert!(size(&app) > original);
    app.press("cmd-0");
    assert_eq!(size(&app), original);
}

#[gpui_kit::test]
fn the_history_disappears_after_a_confirmation(cx: &mut TestAppContext) {
    let mut app = TestApp::new(cx);
    app.press("cmd-,");
    let second = 1;
    app.click_item("settings-sidebar", second);
    app.click("clear-history");
    assert!(app.read(|model| !model.history().value().unwrap().entries.is_empty()));
    app.click("perform");
    assert_eq!(app.mac.calls(), ["clear"]);
    assert!(app.read(|model| model.history().value().unwrap().entries.is_empty()));
    app.model(|model, cx| model.refresh(Page::History, cx));
    assert!(app.read(|model| model.history().value().unwrap().entries.is_empty()));
}

#[gpui_kit::test]
fn the_keys_open_and_close_the_settings(cx: &mut TestAppContext) {
    let mut app = TestApp::new(cx);
    app.press("cmd-,");
    let pages = Page::ALL.len();
    assert_eq!(app.accessible_texts("TreeItem").len(), pages + 2);
    // The search field has the first focus. The list and the controls follow.
    let mut roles = vec![app.focused_role()];
    for _ in 0..4 {
        app.press("tab");
        roles.push(app.focused_role());
    }
    let expected = ["TextInput", "Tree", "Button", "Button", "Switch"];
    assert_eq!(roles, expected.map(|role| Some(role.to_owned())));
    app.press("escape");
    app.wait_for_dialog();
    assert_eq!(app.accessible_texts("TreeItem").len(), pages);
    app.press("cmd-2");
    assert_eq!(app.page(), Page::Symptoms);
}

#[gpui_kit::test]
fn return_keeps_the_settings_open(cx: &mut TestAppContext) {
    let mut app = TestApp::new(cx);
    app.press("cmd-,");
    app.input("size");
    // The first Escape key removes the text of the search.
    for key in ["enter", "escape"] {
        app.press(key);
        app.wait_for_dialog();
        assert!(app.has("larger-text"), "{key}");
    }
    app.press("escape");
    app.wait_for_dialog();
    assert!(!app.has("larger-text"));
}

#[gpui_kit::test]
fn the_settings_apply_at_once(cx: &mut TestAppContext) {
    let mut app = TestApp::new(cx);
    let values = |app: &mut TestApp| app.cx.update(|cx| Settings::get(cx).clone());
    let percent = |app: &mut TestApp| {
        let mut texts = app.accessible_texts("Label");
        texts.retain(|text| text.ends_with('%'));
        texts
    };
    app.press("cmd-,");
    assert_eq!(percent(&mut app), ["100%"]);
    app.click("larger-text");
    assert_eq!(values(&mut app).text_percent(), 106);
    assert_eq!(percent(&mut app), ["106%"]);
    // Another command can change the value while the dialog is open.
    app.cx
        .update(|cx| Settings::update(cx, Values::reset_text_size));
    assert_eq!(percent(&mut app), ["100%"]);
    app.click("smaller-text");
    assert_eq!(percent(&mut app), ["93%"]);
    app.click("reset-text");
    assert_eq!(percent(&mut app), ["100%"]);
    app.click("trash-sound");
    assert!(!values(&mut app).plays_trash_sound);
}

#[gpui_kit::test]
fn a_button_copies_its_own_command(cx: &mut TestAppContext) {
    let mut app = TestApp::new(cx);
    // A button ignores further clicks for two seconds. The button of another command must
    // work at once.
    for id in [TaskId::RestartFinder, TaskId::ResetFontDatabases] {
        app.show(Destination::Task(id));
        app.click("copy-task");
        let copied = app.cx.read_from_clipboard().and_then(|item| item.text());
        let commands = id.task().shown_commands();
        assert_eq!(copied, Some(commands.join("\n")));
    }
}

#[gpui_kit::test]
fn the_measurement_starts_with_the_button(cx: &mut TestAppContext) {
    let mut app = TestApp::new(cx);
    app.show(Destination::Page(Page::DiskSpace));
    assert!(app.read(|model| model.disk().reports().is_empty()));
    app.click("measure");
    app.read(|model| {
        let disk = model.disk();
        assert!(disk.report("npm").is_some());
        // A protected folder needs the selection of the user.
        assert!(disk.report("device-backups").is_none());
    });
}

#[gpui_kit::test]
fn the_selected_items_move_after_a_confirmation(cx: &mut TestAppContext) {
    let mut app = TestApp::new(cx);
    app.show(Destination::Page(Page::DiskSpace));
    app.click("measure");
    let total = app.read(|model| model.disk().total());
    app.click("select-npm");
    app.press("shift-cmd-backspace");
    assert_eq!(app.mac.calls(), Vec::<String>::new());
    app.click("perform");
    assert_eq!(app.mac.calls(), ["trash _cacache", "sound"]);
    app.read(|model| {
        let disk = model.disk();
        let moved = disk.moved().unwrap();
        assert_eq!(moved.count, 1);
        assert_eq!(disk.total(), total - moved.size);
        assert!(disk.selection().is_empty());
    });
    app.click("open-trash");
    assert!(app.has("open-trash"));
}

#[gpui_kit::test]
fn a_canceled_confirmation_moves_nothing(cx: &mut TestAppContext) {
    let mut app = TestApp::new(cx);
    app.show(Destination::Page(Page::DiskSpace));
    app.click("measure");
    app.click("select-npm");
    app.click("move-to-trash");
    assert!(app.has("perform"));
    app.press("escape");
    assert!(!app.has("perform"));
    assert_eq!(app.mac.calls(), Vec::<String>::new());
    assert_eq!(app.read(|model| model.disk().selection().len()), 1);
    app.click("clear-selection");
    assert!(app.read(|model| model.disk().selection().is_empty()));
}

#[gpui_kit::test]
fn a_tool_cleans_its_own_folder(cx: &mut TestAppContext) {
    let mut app = TestApp::new(cx);
    app.show(Destination::Page(Page::DiskSpace));
    app.click("measure");
    // The Trash does not receive this data, so nothing selects it.
    assert!(!app.has("select-pnpm-store"));
    assert!(!app.is_open("open-pnpm-store"));
    let shell = app.shell.clone();
    shell.update(app.cx, |shell, cx| shell.reveal("pnpm-store", cx));
    assert!(app.is_open("open-pnpm-store"));
    // The Return key cancels an operation without a way back.
    app.click("clean-pnpm-store");
    app.press("enter");
    assert!(!app.has("perform"));
    app.click("clean-pnpm-store");
    assert_eq!(app.mac.calls(), Vec::<String>::new());
    app.click("perform");
    assert_eq!(app.mac.calls(), ["clean pnpm-store"]);
}

#[gpui_kit::test]
fn a_new_measurement_keeps_the_protected_folders(cx: &mut TestAppContext) {
    let mut app = TestApp::new(cx);
    app.show(Destination::Page(Page::DiskSpace));
    app.click("measure");
    let trash = pumice_core::location("trash").unwrap();
    app.model(|model, cx| model.measure(vec![trash], cx));
    let has = |app: &TestApp, id| app.read(|model| model.disk().report(id).is_some());
    for (is_button, step) in [(true, "measure-again"), (false, "cmd-r")] {
        if is_button {
            app.click(step);
        } else {
            app.press(step);
        }
        assert!(has(&app, "trash"), "{step}");
        assert!(!has(&app, "device-backups"), "{step}");
    }
}

#[gpui_kit::test]
fn a_refused_search_has_a_reason(cx: &mut TestAppContext) {
    let mut app = TestApp::new(cx);
    app.show(Destination::Page(Page::DiskSpace));
    let library = std::env::home_dir().unwrap().join("Library");
    let query = FileQuery {
        min_size: 1,
        includes_apps: false,
    };
    app.model(|model, cx| model.find_large_files(vec![library], query, cx));
    app.read(|model| {
        let disk = model.disk();
        let reason = disk.search_failure(&pumice_core::LARGE_FILES).unwrap();
        assert!(reason.contains("Library folder"), "{reason}");
        assert_eq!(disk.search_failure(&pumice_core::CARGO_TARGETS), None);
        assert!(disk.reports().is_empty());
    });
    let alerts = app.accessible_texts("Alert");
    assert!(alerts[0].contains("Library folder"), "{alerts:?}");
}

#[gpui_kit::test]
fn a_search_finds_the_files_from_the_selected_size(cx: &mut TestAppContext) {
    let mut app = TestApp::new(cx);
    app.show(Destination::Page(Page::DiskSpace));
    // The buttons can be below the visible part of the page.
    app.scroll("measure", -1_000.);
    app.click("search-files");
    let count = |app: &TestApp| {
        app.read(|model| {
            model
                .disk()
                .report("large-files")
                .map(|report| report.items.len())
        })
    };
    assert_eq!(count(&app), Some(2));
    assert!(!app.has("measure"));
    assert!(app.read(|model| model.disk().report("app-files").is_none()));
}

#[gpui_kit::test]
fn the_files_of_apps_are_visible_but_stay(cx: &mut TestAppContext) {
    let mut app = TestApp::new(cx);
    app.show(Destination::Page(Page::DiskSpace));
    app.scroll("measure", -1_000.);
    app.click("include-app-files");
    app.click("search-files");
    let items = app.read(|model| {
        let report = model.disk().report("app-files").unwrap();
        report.items.clone()
    });
    assert_eq!(items.len(), 2);
    let shell = app.shell.clone();
    shell.update(app.cx, |shell, cx| shell.reveal("app-files", cx));
    assert!(app.has(("reveal-app-files", 0_usize)));
    assert!(!app.has("select-app-files"));
    for item in &items {
        assert!(!app.has(SharedString::from(format!(
            "item-{}",
            item.path().display()
        ))));
    }
    app.model(|model, cx| model.select_items(&items, true, cx));
    assert_eq!(app.read(|model| model.disk().selection().len()), 0);
}

#[gpui_kit::test]
fn the_app_knows_that_a_search_ended_at_a_limit(cx: &mut TestAppContext) {
    let mut app = TestApp::new(cx);
    app.mac.shorten_searches();
    app.show(Destination::Page(Page::DiskSpace));
    app.scroll("measure", -1_000.);
    app.click("search-files");
    assert!(app.read(|model| model.disk().is_search_short()));
    assert_eq!(app.read(|model| model.disk().unreadable()), 0);
    app.mac.close_folders();
    app.click("search-files");
    assert_eq!(app.read(|model| model.disk().unreadable()), 3);
}

/// Returns the present value of a setting.
fn value(app: &TestApp, id: SettingId) -> Option<Value> {
    app.read(|model| {
        let settings = model.settings().value().unwrap();
        let state = settings.iter().find(|state| state.setting.id == id);
        state.unwrap().value.clone()
    })
}

#[gpui_kit::test]
fn a_switch_changes_a_setting_and_offers_the_restart(cx: &mut TestAppContext) {
    let mut app = TestApp::new(cx);
    app.show(Destination::Page(Page::HiddenSettings));
    assert!(!app.has("reload-QuitMenuItem"));
    app.click("value-QuitMenuItem");
    assert_eq!(
        value(&app, SettingId::FinderQuitCommand),
        Some(Value::Boolean(true))
    );
    assert_eq!(app.mac.calls(), ["change QuitMenuItem"]);
    app.click("reload-QuitMenuItem");
    assert_eq!(app.mac.calls().last().unwrap(), "run Restart the Finder");
    assert!(!app.has("reload-QuitMenuItem"));

    // The standard needs no value, so Pumice removes its own one.
    app.click("value-QuitMenuItem");
    assert_eq!(value(&app, SettingId::FinderQuitCommand), None);
    assert!(!app.has("reset-QuitMenuItem"));
}

#[gpui_kit::test]
fn a_menu_offers_the_values(cx: &mut TestAppContext) {
    let mut app = TestApp::new(cx);
    app.show(Destination::Setting(SettingId::DockDelay));
    app.click("value-autohide-delay");
    // The menu starts with the standard.
    app.click(2_usize);
    assert_eq!(value(&app, SettingId::DockDelay), Some(Value::Real(0.5)));
    app.click("reset-autohide-delay");
    assert_eq!(value(&app, SettingId::DockDelay), None);
    assert_eq!(
        app.mac.calls(),
        ["change autohide-delay", "restore autohide-delay"]
    );
}

#[gpui_kit::test]
fn an_organization_locks_a_setting(cx: &mut TestAppContext) {
    let mut app = TestApp::new(cx);
    app.show(Destination::Setting(SettingId::SaveToICloud));
    app.click("value-NSDocumentSaveNewDocumentsToCloud");
    assert_eq!(app.mac.calls(), Vec::<String>::new());
}

#[gpui_kit::test]
fn the_reset_returns_all_settings_after_a_confirmation(cx: &mut TestAppContext) {
    let mut app = TestApp::new(cx);
    app.show(Destination::Page(Page::HiddenSettings));
    assert_eq!(app.read(Model::changed_settings), 3);
    app.click("reset-all");
    assert_eq!(app.mac.calls(), Vec::<String>::new());
    app.click("perform");
    assert_eq!(app.read(Model::changed_settings), 0);
    // The value of another app stays.
    assert_eq!(value(&app, SettingId::KeyRepeat), Some(Value::Integer(1)));
}

#[gpui_kit::test]
fn the_search_hides_the_other_settings(cx: &mut TestAppContext) {
    let mut app = TestApp::new(cx);
    app.press("cmd-4");
    app.press("cmd-f");
    app.input("CreateDesktop");
    assert!(app.has("value-CreateDesktop"));
    assert!(!app.has("value-AppleShowAllFiles"));
    app.show(Destination::Setting(SettingId::ShowHiddenFiles));
    assert!(app.has("value-AppleShowAllFiles"));
}

#[gpui_kit::test]
fn the_keys_open_a_source(cx: &mut TestAppContext) {
    let mut app = TestApp::new(cx);
    app.show(Destination::Setting(SettingId::DockDelay));
    assert_eq!(app.accessible_texts("Link"), ["macOS defaults list"]);
    app.focus_next("Link");
    assert_eq!(app.cx.opened_url(), None);
    app.press("enter");
    let source = pumice_core::SETTINGS
        .iter()
        .find(|setting| setting.id == SettingId::DockDelay)
        .and_then(|setting| setting.sources.iter().find_map(|source| source.url));
    assert_eq!(app.cx.opened_url().as_deref(), source);
}

/// Returns the state of a startup item.
fn startup_state(app: &TestApp, title: &str) -> StartupState {
    app.read(|model| {
        let report = model.startup_items().value().unwrap();
        let item = report.items.iter().find(|item| item.title == title);
        item.unwrap().state
    })
}

#[gpui_kit::test]
fn the_keys_stop_an_agent_after_a_confirmation(cx: &mut TestAppContext) {
    let mut app = TestApp::new(cx);
    app.press("cmd-5");
    // The broken item and the login items are above the agents.
    for _ in 0..4 {
        app.press("down");
    }
    app.press("space");
    assert_eq!(app.mac.calls(), Vec::<String>::new());
    app.click("perform");
    assert_eq!(app.mac.calls(), ["Stop com.example.mina.notes-backup"]);
    assert_eq!(startup_state(&app, "notes-backup"), StartupState::Disabled);

    app.wait_for_dialog();
    app.press("cmd-6");
    let id = app.read(|model| model.history().value().unwrap().entries[0].id);
    app.click(("undo", id));
    app.click("perform");
    assert_ne!(startup_state(&app, "notes-backup"), StartupState::Disabled);
}

#[gpui_kit::test]
fn only_the_agents_of_the_user_have_a_switch(cx: &mut TestAppContext) {
    let mut app = TestApp::new(cx);
    app.show(Destination::Page(Page::StartupItems));
    let switches = (0..12_usize)
        .filter(|index| app.has(("startup-switch", *index)))
        .count();
    assert_eq!(switches, 3);
    // The first item is broken, so macOS tries to start it at each login. Pumice can
    // stop it, but not start it again.
    app.press("space");
    app.click("perform");
    assert_eq!(
        startup_state(&app, "SketchbookHelper"),
        StartupState::Disabled
    );
    app.wait_for_dialog();
    app.press("space");
    assert!(!app.has("perform"));
    app.press("down");
    app.click("login-items-settings");
    assert_eq!(app.mac.calls(), ["Stop com.example.sketchbook.helper"]);
}

#[gpui_kit::test]
fn an_item_of_a_move_returns_alone(cx: &mut TestAppContext) {
    let mut app = TestApp::new(cx);
    app.press("cmd-6");
    // The rows of the first two entries and one Undo button are above the move.
    for _ in 0..4 {
        app.press("tab");
    }
    assert!(!app.is_open(("entry", 3_u64)));
    app.press("space");
    assert!(app.is_open(("entry", 3_u64)));
    // The third item is already at its original place.
    assert!(app.has("undo-3-0"));
    assert!(!app.has("undo-3-2"));
    app.click("undo-3-1");
    assert_eq!(app.mac.calls(), Vec::<String>::new());
    app.click("perform");
    assert_eq!(app.mac.calls(), ["undo 3, item 1"]);
    app.wait_for_dialog();
    assert!(app.has("undo-3-0"));
    assert!(!app.has("undo-3-1"));
    app.click(("undo", 3_u64));
    app.click("perform");
    assert!(!app.has(("undo", 3_u64)));
}

#[gpui_kit::test]
fn a_damaged_history_is_visible(cx: &mut TestAppContext) {
    let mac = InventedMac::new_installation();
    mac.damage_history();
    let mut app = TestApp::with(mac, cx);
    app.show(Destination::Page(Page::History));
    assert!(app.has("reveal-damaged-history"));
}

#[gpui_kit::test]
fn a_change_without_a_record_is_not_a_failure(cx: &mut TestAppContext) {
    let mut app = TestApp::new(cx);
    app.mac.close_history();
    app.show(Destination::Task(TaskId::RestartDock));
    app.click("run");
    app.read(|model| {
        let run = model.run(Job::Task(TaskId::RestartDock)).unwrap();
        assert_eq!(run.state, RunState::Done);
    });
}

#[gpui_kit::test]
fn a_reset_without_a_record_is_not_a_failure(cx: &mut TestAppContext) {
    let mut app = TestApp::new(cx);
    app.mac.close_history();
    let failures = app.failures();
    app.show(Destination::Page(Page::HiddenSettings));
    app.click("reset-all");
    app.click("perform");
    assert_eq!(*failures.borrow(), ["The history is not complete"]);
}

#[gpui_kit::test]
fn undo_returns_a_setting(cx: &mut TestAppContext) {
    let mut app = TestApp::new(cx);
    app.show(Destination::Page(Page::History));
    let entries = app.read(|model| model.history().value().unwrap().entries.clone());
    let undone = entries
        .iter()
        .find(|entry| matches!(entry.action, Action::Setting { .. }))
        .unwrap();
    for entry in &entries {
        assert_eq!(app.has(("undo", entry.id)), entry.can_undo());
    }
    app.click(("undo", undone.id));
    assert_eq!(app.mac.calls(), Vec::<String>::new());
    app.click("perform");
    assert_eq!(app.mac.calls(), [format!("undo {}", undone.id)]);
    assert_eq!(value(&app, SettingId::ScreenshotFormat), None);
    assert!(!app.has(("undo", undone.id)));
}

#[gpui_kit::test]
fn a_new_mac_has_empty_pages(cx: &mut TestAppContext) {
    let mut app = TestApp::with(InventedMac::new_installation(), cx);
    for page in Page::ALL {
        app.show(Destination::Page(page));
        app.has("window");
    }
    assert_eq!(app.read(Model::changed_settings), 0);
    app.show(Destination::Page(Page::HiddenSettings));
    app.click("reset-all");
    assert!(!app.has("perform"));
}

#[gpui_kit::test]
fn the_keys_work_after_the_focused_button_disappears(cx: &mut TestAppContext) {
    let mut app = TestApp::new(cx);
    app.press("cmd-6");
    // The first entry is a row with an Undo button.
    app.press("tab");
    app.press("tab");
    app.press("space");
    app.press("enter");
    assert_eq!(app.mac.calls(), ["undo 5"]);
    app.wait_for_dialog();
    assert!(!app.has(("undo", 5_u64)));
    app.press("cmd-1");
    assert_eq!(app.page(), Page::Health);
}

/// Starts a task and asks for the end of the app before the end of the task. Returns
/// whether the window is open after each of the requests.
fn close_during_a_task(app: &mut TestApp, requests: usize) -> Vec<bool> {
    let shell = app.shell.clone();
    let model = shell.read_with(app.cx, |shell, _| shell.model().clone());
    let window = app.window;
    model.update(app.cx, |model, cx| {
        model.start(Job::Task(TaskId::RestartFinder), cx);
    });
    let mut close = || {
        app.cx
            .update_window(window, |_, window, cx| {
                shell.update(cx, |shell, cx| shell.close(window, cx));
            })
            .unwrap();
        app.cx.windows().contains(&window)
    };
    (0..requests).map(|_| close()).collect()
}

#[gpui_kit::test]
fn the_window_closes_after_the_running_operation(cx: &mut TestAppContext) {
    let mut app = TestApp::new(cx);
    app.press("cmd-,");
    let has_dialog = |app: &mut TestApp| {
        app.cx
            .update_window(app.window, |_, window, cx| window.has_active_dialog(cx))
            .unwrap()
    };
    assert!(has_dialog(&mut app));
    assert_eq!(close_during_a_task(&mut app, 1), [true]);
    // The dialog would hide the message about the operation.
    assert!(!has_dialog(&mut app));
    app.cx.run_until_parked();
    assert_eq!(app.mac.calls(), ["run Restart the Finder"]);
    assert!(app.cx.windows().is_empty());
}

#[gpui_kit::test]
fn a_second_request_does_not_wait(cx: &mut TestAppContext) {
    let mut app = TestApp::new(cx);
    assert_eq!(close_during_a_task(&mut app, 2), [true, false]);
}

#[gpui_kit::test]
fn a_request_of_macos_closes_the_window(cx: &mut TestAppContext) {
    let app = TestApp::new(cx);
    let (sender, requests) = mpsc::unbounded();
    let (window, shell) = (app.window, app.shell.clone());
    app.cx
        .spawn(async move |mut cx| {
            crate::close_on_request(requests, window, &shell, &mut cx).await;
        })
        .detach();
    app.cx.run_until_parked();
    assert_eq!(app.cx.windows(), [window]);
    sender.unbounded_send(()).unwrap();
    app.cx.run_until_parked();
    assert!(app.cx.windows().is_empty());
}

/// The library registers the class. A new version can remove it or answer itself.
#[test]
fn macos_asks_the_app_before_the_end() {
    assert!(pumice_macos::wait_before_quit(|| false, || {}));
}

#[gpui_kit::test]
fn voiceover_reads_the_texts_of_the_pages(cx: &mut TestAppContext) {
    let mut app = TestApp::new(cx);
    let pages: [(Page, &[&str]); 5] = [
        (
            Page::Health,
            &[
                "2 checks need your attention",
                "Attention",
                "18.3 GB available",
                "Model",
                "MacBook Pro",
                "Apple M4 Pro",
            ],
        ),
        (
            Page::DiskSpace,
            &[
                "What uses the space on this disk?",
                "Include protected folders",
                "Build folders of Cargo",
            ],
        ),
        (
            Page::HiddenSettings,
            &[
                "Finder",
                "Collapsed",
                "Restart the Finder to see the change",
            ],
        ),
        (
            Page::StartupItems,
            &[
                "Name and program",
                "/Applications/Harbor.app, Signed by: Harbor Labs GmbH, Starts: At login",
                "SketchbookHelper",
                "/Applications/Sketchbook.app/Contents/MacOS/SketchbookHelper does not exist.",
                "~/Library/LaunchAgents/com.example.sketchbook.helper.plist",
            ],
        ),
        (Page::History, &["History", "Collapsed, From PNG to JPEG"]),
    ];
    app.model(|model, cx| {
        model.change_setting(SettingId::ShowHiddenFiles, Some(Value::Boolean(true)), cx);
    });
    for (page, texts) in pages {
        app.show(Destination::Page(page));
        app.expect_spoken(texts);
    }
}

#[gpui_kit::test]
fn voiceover_reads_the_measured_folders(cx: &mut TestAppContext) {
    let mut app = TestApp::new(cx);
    app.show(Destination::Page(Page::DiskSpace));
    app.click("measure");
    app.click("open-xcode-derived-data");
    app.expect_spoken(&[
        // The rows of the folders and of the items
        "Xcode derived data, 18.7 GB",
        "Expanded, Comes back, Items: 4, Last used: 1 day",
        "Lantern-hbqzkcwyodtn",
        "Size: 9.4 GB",
    ]);
    // Each button names its folder.
    app.expect_spoken(&["Measure Trash"]);
    app.click("select-xcode-derived-data");
    app.expect_spoken(&["4 items selected"]);
    app.click("move-to-trash");
    app.expect_spoken(&["Returns", "Space"]);
}

#[gpui_kit::test]
fn voiceover_reads_a_task_and_its_output(cx: &mut TestAppContext) {
    let mut app = TestApp::new(cx);
    app.show(Destination::Symptom("spotlight"));
    app.expect_spoken(&[
        "Spotlight does not find a file",
        "Step 1: Show the Spotlight status, Only reads, Expanded",
        "Step 2: Rebuild the Spotlight index, Deletes data that macOS creates again, Collapsed",
        "You lose",
        "Nothing.",
        "/usr/bin/mdutil -s -a",
        "man mdutil",
    ]);
    app.show(Destination::Task(TaskId::ListSnapshots));
    app.click("run");
    app.expect_spoken(&[
        "Output of the command",
        "com.apple.TimeMachine.2026-12-31-101511.local",
    ]);
}

#[gpui_kit::test]
fn voiceover_reads_the_dialogs_and_the_messages(cx: &mut TestAppContext) {
    let mut app = TestApp::new(cx);
    app.press("cmd-,");
    app.expect_spoken(&[
        "The keys are \u{2318}+, \u{2318}\u{2212}, and \u{2318}0.",
        "Pumice plays the sound of the Finder.",
    ]);
    app.press("escape");
    app.wait_for_dialog();
    app.press("cmd-k");
    app.expect_spoken(&[
        "Pages, Commands, Symptoms, Tasks, Hidden settings",
        "Health, \u{2318}1",
    ]);
    app.press("escape");
    app.wait_for_dialog();
    app.show(Destination::Page(Page::StartupItems));
    app.press("down");
    app.press("space");
    app.expect_spoken(&[
        "Pumice cannot change this item",
        "macOS controls the login items. You can remove them in the Login Items settings.",
    ]);
}
