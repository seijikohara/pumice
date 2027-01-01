//! The search for build folders and for large files.

use std::path::PathBuf;

use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, ParentElement as _, PathPromptOptions,
    SharedString, Styled as _, Window,
    component::{
        ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _, StyledExt as _,
        alert::Alert,
        button::{Button, ButtonGroup},
        checkbox::Checkbox,
        h_flex, v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    text,
};
use pumice_core::{CARGO_TARGETS, LARGE_FILES, Level, Location, format_size};
use pumice_macos::FileQuery;

use super::DiskPage;
use crate::{
    assets::IconName,
    format,
    model::DiskActivity,
    settings::Settings,
    theme::BODY,
    ui::elements::{alert, caption, heading, icon_button, quiet_icon},
};

/// The limits for the search for large files, in bytes.
pub const MIN_SIZES: [u64; 4] = [100_000_000, 500_000_000, 1_000_000_000, 5_000_000_000];

/// What the app searches for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    CargoFolders,
    LargeFiles,
}

impl DiskPage {
    /// Asks for folders, and searches them.
    fn select_folders(&mut self, target: Target, window: &mut Window, cx: &mut Context<Self>) {
        let selection = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: true,
            prompt: Some("Search".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(folders))) = selection.await else {
                return;
            };
            // The window can be closed.
            let _ = this.update(cx, |this, cx| this.search(target, folders, cx));
        })
        .detach();
    }

    fn search(&mut self, target: Target, folders: Vec<PathBuf>, cx: &mut Context<Self>) {
        match target {
            Target::CargoFolders => {
                Settings::update(cx, |values| {
                    for folder in folders {
                        if !values.cargo_folders.contains(&folder) {
                            values.cargo_folders.push(folder);
                        }
                    }
                });
                self.search_cargo_folders(cx);
            }
            Target::LargeFiles => {
                let query = FileQuery {
                    min_size: self.min_size,
                    includes_apps: self.includes_apps,
                };
                self.model.update(cx, |model, cx| {
                    model.find_large_files(folders, query, cx);
                });
            }
        }
    }

    /// Searches the folders that the user selected earlier.
    fn search_cargo_folders(&mut self, cx: &mut Context<Self>) {
        let folders = Settings::get(cx).cargo_folders.clone();
        self.model
            .update(cx, |model, cx| model.find_cargo_targets(folders, cx));
    }

    pub(super) fn render_search(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        v_flex()
            .pt_8()
            .gap_1()
            .child(heading("Search for more"))
            .child(self.render_cargo_search(cx))
            .child(self.render_file_search(cx))
    }

    /// Returns whether a search for the items of a location runs, and whether the
    /// app can start another one.
    fn search_state(&self, location: &Location, cx: &Context<Self>) -> (bool, bool) {
        let activity = self.model.read(cx).disk().activity();
        let is_running = matches!(
            activity,
            Some(DiskActivity::Searching { location: other, .. }) if other.id == location.id
        );
        (is_running, activity.is_none())
    }

    /// Shows why the last search for the items of a location failed.
    fn render_failure(&self, location: &Location, cx: &Context<Self>) -> Option<Alert> {
        let reason = self.model.read(cx).disk().search_failure(location)?;
        Some(alert(
            "search-failure",
            IconName::CircleAlert,
            Level::Problem,
            reason.clone(),
            cx,
        ))
    }

    /// Shows why files can be missing in the result of the last search for large files.
    fn render_missing_files(&self, cx: &Context<Self>) -> Option<Alert> {
        let disk = self.model.read(cx).disk();
        let text = missing_files(disk.is_search_short(), disk.unreadable())?;
        Some(alert(
            "missing-files",
            IconName::CircleAlert,
            Level::Attention,
            text,
            cx,
        ))
    }

    fn render_cargo_search(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let folders = Settings::get(cx).cargo_folders.clone();
        let (is_running, can_start) = self.search_state(&CARGO_TARGETS, cx);
        let has_folders = !folders.is_empty();
        let list: Vec<_> = folders
            .into_iter()
            .enumerate()
            .map(|(index, folder)| {
                let text = format::path(&folder);
                h_flex()
                    .id(("folder", index))
                    .h_7()
                    .gap_1()
                    .child(quiet_icon(IconName::FolderOpen, cx).xsmall())
                    .child(caption(text.clone(), cx))
                    .child(
                        icon_button(
                            ("forget-folder", index),
                            IconName::X,
                            format!("Do not search {text}"),
                        )
                        .xsmall()
                        .on_click(move |_, _, cx| {
                            Settings::update(cx, |values| {
                                values.cargo_folders.retain(|other| *other != folder);
                            });
                        }),
                    )
            })
            .collect();
        row(
            "Build folders of Cargo",
            "Each Rust project keeps its compiled code in a folder with the name target.",
            self.render_failure(&CARGO_TARGETS, cx),
            h_flex()
                .gap_2()
                .when(has_folders, |this| {
                    this.child(
                        Button::new("search-cargo")
                            .outline()
                            .small()
                            .icon(IconName::Search)
                            .label("Search")
                            .loading(is_running)
                            .disabled(!can_start)
                            .on_click(cx.listener(|this, _, _, cx| this.search_cargo_folders(cx))),
                    )
                })
                .child(
                    Button::new("add-cargo-folder")
                        .outline()
                        .small()
                        .icon(IconName::FolderOpen)
                        .label(if has_folders {
                            "Add a folder…"
                        } else {
                            "Select a folder…"
                        })
                        .disabled(!can_start)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.select_folders(Target::CargoFolders, window, cx);
                        })),
                ),
            cx,
        )
        .children(list)
    }

    fn render_file_search(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (is_running, can_start) = self.search_state(&LARGE_FILES, cx);
        let sizes = ButtonGroup::new("min-size")
            .outline()
            .small()
            .children(MIN_SIZES.iter().map(|&size| {
                Button::new(SharedString::from(format!("min-size-{size}")))
                    .label(short_size(size))
                    .accessibility_label(format!("Files from {}", short_size(size)))
                    .selected(self.min_size == size)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.min_size = size;
                        cx.notify();
                    }))
            }));
        row(
            "Large files",
            "Your own files from this size. macOS can ask for permissions during the search.",
            self.render_failure(&LARGE_FILES, cx)
                .or_else(|| self.render_missing_files(cx)),
            h_flex()
                .flex_wrap()
                .gap_2()
                .child(sizes)
                .child(
                    Button::new("search-files")
                        .outline()
                        .small()
                        .icon(IconName::Search)
                        .label("Search the home folder")
                        .loading(is_running)
                        .disabled(!can_start)
                        .on_click(cx.listener(|this, _, _, cx| {
                            // No folder means the home folder.
                            this.search(Target::LargeFiles, Vec::new(), cx);
                        })),
                )
                .child(
                    Button::new("search-other-folder")
                        .outline()
                        .small()
                        .icon(IconName::FolderOpen)
                        .label("Select a folder…")
                        .disabled(!can_start)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.select_folders(Target::LargeFiles, window, cx);
                        })),
                ),
            cx,
        )
        .child(
            v_flex()
                .gap_0p5()
                .child(
                    Checkbox::new("include-app-files")
                        .label("Include the Library folder and hidden folders")
                        .checked(self.includes_apps)
                        .disabled(!can_start)
                        .on_change(cx.listener(|this, is_on: &bool, _, cx| {
                            this.includes_apps = *is_on;
                            cx.notify();
                        })),
                )
                .child(
                    caption(
                        "Pumice only shows these files and their apps. The files cannot move to the Trash.",
                        cx,
                    )
                    .pl_6(),
                ),
        )
    }
}

/// Explains why files can be missing in the result of a search for large files.
fn missing_files(is_short: bool, unreadable: u64) -> Option<String> {
    let limit = is_short.then(|| {
        "The search ended at its limit, so files are missing in the list. Select a folder to search a smaller part.".to_owned()
    });
    let closed = (unreadable > 0).then(|| {
        let folders = format::count(usize::try_from(unreadable).unwrap_or(usize::MAX), "folder");
        format!("Pumice could not read {folders}, so files can be missing in the list. Give Full Disk Access to Pumice, and search again.")
    });
    let texts: Vec<String> = limit.into_iter().chain(closed).collect();
    (!texts.is_empty()).then(|| texts.join(" "))
}

/// Returns a size without decimals, such as "1 GB".
fn short_size(size: u64) -> String {
    format_size(size).replace(".0 ", " ")
}

/// Shows a search with its explanation and its message above its buttons. The
/// message stays visible there if the row is at the end of the window.
fn row(
    title: &'static str,
    explanation: &'static str,
    message: Option<Alert>,
    buttons: impl IntoElement,
    cx: &Context<DiskPage>,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    v_flex()
        .id(title)
        .gap_2()
        .py_3()
        .border_t_1()
        .border_color(cx.theme().border)
        .child(
            v_flex()
                .gap_0p5()
                .child(div().text_size(BODY).font_medium().child(text!(title)))
                .child(caption(explanation, cx)),
        )
        .children(message)
        .child(buttons)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_reason_for_a_missing_file_is_visible() {
        assert_eq!(missing_files(false, 0), None);
        let limit = missing_files(true, 0).unwrap();
        assert!(limit.contains("at its limit") && !limit.contains("could not read"));
        let closed = missing_files(false, 1).unwrap();
        assert!(closed.starts_with("Pumice could not read 1 folder, so"));
        let both = missing_files(true, 2).unwrap();
        assert!(both.contains("at its limit") && both.contains("could not read 2 folders"));
    }
}
