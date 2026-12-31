//! The measured locations, and the items that the user selected.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use gpui_kit::SharedString;
use pumice_core::{APP_FILES, Control, Group, LOCATIONS, Location};
use pumice_macos::{FileSearch, Item, LocationReport};

/// The disk space that the app knows.
#[derive(Default)]
pub struct Disk {
    /// The reports in the order of their arrival.
    pub(super) reports: Vec<LocationReport>,
    selected: HashSet<PathBuf>,
    /// The size that fills the picture. It stays after a move to the Trash, so
    /// the layers above an empty place come down.
    scale: u64,
    pub(super) activity: Option<DiskActivity>,
    /// The time of the last complete measurement.
    pub(super) measured_at: Option<i64>,
    pub(super) moved: Option<Moved>,
    pub(super) failure: Option<SharedString>,
    /// The location whose items the last search could not find, and the reason.
    pub(super) search_failure: Option<(&'static Location, SharedString)>,
    /// Whether the last search for large files ended at a limit.
    is_search_short: bool,
    /// The number of folders that the last search for large files could not read.
    unreadable: u64,
}

/// What the app does with the disk now.
pub enum DiskActivity {
    /// The app measures these locations. A complete location leaves the list.
    Measuring {
        waiting: Vec<&'static Location>,
        control: Control,
    },
    /// The app searches folders for the items of a location.
    Searching {
        location: &'static Location,
        control: Control,
    },
    /// The app moves items to the Trash.
    Moving { count: usize },
}

/// The result of a move to the Trash.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Moved {
    pub count: usize,
    /// The size of the items in bytes.
    pub size: u64,
    /// The bytes that become free after the user empties the Trash.
    pub freed: u64,
    /// The explanation for each item that stayed.
    pub failures: Vec<SharedString>,
}

/// How many items of a location the user selected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Share {
    None,
    Some,
    All,
}

/// The selected items together.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Total {
    pub count: usize,
    pub size: u64,
    pub freed: u64,
}

impl Total {
    fn of<'a>(items: impl IntoIterator<Item = &'a Item>) -> Self {
        items.into_iter().fold(Self::default(), |total, item| {
            let usage = item.usage();
            Self {
                count: total.count + 1,
                size: total.size + usage.size,
                freed: total.freed + usage.freed,
            }
        })
    }

    /// Returns whether other files share a large part of the items. The disk then
    /// gets much less space than the size suggests.
    pub fn shares_space(&self) -> bool {
        // A quarter is large enough to surprise the user.
        self.freed < self.size / 4 * 3
    }
}

/// Returns the size of some locations in bytes. An item in two of them counts once. A
/// large file can also be a part of a cache that is one item.
fn size_of<'a>(reports: impl Iterator<Item = &'a LocationReport> + Clone) -> u64 {
    let sizes: u64 = reports.clone().map(|report| report.usage.size).sum();
    let items = reports.flat_map(|report| &report.items);
    let all: HashSet<&Path> = items.clone().map(Item::path).collect();
    let mut paths = HashSet::new();
    let repeated =
        items.filter(|item| is_in_folder(item.path(), &all) || !paths.insert(item.path()));
    let repeated: u64 = repeated.map(|item| item.usage().size).sum();
    sizes.saturating_sub(repeated)
}

/// Returns whether one of the folders contains the path.
fn is_in_folder(path: &Path, folders: &HashSet<&Path>) -> bool {
    path.ancestors()
        .skip(1)
        .any(|folder| folders.contains(folder))
}

impl Moved {
    pub(super) fn new(items: &[Item], failures: Vec<SharedString>) -> Self {
        let total = Total::of(items);
        Self {
            count: total.count,
            size: total.size,
            freed: total.freed,
            failures,
        }
    }
}

impl Disk {
    pub fn reports(&self) -> &[LocationReport] {
        &self.reports
    }

    pub fn report(&self, id: &str) -> Option<&LocationReport> {
        self.reports.iter().find(|report| report.location.id == id)
    }

    pub fn activity(&self) -> Option<&DiskActivity> {
        self.activity.as_ref()
    }

    pub fn measured_at(&self) -> Option<i64> {
        self.measured_at
    }

    pub fn moved(&self) -> Option<&Moved> {
        self.moved.as_ref()
    }

    pub fn failure(&self) -> Option<&SharedString> {
        self.failure.as_ref()
    }

    /// Returns why the last search for the items of a location failed.
    pub fn search_failure(&self, location: &Location) -> Option<&SharedString> {
        let (failed, reason) = self.search_failure.as_ref()?;
        (*failed == location).then_some(reason)
    }

    /// Returns the size of all locations in bytes.
    pub fn total(&self) -> u64 {
        size_of(self.reports.iter())
    }

    /// Returns the size of the locations of a group in bytes.
    pub fn group_total(&self, group: Group) -> u64 {
        let reports = self.reports.iter();
        size_of(reports.filter(move |report| report.location.group == group))
    }

    /// Returns the sizes of the locations on top of each other, for the picture.
    fn height(&self) -> u64 {
        self.reports.iter().map(|report| report.usage.size).sum()
    }

    /// Returns the part of the picture that a location fills, from 0 to 1.
    pub fn fraction(&self, report: &LocationReport) -> f32 {
        if self.scale == 0 {
            return 0.;
        }
        (report.usage.size as f64 / self.scale as f64) as f32
    }

    /// Returns the protected locations that the app did not read. macOS asks the
    /// user before the app reads them.
    pub fn protected(&self) -> impl Iterator<Item = &'static Location> {
        LOCATIONS
            .iter()
            .filter(|location| location.is_protected() && self.report(location.id).is_none())
    }

    /// Forgets all reports before a new measurement.
    pub(super) fn clear(&mut self) {
        *self = Self::default();
    }

    /// Adds a report, or replaces the earlier one of the same location.
    pub(super) fn add(&mut self, report: LocationReport) {
        if let Some(DiskActivity::Measuring { waiting, .. }) = &mut self.activity {
            waiting.retain(|location| location.id != report.location.id);
        }
        let position = self
            .reports
            .iter()
            .position(|other| other.location.id == report.location.id);
        match position {
            Some(position) => self.reports[position] = report,
            None => self.reports.push(report),
        }
        self.scale = self.scale.max(self.height());
        self.forget_missing();
    }

    /// Adds the result of a search for large files.
    pub(super) fn add_files(&mut self, search: FileSearch) {
        self.is_search_short = !search.is_complete;
        self.unreadable = search.unreadable;
        self.add(search.personal);
        match search.apps {
            Some(apps) => self.add(apps),
            None => self
                .reports
                .retain(|report| report.location.id != APP_FILES.id),
        }
    }

    /// Returns whether the last search for large files ended at a limit.
    pub fn is_search_short(&self) -> bool {
        self.is_search_short
    }

    /// Returns the number of folders that the last search for large files could not read.
    pub fn unreadable(&self) -> u64 {
        self.unreadable
    }

    /// Removes items that are in the Trash now, from each location that contains them.
    pub(super) fn remove(&mut self, moved: &[Item]) {
        let moved: HashSet<&Path> = moved.iter().map(Item::path).collect();
        for report in &mut self.reports {
            let usage = &mut report.usage;
            let had_items = !report.items.is_empty();
            report.items.retain(|item| {
                let stays = !moved.contains(item.path()) && !is_in_folder(item.path(), &moved);
                if !stays {
                    usage.size = usage.size.saturating_sub(item.usage().size);
                    usage.freed = usage.freed.saturating_sub(item.usage().freed);
                    usage.files = usage.files.saturating_sub(item.usage().files);
                }
                stays
            });
            if had_items && report.items.is_empty() {
                usage.size = 0;
            }
        }
        self.forget_missing();
    }

    /// Removes the selection of items that no report contains.
    fn forget_missing(&mut self) {
        let known: HashSet<PathBuf> = self.items().map(|item| item.path().to_owned()).collect();
        self.selected.retain(|path| known.contains(path));
    }

    fn items(&self) -> impl Iterator<Item = &Item> {
        self.reports.iter().flat_map(|report| &report.items)
    }

    /// Returns each removable file once. A downloaded installer can also be a large
    /// file.
    fn removable_items(&self) -> impl Iterator<Item = &Item> {
        let mut paths = HashSet::new();
        self.items()
            .filter(move |item| item.can_trash() && paths.insert(item.path()))
    }

    pub fn is_selected(&self, item: &Item) -> bool {
        self.selected.contains(item.path())
    }

    /// Returns how many of the removable items of a location are selected.
    pub fn share(&self, report: &LocationReport) -> Share {
        let removable = report.items.iter().filter(|item| item.can_trash());
        let (count, selected) = removable.fold((0, 0), |(count, selected), item| {
            (count + 1, selected + usize::from(self.is_selected(item)))
        });
        match selected {
            0 => Share::None,
            _ if selected == count => Share::All,
            _ => Share::Some,
        }
    }

    pub(super) fn select(&mut self, items: &[Item], is_selected: bool) {
        for item in items.iter().filter(|item| item.can_trash()) {
            if is_selected {
                self.selected.insert(item.path().to_owned());
            } else {
                self.selected.remove(item.path());
            }
        }
    }

    pub fn selection(&self) -> Vec<Item> {
        self.removable_items()
            .filter(|item| self.is_selected(item))
            .cloned()
            .collect()
    }

    pub fn selected_total(&self) -> Total {
        Total::of(self.removable_items().filter(|item| self.is_selected(item)))
    }
}

#[cfg(test)]
mod tests {
    use pumice_core::location;
    use pumice_macos::{LocationState, Usage};

    use super::*;

    fn report(id: &str, sizes: &[u64]) -> LocationReport {
        let location = location(id).unwrap();
        let items = sizes.iter().enumerate().map(|(index, &size)| {
            let usage = Usage {
                size,
                freed: size / 2,
                ..Usage::default()
            };
            Item::invented(location, format!("/{id}/{index}").into(), usage)
        });
        LocationReport {
            location,
            state: LocationState::Complete,
            items: items.collect(),
            usage: Usage {
                size: sizes.iter().sum(),
                ..Usage::default()
            },
        }
    }

    #[test]
    fn a_removed_item_leaves_an_empty_place() {
        let mut disk = Disk::default();
        disk.add(report("npm", &[60]));
        disk.add(report("logs", &[30, 10]));
        assert_eq!(disk.fraction(&disk.reports[0]), 0.6);
        let items = disk.reports[1].items.clone();
        disk.select(&items[..1], true);
        assert_eq!(disk.share(&disk.reports[1]), Share::Some);
        assert_eq!(disk.selected_total().size, 30);
        disk.remove(&items[..1]);
        assert_eq!(disk.total(), 70);
        assert_eq!(disk.fraction(&disk.reports[1]), 0.1);
        assert_eq!(disk.fraction(&disk.reports[0]), 0.6);
        assert!(disk.selection().is_empty());
        // A second removal of the same item has no effect.
        disk.remove(&items[..1]);
        assert_eq!(disk.total(), 70);
    }

    #[test]
    fn only_items_for_the_trash_are_selectable() {
        let mut disk = Disk::default();
        disk.add(report("go-build", &[10]));
        disk.add(report("logs", &[10, 20]));
        for report in disk.reports.clone() {
            disk.select(&report.items, true);
        }
        assert_eq!(disk.share(&disk.reports[0]), Share::None);
        assert_eq!(disk.share(&disk.reports[1]), Share::All);
        assert_eq!(
            disk.selected_total(),
            Total {
                count: 2,
                size: 30,
                freed: 15
            }
        );
        assert!(disk.selected_total().shares_space());
    }

    #[test]
    fn a_file_in_two_locations_counts_once() {
        let mut disk = Disk::default();
        let usage = |size| Usage {
            size,
            ..Usage::default()
        };
        for (id, sizes) in [
            ("installers", &[50, 10][..]),
            ("large-files", &[50, 40][..]),
        ] {
            let location = location(id).unwrap();
            let mut report = report(id, sizes);
            report.items[0] = Item::invented(location, "/Downloads/editor.dmg".into(), usage(50));
            disk.add(report);
        }
        assert_eq!(disk.total(), 100);
        assert_eq!(disk.group_total(Group::Personal), 100);
        let first = disk.reports[0].items[..1].to_vec();
        disk.select(&first, true);
        assert_eq!(disk.share(&disk.reports[1]), Share::Some);
        assert_eq!(disk.selection().len(), 1);
        assert_eq!(disk.selected_total().size, 50);
        disk.remove(&first);
        assert_eq!(disk.total(), 50);
        assert!(disk.selection().is_empty());
        assert!(disk.reports.iter().all(|report| report.items.len() == 1));
    }

    #[test]
    fn a_file_in_an_item_of_another_location_counts_once() {
        let mut disk = Disk::default();
        let usage = Usage {
            size: 40,
            ..Usage::default()
        };
        let mut apps = report("app-files", &[40, 10]);
        let location = apps.location;
        apps.items[0] = Item::invented(location, "/npm/0/files/large".into(), usage);
        disk.add(apps);
        disk.add(report("npm", &[60]));
        assert_eq!(disk.total(), 70);
        let cache = disk.reports[1].items.clone();
        disk.select(&cache, true);
        disk.remove(&cache);
        assert_eq!(disk.total(), 10);
        assert_eq!(disk.reports[0].items.len(), 1);
    }

    #[test]
    fn only_the_item_for_the_trash_is_in_the_selection() {
        let mut disk = Disk::default();
        for id in ["app-files", "logs"] {
            let mut report = report(id, &[10]);
            let usage = report.items[0].usage();
            report.items[0] = Item::invented(report.location, "/Library/file".into(), usage);
            disk.add(report);
        }
        let logs = disk.reports[1].items.clone();
        disk.select(&logs, true);
        let selection = disk.selection();
        assert_eq!(selection.len(), 1);
        assert_eq!(selection[0].location().id, "logs");
    }

    #[test]
    fn a_search_replaces_the_files_of_the_earlier_search() {
        let mut disk = Disk::default();
        let search = |apps, is_complete| FileSearch {
            personal: report("large-files", &[10]),
            apps,
            is_complete,
            unreadable: u64::from(!is_complete),
        };
        disk.add_files(search(Some(report("app-files", &[20])), false));
        assert_eq!(disk.total(), 30);
        assert!(disk.is_search_short());
        assert_eq!(disk.unreadable(), 1);
        disk.add_files(search(None, true));
        assert_eq!(disk.total(), 10);
        assert!(disk.report("app-files").is_none() && !disk.is_search_short());
        assert_eq!(disk.unreadable(), 0);
    }

    #[test]
    fn a_new_report_replaces_the_earlier_one() {
        let mut disk = Disk::default();
        disk.add(report("logs", &[10, 20]));
        let items = disk.reports[0].items.clone();
        disk.select(&items, true);
        disk.add(report("logs", &[10]));
        assert_eq!(disk.reports.len(), 1);
        assert_eq!(disk.selection().len(), 1);
    }

    #[test]
    fn a_protected_location_waits_for_the_user() {
        let mut disk = Disk::default();
        let ids = |disk: &Disk| {
            disk.protected()
                .map(|location| location.id)
                .collect::<Vec<_>>()
        };
        assert!(ids(&disk).contains(&"trash"));
        disk.add(report("trash", &[1]));
        assert!(!ids(&disk).contains(&"trash"));
        assert!(!ids(&disk).contains(&"npm"));
    }
}
