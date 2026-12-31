//! The disk space: a picture of the measured folders, and the items that can
//! move to the Trash.

mod layers;
mod list;
mod search;
mod start;

use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
};

use gpui_kit::{
    App, Context, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, ScrollHandle, SharedString, Styled as _, Subscription, Window,
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _, StyledExt as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        spinner::Spinner,
        v_flex,
    },
    div,
    prelude::FluentBuilder as _,
};
use pumice_core::{Access, LOCATIONS, Location, Recovery, format_size};
use pumice_macos::Item;

use self::layers::Layers;
use crate::{
    actions::{MoveToTrash, WINDOW_CONTEXT, dispatch},
    assets::IconName,
    format,
    model::{DiskActivity, Model, Total},
    theme::{BODY, is_narrow},
    ui::{
        dialogs::Confirmation,
        elements::{caption, scroll_area},
        notices,
        system::System,
    },
};

/// The names of the selected items that a dialog lists.
const NAMED_ITEMS: usize = 8;

/// The permissions for the protected folders, and how the user gives them.
const PERMISSIONS: [(Access, &str); 2] = [
    (
        Access::Question,
        "macOS asks for your permission when Pumice reads these folders.",
    ),
    (
        Access::FullDisk,
        "macOS does not ask for these folders. Give Full Disk Access to Pumice in the System Settings first.",
    ),
];

pub struct DiskPage {
    model: Entity<Model>,
    layers: Layers,
    /// The protected locations that the first measurement includes.
    protected: HashSet<&'static str>,
    /// The locations whose items are visible.
    open: HashSet<&'static str>,
    /// The number of visible items of a location with many items.
    limits: HashMap<&'static str, usize>,
    /// The positions of the locations in the list.
    positions: HashMap<&'static str, usize>,
    /// The smallest file that a search finds, in bytes.
    min_size: u64,
    /// Whether a search also shows the large files of apps and tools.
    includes_apps: bool,
    /// Whether the last drawing had no space for all columns.
    is_narrow: bool,
    scroll: ScrollHandle,
    focus: FocusHandle,
    _refresh: Subscription,
}

impl Focusable for DiskPage {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl DiskPage {
    pub fn new(model: Entity<Model>, cx: &mut Context<Self>) -> Self {
        let refresh = cx.observe(&model, |this, model, cx| {
            this.layers.follow(model.read(cx).disk());
            cx.notify();
        });
        Self {
            model,
            layers: Layers::default(),
            protected: HashSet::new(),
            open: HashSet::new(),
            limits: HashMap::new(),
            positions: HashMap::new(),
            min_size: search::MIN_SIZES[1],
            includes_apps: false,
            is_narrow: false,
            scroll: ScrollHandle::new(),
            focus: cx.focus_handle(),
            _refresh: refresh,
        }
    }

    /// Measures the folders. The first measurement reads the selected protected
    /// folders, a later one reads the same folders again.
    pub fn measure(&mut self, cx: &mut Context<Self>) {
        let protected: Vec<&'static Location> = LOCATIONS
            .iter()
            .filter(|location| self.protected.contains(location.id))
            .collect();
        self.model
            .update(cx, |model, cx| model.measure_all(&protected, cx));
    }

    /// Asks before the selected items move to the Trash.
    pub fn confirm_trash(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let model = self.model.read(cx);
        let disk = model.disk();
        if disk.activity().is_some() {
            return;
        }
        let items = disk.selection();
        let total = disk.selected_total();
        if items.is_empty() {
            notices::inform("Select the items first", window, cx);
            return;
        }
        let mut names: Vec<String> = items
            .iter()
            .take(NAMED_ITEMS)
            .map(|item| format::path(item.path()))
            .collect();
        if items.len() > NAMED_ITEMS {
            let others = items.len() - NAMED_ITEMS;
            names.push(format!("and {}", format::count(others, "other item")));
        }
        let count = format::count(items.len(), "item");
        let mut dialog = Confirmation::new(
            format!(
                "Move {count} with {} to the Trash?",
                format_size(total.size)
            ),
            "Move to the Trash",
        )
        .text(names.join("\n"));
        for (name, text) in consequences(&items, total) {
            dialog = dialog.fact(name, text);
        }
        let model = self.model.clone();
        dialog.open(
            move |cx| model.update(cx, |model, cx| model.trash_selection(cx)),
            window,
            cx,
        );
    }

    /// Returns what the measurement does, or when it ended.
    fn measurement_state(&self, cx: &App) -> SharedString {
        let disk = self.model.read(cx).disk();
        match (disk.activity(), disk.measured_at()) {
            (Some(DiskActivity::Measuring { waiting, .. }), _) => {
                format!("{} left to measure", format::count(waiting.len(), "folder")).into()
            }
            (_, Some(time)) => format!("Measured at {}", format::time_of_day(time)).into(),
            (_, None) => "in the search results".into(),
        }
    }

    /// Shows the selected items together, with the button that moves them.
    fn render_selection(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let disk = self.model.read(cx).disk();
        let total = disk.selected_total();
        let moving = match disk.activity() {
            Some(DiskActivity::Moving { count }) => Some(*count),
            _ => None,
        };
        if total.count == 0 {
            return None;
        }
        let theme = cx.theme();
        let bar = h_flex()
            .flex_none()
            .w_full()
            .min_h_12()
            .gap_3()
            .px_6()
            .py_2()
            .border_t_1()
            .border_l_1()
            .border_color(theme.border)
            .bg(theme.sidebar)
            .text_size(BODY);
        if let Some(count) = moving {
            return Some(bar.child(Spinner::new().small()).child(format!(
                "Moving {} to the Trash…",
                format::count(count, "item")
            )));
        }
        let size = format_size(total.size);
        let is_scanning = disk.activity().is_some();
        Some(
            bar.child(
                div()
                    .font_medium()
                    .child(format!("{} selected", format::count(total.count, "item"))),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .when(total.shares_space(), |this| {
                        this.child(caption(
                            format!("Only {} become free", format_size(total.freed)),
                            cx,
                        ))
                    }),
            )
            .child(
                Button::new("clear-selection")
                    .ghost()
                    .small()
                    .label("Clear")
                    .accessibility_label("Clear the selection")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.model.update(cx, |model, cx| {
                            let items = model.disk().selection();
                            model.select_items(&items, false, cx);
                        });
                    })),
            )
            .child(
                Button::new("move-to-trash")
                    .primary()
                    .small()
                    .icon(IconName::Trash)
                    .label(format!("Move {size} to the Trash…"))
                    .disabled(is_scanning)
                    .tooltip_with_action(
                        "Move the selected items to the Trash",
                        &MoveToTrash,
                        Some(WINDOW_CONTEXT),
                    )
                    .on_click(dispatch(MoveToTrash)),
            ),
        )
    }
}

/// Returns what a move of the items to the Trash means for the user.
fn consequences(items: &[Item], total: Total) -> Vec<(&'static str, String)> {
    let mut locations: Vec<&'static Location> = Vec::new();
    for item in items {
        if !locations.contains(&item.location()) {
            locations.push(item.location());
        }
    }
    let with = |recovery: Recovery| {
        let locations = locations.iter();
        locations.filter(move |location| location.recovery == recovery)
    };
    let titles = |recovery: Recovery| {
        let titles: Vec<&str> = with(recovery).map(|location| location.title).collect();
        titles.join(", ")
    };
    let (automatic, never) = (titles(Recovery::Automatic), titles(Recovery::Never));
    let mut facts = Vec::new();
    if !never.is_empty() {
        facts.push((
            "You lose",
            format!("{never}. Nothing creates this data again after you empty the Trash."),
        ));
    }
    facts.extend(with(Recovery::Partial).map(|location| {
        (
            "Partly returns",
            format!("{}. {}", location.title, location.effect),
        )
    }));
    if !automatic.is_empty() {
        facts.push((
            "Returns",
            format!(
                "{automatic}. Your tools create or download this data again when they need it."
            ),
        ));
    }
    let in_cloud = items.iter().filter(|item| item.is_in_cloud()).count();
    if in_cloud > 0 {
        facts.push((
            "iCloud",
            format!(
                "iCloud synchronizes {} of this selection. A synchronized item also disappears from your other devices.",
                format::count(in_cloud, "item")
            ),
        ));
    }
    let space = if total.shares_space() {
        format!(
            "{} become free after you empty the Trash. Other files use the same blocks as these items, so this is less than their size.",
            format_size(total.freed)
        )
    } else {
        "The free space grows after you empty the Trash.".to_owned()
    };
    facts.push(("Space", space));
    facts.push((
        "To return",
        "Open the history, and select Undo or Put back. This works until you empty the Trash."
            .to_owned(),
    ));
    facts
}

/// Returns the button that opens the settings for Full Disk Access.
fn access_button(id: &'static str) -> Button {
    Button::new(id)
        .outline()
        .small()
        .icon(IconName::ExternalLink)
        .label(System::FullDiskAccessSettings.label())
        .on_click(|_, _, cx| System::FullDiskAccessSettings.open(cx))
}

/// Returns the folder that contains the removed files of the user.
fn trash_folder() -> PathBuf {
    std::env::home_dir().unwrap_or_default().join(".Trash")
}

impl Render for DiskPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.is_narrow = is_narrow(window);
        let disk = self.model.read(cx).disk();
        let has_content = !disk.reports().is_empty() || disk.activity().is_some();
        let page = div().size_full().track_focus(&self.focus);
        if !has_content {
            let (start, search) = (self.render_start(cx), self.render_search(cx));
            return page.child(scroll_area("disk-start", &self.scroll, |area| {
                area.child(start).child(div().px_6().pb_6().child(search))
            }));
        }
        let layers = self.render_layers(window, cx);
        page.child(
            h_flex().size_full().items_stretch().child(layers).child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .child(div().flex_1().min_h_0().child(self.render_list(cx)))
                    .children(self.render_selection(cx)),
            ),
        )
    }
}

#[cfg(test)]
mod tests {
    use pumice_core::location;
    use pumice_macos::Usage;

    use super::*;

    #[test]
    fn the_confirmation_names_each_loss() {
        let item = |id: &str| {
            let location = location(id).unwrap();
            Item::invented(location, format!("/{id}").into(), Usage::default())
        };
        let text = |items: &[Item], name: &str| {
            let facts = consequences(items, Total::default()).into_iter();
            let texts: Vec<String> = facts
                .filter(|(other, _)| *other == name)
                .map(|(_, text)| text)
                .collect();
            texts.join("\n")
        };
        let items = [
            item("npm"),
            item("xcode-ios-device-support"),
            item("large-files").with_cloud(true),
        ];
        assert!(text(&items, "Returns").starts_with("npm cache. "));
        assert!(text(&items, "Partly returns").contains("do not return"));
        assert!(text(&items, "You lose").starts_with("Large files. "));
        assert!(text(&items, "iCloud").contains("1 item"));
        assert_eq!(text(&items[..1], "iCloud"), "");
        assert_eq!(text(&items[..1], "You lose"), "");
    }
}
