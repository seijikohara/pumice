//! The list of all commands and places that a user can search.

use gpui_kit::{Action, App, Context, Entity, Window};
use pumice_core::{Area, SETTINGS, SYMPTOMS, TASKS};

use super::{
    Shell,
    palette::{self, Entry},
};
use crate::{
    actions::{
        About, Find, LargerText, Measure, MoveToTrash, Refresh, ResetHiddenSettings, ResetTextSize,
        ShowDiskSpace, ShowHealth, ShowHiddenSettings, ShowHistory, ShowSettings, ShowStartupItems,
        ShowSymptoms, SmallerText,
    },
    assets::IconName,
    model::{Destination, Model, Page},
};

impl Shell {
    pub(super) fn show_commands(&self, window: &mut Window, cx: &mut Context<Self>) {
        let entries = entries(self.model());
        palette::open(
            "Search commands, symptoms, and settings",
            entries,
            window,
            cx,
        );
    }
}

fn entries(model: &Entity<Model>) -> Vec<Entry> {
    fn command(icon: IconName, label: &'static str, action: impl Action) -> Entry {
        Entry::action("Commands", icon, label, action)
    }
    fn page(page: Page, action: impl Action) -> Entry {
        Entry::action("Pages", page.icon(), page.label(), action)
    }
    let show = |destination: Destination| {
        let model = model.clone();
        move |_: &mut Window, cx: &mut App| {
            model.update(cx, |model, cx| model.show(destination, cx));
        }
    };
    let mut entries = vec![
        page(Page::Health, ShowHealth),
        page(Page::Symptoms, ShowSymptoms),
        page(Page::DiskSpace, ShowDiskSpace),
        page(Page::HiddenSettings, ShowHiddenSettings),
        page(Page::StartupItems, ShowStartupItems),
        page(Page::History, ShowHistory),
        command(IconName::Layers, "Measure the disk space", Measure),
        command(
            IconName::Trash,
            "Move the selection to the Trash",
            MoveToTrash,
        ),
        command(
            IconName::Undo2,
            "Reset all hidden settings",
            ResetHiddenSettings,
        ),
        command(IconName::RefreshCw, "Refresh the page", Refresh),
        command(IconName::Search, "Find on the page", Find),
        command(IconName::SlidersHorizontal, "Settings", ShowSettings),
        command(IconName::Command, "Larger text", LargerText),
        command(IconName::Command, "Smaller text", SmallerText),
        command(IconName::Command, "Original text size", ResetTextSize),
        command(IconName::Command, "About Pumice", About),
    ];
    entries.extend(SYMPTOMS.iter().map(|symptom| {
        let destination = Destination::Symptom(symptom.id);
        Entry::call(
            "Symptoms",
            IconName::Stethoscope,
            symptom.title,
            show(destination),
        )
    }));
    entries.extend(TASKS.iter().map(|task| {
        let destination = Destination::Task(task.id);
        Entry::call("Tasks", IconName::Wrench, task.title, show(destination))
    }));
    entries.extend(SETTINGS.iter().map(|setting| {
        let destination = Destination::Setting(setting.id);
        Entry::call(
            "Hidden settings",
            IconName::SlidersHorizontal,
            setting.title,
            show(destination),
        )
        .detail(area_label(setting.area))
    }));
    entries
}

/// Returns the name of a part of macOS.
pub fn area_label(area: Area) -> &'static str {
    match area {
        Area::Finder => "Finder",
        Area::Dock => "Dock",
        Area::Screenshots => "Screenshots",
        Area::Keyboard => "Keyboard",
        Area::MenuBar => "Menu bar",
        Area::Windows => "Windows",
    }
}
