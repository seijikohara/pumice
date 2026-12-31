//! Finds the items that use disk space.

use std::{
    cmp::Reverse,
    collections::HashMap,
    fs::{self, File, Metadata},
    io,
    os::unix::fs::MetadataExt as _,
    path::{Path, PathBuf},
    time::Duration,
};

use pumice_core::{
    APP_FILES, CARGO_TARGETS, Control, Error, Group, LARGE_FILES, LOCATIONS, Location, Parts,
    Removal,
};

use crate::{
    boundary::{
        app_name, has_extension, is_app_data, is_hidden, is_in_cloud, is_library, is_package,
        owner, package_of, reason_against_part, reason_against_search, untouchable_folders,
    },
    folder::{
        Content, ContentReader, EntryKind, FolderEntry, FolderReader, open_folder, private_size,
    },
    parallel::{self, Deadline},
    usage::{Tally, Usage, measure},
};

/// A file that marks a folder as a cache. Cargo writes it.
/// See <https://bford.info/cachedir/>.
const CACHE_MARK: &str = "CACHEDIR.TAG";
const CARGO_MANIFEST: &str = "Cargo.toml";
const CARGO_TARGET: &str = "target";
const NODE_MODULES: &str = "node_modules";
const GIT_DATA: &str = ".git";
const LIBRARY: &str = "Library";
/// Files that the Finder writes into a folder.
const FINDER_FILES: [&str; 2] = [".DS_Store", ".localized"];

/// Identifies a file or a folder, also after a new name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Identity {
    device: u64,
    pub file: u64,
}

impl From<&Metadata> for Identity {
    fn from(metadata: &Metadata) -> Self {
        Self {
            device: metadata.dev(),
            file: metadata.ino(),
        }
    }
}

/// A file or a folder that uses disk space.
///
/// Only a scan creates an item, so Pumice cannot move another file to the Trash.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    location: &'static Location,
    path: PathBuf,
    usage: Usage,
    identity: Identity,
    is_in_cloud: bool,
    owner: Option<String>,
}

impl Item {
    /// Returns the location that contains the item.
    pub fn location(&self) -> &'static Location {
        self.location
    }

    /// Returns the path.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Returns the disk space.
    pub fn usage(&self) -> Usage {
        self.usage
    }

    /// Returns whether iCloud synchronizes the item. After a move to the Trash, the
    /// item also disappears from the other devices of the user.
    pub fn is_in_cloud(&self) -> bool {
        self.is_in_cloud
    }

    /// Returns the name of the app or the tool that the item belongs to. Only the
    /// items of `APP_FILES` have an owner.
    pub fn owner(&self) -> Option<&str> {
        self.owner.as_deref()
    }

    /// Returns whether Pumice can move the item to the Trash.
    pub fn can_trash(&self) -> bool {
        self.location.removal == Removal::Trash
    }

    /// Creates an item without a file. The identity matches no real file, so
    /// Pumice cannot move such an item to the Trash.
    #[cfg(feature = "testing")]
    pub fn invented(location: &'static Location, path: PathBuf, usage: Usage) -> Self {
        Self {
            location,
            path,
            usage,
            identity: Identity { device: 0, file: 0 },
            is_in_cloud: false,
            owner: None,
        }
    }

    /// Returns the item with the given owner.
    #[cfg(feature = "testing")]
    pub fn with_owner(self, owner: &str) -> Self {
        Self {
            owner: Some(owner.to_owned()),
            ..self
        }
    }

    /// Returns the item with the given state in iCloud.
    #[cfg(feature = "testing")]
    pub fn with_cloud(self, is_in_cloud: bool) -> Self {
        Self {
            is_in_cloud,
            ..self
        }
    }

    pub(crate) fn identity(&self) -> Identity {
        self.identity
    }

    /// Creates an item for a file that another module found.
    pub(crate) fn from_file(location: &'static Location, path: PathBuf) -> io::Result<Self> {
        let metadata = fs::symlink_metadata(&path)?;
        let mut tally = Tally::default();
        let folder = open_folder(path.parent().unwrap_or(&path))?;
        let entry = FolderReader::new()
            .read(&folder)?
            .into_iter()
            .find(|entry| Some(entry.name.as_os_str()) == path.file_name())
            .ok_or(io::ErrorKind::NotFound)?;
        tally.add(&entry, || private_size(&folder, &entry.name));
        Ok(Self {
            location,
            path,
            usage: tally.usage(),
            identity: Identity::from(&metadata),
            is_in_cloud: false,
            owner: None,
        })
    }
}

/// Whether a scan could read a location.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LocationState {
    /// The folder does not exist. The user does not have its app or tool.
    Missing,
    /// The scan read the folder. [`Usage::unreadable`] counts closed subfolders.
    Complete,
    /// macOS denied the access. The user can give Full Disk Access to Pumice.
    Denied,
    /// The folder is a symbolic link, or a part of its path is one. Pumice does not
    /// touch the target.
    Linked,
    /// Another error of the file system.
    Failed(String),
}

impl From<io::Error> for LocationState {
    fn from(error: io::Error) -> Self {
        match (error.kind(), error.raw_os_error()) {
            (io::ErrorKind::NotFound, _) => Self::Missing,
            (io::ErrorKind::PermissionDenied, _) => Self::Denied,
            (_, Some(libc::ELOOP | libc::ENOTDIR)) => Self::Linked,
            _ => Self::Failed(error.to_string()),
        }
    }
}

/// The result of the scan of a location.
#[derive(Clone, Debug, PartialEq)]
pub struct LocationReport {
    /// The location.
    pub location: &'static Location,
    /// Whether the scan could read it.
    pub state: LocationState,
    /// The items. The largest is the first.
    pub items: Vec<Item>,
    /// The space of all items together. The sum of the items can be larger, because
    /// items can share blocks.
    pub usage: Usage,
}

impl LocationReport {
    fn empty(location: &'static Location, state: LocationState) -> Self {
        Self {
            location,
            state,
            items: Vec::new(),
            usage: Usage::default(),
        }
    }

    fn new(location: &'static Location, found: Vec<MeasuredItem>, unreadable: Tally) -> Self {
        let mut total = unreadable;
        let mut items: Vec<Item> = found
            .into_iter()
            .map(|(path, identity, tally)| {
                total.merge(tally.clone());
                Item {
                    location,
                    path,
                    usage: tally.usage(),
                    identity,
                    is_in_cloud: false,
                    owner: None,
                }
            })
            .filter(|item| item.usage.size > 0 || item.usage.unreadable > 0)
            .collect();
        if location.group == Group::Personal {
            for item in &mut items {
                item.is_in_cloud = is_in_cloud(&item.path);
            }
        }
        items.sort_by(|a, b| {
            (b.usage.size, a.path.as_path()).cmp(&(a.usage.size, b.path.as_path()))
        });
        Self {
            location,
            state: LocationState::Complete,
            items,
            usage: total.usage(),
        }
    }
}

/// The files that a search looks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileQuery {
    /// The size of the smallest file in bytes.
    pub min_size: u64,
    /// Whether the search also reads the Library folder and hidden folders.
    pub includes_apps: bool,
}

/// The result of a search for large files.
#[derive(Clone, Debug, PartialEq)]
pub struct FileSearch {
    /// The files of the user.
    pub personal: LocationReport,
    /// The files of apps and tools, if the search included them. Pumice only shows
    /// them.
    pub apps: Option<LocationReport>,
    /// Whether the search read all folders. A search ends at a limit of its time and
    /// of its number of files.
    pub is_complete: bool,
    /// The number of folders that macOS did not let Pumice read. Their files are not in
    /// the reports.
    pub unreadable: u64,
}

/// The limits of a search for large files. The Library folder can contain some
/// million files, so the time and the memory need a limit.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Limits {
    /// The time for the search and for the measurement of the packages.
    pub time: Duration,
    /// The number of files in each report. The largest files stay.
    pub files: usize,
    /// The number of packages that the search measures.
    pub packages: usize,
}

/// An item with its space on the disk.
type MeasuredItem = (PathBuf, Identity, Tally);

/// The items that a scan found. The scan measures the folders later.
#[derive(Default)]
struct Found {
    files: Vec<MeasuredItem>,
    folders: Vec<(PathBuf, Identity)>,
    unreadable: Tally,
    /// Whether a limit removed items.
    is_shortened: bool,
}

impl Found {
    fn add_file(&mut self, path: PathBuf, device: u64, entry: &FolderEntry, folder: &File) {
        let mut tally = Tally::default();
        tally.add(entry, || private_size(folder, &entry.name));
        let file = entry.file_id;
        self.files.push((path, Identity { device, file }, tally));
    }

    fn report(
        mut self,
        location: &'static Location,
        control: &Control,
    ) -> Result<LocationReport, Error> {
        self.measure_folders(0, control, &Deadline::default())?;
        Ok(LocationReport::new(location, self.files, self.unreadable))
    }

    /// Measures the folders, and adds them to the files. Folders below the minimum size
    /// disappear, and folders without a complete size after the deadline too. Returns
    /// the number of closed subfolders.
    fn measure_folders(
        &mut self,
        min_size: u64,
        control: &Control,
        deadline: &Deadline,
    ) -> Result<u64, Error> {
        let folders = std::mem::take(&mut self.folders);
        let paths = folders.iter().map(|(path, _)| path.clone()).collect();
        let tallies = measure(paths, control, deadline)?;
        let unreadable = tallies
            .iter()
            .cloned()
            .map(|tally| tally.usage().unreadable);
        let unreadable = unreadable.sum();
        self.files.extend(
            folders
                .into_iter()
                .zip(tallies)
                .map(|((path, identity), tally)| (path, identity, tally))
                .filter(|(.., tally)| !tally.is_partial())
                .filter(|(.., tally)| min_size == 0 || tally.clone().usage().size >= min_size),
        );
        Ok(unreadable)
    }

    /// Separates the files of the user from the files of apps and tools. Only the
    /// largest files of both groups stay.
    fn split(
        &mut self,
        limit: usize,
        belongs_to_app: impl Fn(&Path) -> bool,
    ) -> (Vec<MeasuredItem>, Vec<MeasuredItem>) {
        let files = std::mem::take(&mut self.files);
        let (mut apps, mut personal): (Vec<_>, Vec<_>) = files
            .into_iter()
            .partition(|(path, ..)| belongs_to_app(path));
        for files in [&mut apps, &mut personal] {
            if files.len() > limit {
                files.sort_by_cached_key(|(.., tally)| Reverse(tally.clone().usage().size));
                files.truncate(limit);
                self.is_shortened = true;
            }
        }
        (personal, apps)
    }

    /// Removes the smallest files while a thread searches, so the memory stays small.
    fn shorten(&mut self, limits: Limits, belongs_to_app: impl Fn(&Path) -> bool) {
        // Each of the two groups can have the full number of files.
        if self.files.len() > 4 * limits.files {
            let (personal, apps) = self.split(limits.files, belongs_to_app);
            self.files = personal;
            self.files.extend(apps);
        }
        if self.folders.len() > limits.packages {
            self.folders.truncate(limits.packages);
            self.is_shortened = true;
        }
    }
}

/// Measures a location of the catalog. Other locations count as missing, because
/// [`find_cargo_targets`] and [`find_large_files`] search for their items.
pub(crate) fn scan(
    home: &Path,
    location: &'static Location,
    control: &Control,
) -> Result<LocationReport, Error> {
    if !LOCATIONS.contains(location) {
        return Ok(LocationReport::empty(location, LocationState::Missing));
    }
    let root = home.join(location.path);
    match content(&root, control)?.map(|content| list(&root, content, location.parts)) {
        Ok(found) => found.report(location, control),
        Err(error) => Ok(LocationReport::empty(location, error.into())),
    }
}

/// Reads one folder. A cancellation also works while macOS asks the user.
fn content(folder: &Path, control: &Control) -> Result<io::Result<Content>, Error> {
    let results = parallel::run(
        vec![folder.to_owned()],
        control,
        &Deadline::default(),
        |path: &PathBuf, reader: &mut ContentReader| reader.read(path),
        |_, content, result: &mut Option<io::Result<Content>>, _| *result = Some(content),
    )?;
    let content = results.states.into_iter().flatten().next();
    Ok(content.unwrap_or_else(|| Err(io::ErrorKind::Interrupted.into())))
}

/// Lists the parts of a location.
fn list(root: &Path, content: Content, parts: Parts) -> Found {
    let Content {
        folder,
        entries,
        device,
        file_id,
    } = content;
    let mut found = Found::default();
    if parts == Parts::Whole {
        let file = file_id;
        let identity = Identity { device, file };
        found.folders.push((root.to_owned(), identity));
        return found;
    }
    for entry in entries {
        let is_part = match parts {
            Parts::Whole => false,
            Parts::Children { except } => !except
                .iter()
                .chain(&FINDER_FILES)
                .any(|name| entry.name == *name),
            Parts::Files { extensions } => {
                entry.kind == EntryKind::File && has_extension(&entry.name, extensions)
            }
            Parts::Named { starts } => {
                entry.kind == EntryKind::Folder
                    && starts
                        .iter()
                        .any(|start| entry.name.as_encoded_bytes().starts_with(start.as_bytes()))
            }
        };
        if !is_part || entry.is_mount_point || entry.is_dataless {
            continue;
        }
        let path = root.join(&entry.name);
        match entry.kind {
            EntryKind::File => found.add_file(path, device, &entry, &folder),
            EntryKind::Folder => found.folders.push((
                path,
                Identity {
                    device,
                    file: entry.file_id,
                },
            )),
            EntryKind::Other => {}
        }
    }
    found
}

/// Searches a folder tree. The function decides about the entries of each folder,
/// and returns whether the search enters a subfolder. After the deadline, the search
/// ends with the items until then.
fn search(
    roots: Vec<PathBuf>,
    control: &Control,
    deadline: &Deadline,
    visit: impl Fn(&Path, &File, u64, &[FolderEntry], &mut Found) -> Vec<PathBuf>
    + Send
    + Sync
    + 'static,
) -> Result<Found, Error> {
    let results = parallel::run(
        roots,
        control,
        deadline,
        |path: &PathBuf, reader: &mut ContentReader| reader.read(path),
        move |path, content, found: &mut Found, more| match content {
            Ok(content) => {
                let folder = &content.folder;
                more.extend(visit(
                    &path,
                    folder,
                    content.device,
                    &content.entries,
                    found,
                ));
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => {
                log::debug!("Cannot read {}: {error}", path.display());
                found.unreadable.add_unreadable();
            }
        },
    )?;
    let mut found = Found::default();
    for state in results.states {
        found.files.extend(state.files);
        found.folders.extend(state.folders);
        found.unreadable.merge(state.unreadable);
        found.is_shortened |= state.is_shortened;
    }
    Ok(found)
}

/// Returns whether the entry is a folder on the same disk with its contents.
fn is_enterable(entry: &FolderEntry) -> bool {
    entry.kind == EntryKind::Folder && !entry.is_mount_point && !entry.is_dataless
}

/// Returns the subfolders that a search can enter.
fn subfolders<'a>(
    home: &'a Path,
    path: &'a Path,
    entries: &'a [FolderEntry],
    enters_hidden: bool,
) -> impl Iterator<Item = &'a FolderEntry> {
    entries.iter().filter(move |entry| {
        let is_open = if path == home {
            !is_hidden(&entry.name) && entry.name != LIBRARY
        } else {
            enters_hidden || !is_hidden(&entry.name)
        };
        is_enterable(entry) && is_open && entry.name != NODE_MODULES && entry.name != GIT_DATA
    })
}

/// Resolves the folders that the user selected. All of them must be in the home
/// folder.
fn resolve_roots(home: &Path, roots: &[PathBuf]) -> Result<Vec<PathBuf>, Error> {
    let mut resolved = roots
        .iter()
        .map(|root| {
            let path = root.canonicalize().map_err(Error::at(root))?;
            if path.starts_with(home) {
                Ok(path)
            } else {
                Err(Error::OutsideFolder(path))
            }
        })
        .collect::<Result<Vec<_>, _>>()?;
    resolved.sort();
    // A folder inside another one would count twice.
    resolved.dedup_by(|next, previous| next.starts_with(previous));
    Ok(resolved)
}

/// Searches for the build folders of Cargo.
pub(crate) fn find_cargo_targets(
    home: &Path,
    roots: &[PathBuf],
    control: &Control,
) -> Result<LocationReport, Error> {
    let own_home = home.to_owned();
    let found = search(
        resolve_roots(home, roots)?,
        control,
        &Deadline::default(),
        move |path, _, device, entries, found| {
            let is_project = entries
                .iter()
                .any(|entry| entry.kind == EntryKind::File && entry.name == CARGO_MANIFEST);
            // Many tools put the worktrees of a project into a hidden folder.
            subfolders(&own_home, path, entries, true)
                .filter_map(|entry| {
                    let folder = path.join(&entry.name);
                    if is_project
                        && entry.name == CARGO_TARGET
                        && fs::symlink_metadata(folder.join(CACHE_MARK))
                            .is_ok_and(|mark| mark.is_file())
                    {
                        let file = entry.file_id;
                        found.folders.push((folder, Identity { device, file }));
                        None
                    } else {
                        Some(folder)
                    }
                })
                .collect()
        },
    )?;
    found.report(&CARGO_TARGETS, control)
}

/// Searches for the large files of the user. The search finds a package only as a
/// whole. It enters the folders of apps and tools only if the query includes them.
///
/// # Errors
///
/// Returns [`Error::NotSearchable`] if the query leaves out a folder.
pub(crate) fn find_large_files(
    home: &Path,
    folders: &[PathBuf],
    query: FileQuery,
    limits: Limits,
    control: &Control,
) -> Result<FileSearch, Error> {
    let FileQuery {
        min_size,
        includes_apps,
    } = query;
    let roots = resolve_roots(home, folders)?;
    for root in &roots {
        let reason = if includes_apps && is_app_data(home, root) {
            reason_against_part(home, root)
        } else {
            reason_against_search(home, root)
        };
        if let Some(reason) = reason {
            let path = root.clone();
            return Err(Error::NotSearchable { path, reason });
        }
    }
    let untouchable: Vec<PathBuf> = untouchable_folders(home).map(|(path, _)| path).collect();
    // The threads of the search can stay after its end, so they need their own values.
    let own_home = home.to_owned();
    let belongs_to_app = move |path: &Path| includes_apps && is_app_data(&own_home, path);
    let deadline = Deadline::after(limits.time);
    let own_home = home.to_owned();
    let is_app = belongs_to_app.clone();
    let visit =
        move |path: &Path, handle: &File, device, entries: &[FolderEntry], found: &mut Found| {
            // Another part of Pumice shows the caches.
            if !is_app(path) && entries.iter().any(|entry| entry.name == CACHE_MARK) {
                return Vec::new();
            }
            let mut large = entries
                .iter()
                .filter(|entry| {
                    entry.kind == EntryKind::File
                        && entry.allocated >= min_size
                        && (includes_apps || !is_hidden(&entry.name))
                })
                .peekable();
            // An app can mark a folder without an extension as a package.
            let package = large.peek().and_then(|_| package_of(&own_home, path));
            if let Some(package) = package {
                match fs::symlink_metadata(&package) {
                    Ok(metadata) => found.folders.push((package, Identity::from(&metadata))),
                    Err(error) => log::warn!("Cannot read {}: {error}", package.display()),
                }
                return Vec::new();
            }
            for entry in large {
                found.add_file(path.join(&entry.name), device, entry, handle);
            }
            let personal = subfolders(&own_home, path, entries, false).map(|entry| (entry, false));
            let apps = entries.iter().filter(|entry| is_enterable(entry));
            let apps = apps.filter(|entry| is_app(&path.join(&entry.name)));
            let apps = apps.map(|entry| (entry, true));
            let is_personal = !is_app(path);
            let subfolders = personal
                .filter(|_| is_personal)
                .chain(apps)
                .filter(|(entry, _)| !is_library(&entry.name))
                .filter_map(|(entry, is_app_folder)| {
                    let folder = path.join(&entry.name);
                    if !is_app_folder && untouchable.contains(&folder) {
                        None
                    } else if entry.name.as_encoded_bytes().contains(&b'.') && is_package(&folder) {
                        let file = entry.file_id;
                        found.folders.push((folder, Identity { device, file }));
                        None
                    } else {
                        Some(folder)
                    }
                })
                .collect();
            found.shorten(limits, &is_app);
            subfolders
        };
    let mut found = search(roots, control, &deadline, visit)?;
    // Two parts of a package lead to the same folder.
    found.folders.sort_by(|(a, _), (b, _)| a.cmp(b));
    found.folders.dedup();
    // Each thread kept its own number of packages.
    found.shorten(limits, &belongs_to_app);
    let closed_parts = found.measure_folders(min_size, control, &deadline)?;
    let unreadable = closed_parts + found.unreadable.clone().usage().unreadable;
    let (personal, apps) = found.split(limits.files, belongs_to_app);
    let is_complete = !found.is_shortened && !deadline.was_reached();
    let personal = LocationReport::new(&LARGE_FILES, personal, found.unreadable);
    let apps = includes_apps.then(|| {
        let mut report = LocationReport::new(&APP_FILES, apps, Tally::default());
        // Many files belong to the same app, and macOS needs some time for each answer.
        let mut names: HashMap<String, Option<String>> = HashMap::new();
        let mut name = |identifier: &str| {
            let name = names.entry(identifier.to_owned());
            name.or_insert_with(|| app_name(identifier)).clone()
        };
        for item in &mut report.items {
            item.owner = Some(owner(home, &item.path, &mut name));
        }
        report
    });
    Ok(FileSearch {
        personal,
        apps,
        is_complete,
        unreadable,
    })
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::{PermissionsExt as _, symlink};

    use pumice_core::location;

    use super::*;

    const SIZE: usize = 100_000;
    /// The attribute of the Finder that marks a folder as a package.
    const HAS_BUNDLE: &str = "0000000000000000200000000000000000000000000000000000000000000000";

    fn home() -> (tempfile::TempDir, PathBuf) {
        let folder = tempfile::tempdir().unwrap();
        let home = folder.path().canonicalize().unwrap();
        (folder, home)
    }

    fn write(path: &Path, size: usize) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, vec![1; size]).unwrap();
    }

    fn names(report: &LocationReport, root: &Path) -> Vec<String> {
        report
            .items
            .iter()
            .map(|item| {
                let path = item.path().strip_prefix(root).unwrap();
                path.to_str().unwrap().to_owned()
            })
            .collect()
    }

    fn scan_id(home: &Path, id: &str) -> LocationReport {
        scan(home, location(id).unwrap(), &Control::default()).unwrap()
    }

    #[test]
    fn the_children_are_the_items() {
        let (_folder, home) = home();
        let logs = home.join("Library/Logs");
        write(&logs.join("Small/a.log"), SIZE);
        write(&logs.join("Large/b.log"), 2 * SIZE);
        write(&logs.join("file.log"), 3 * SIZE);
        write(&logs.join(".DS_Store"), SIZE);
        write(&logs.join("DiagnosticReports/crash.ips"), SIZE);
        fs::create_dir(logs.join("Empty")).unwrap();
        symlink(home.join("Documents"), logs.join("link")).unwrap();
        let report = scan_id(&home, "logs");
        assert_eq!(report.state, LocationState::Complete);
        assert_eq!(names(&report, &logs), ["file.log", "Large", "Small"]);
        assert!(report.usage.size >= 6 * SIZE as u64);
        assert!(report.items.iter().all(Item::can_trash));
        let crashes = scan_id(&home, "crash-reports");
        assert_eq!(crashes.items.len(), 1);
    }

    #[test]
    fn only_files_with_the_extension_are_items() {
        let (_folder, home) = home();
        let downloads = home.join("Downloads");
        write(&downloads.join("App.DMG"), SIZE);
        write(&downloads.join("photo.jpg"), SIZE);
        write(&downloads.join("folder.pkg/file"), SIZE);
        assert_eq!(
            names(&scan_id(&home, "installers"), &downloads),
            ["App.DMG"]
        );
    }

    #[test]
    fn a_location_behind_a_link_stays_untouched() {
        let (_folder, home) = home();
        assert_eq!(scan_id(&home, "logs").state, LocationState::Missing);
        write(&home.join("other/Logs/file"), SIZE);
        symlink(home.join("other"), home.join("Library")).unwrap();
        let report = scan_id(&home, "logs");
        assert_eq!(report.state, LocationState::Linked);
        assert!(report.items.is_empty());
    }

    #[test]
    fn a_scan_accepts_only_the_catalog() {
        let (_folder, home) = home();
        write(&home.join("Documents/thesis.txt"), SIZE);
        write(&home.join("Library/Preferences/com.example.plist"), SIZE);
        for id in [
            "cargo-targets",
            "large-files",
            "app-files",
            "damaged-preferences",
        ] {
            let report = scan_id(&home, id);
            assert_eq!(report.state, LocationState::Missing);
            assert!(report.items.is_empty());
        }
    }

    #[test]
    fn a_build_folder_needs_its_marks() {
        let (_folder, home) = home();
        let project = |name: &str, has_manifest: bool, has_mark: bool| {
            let folder = home.join("git").join(name);
            write(&folder.join("target/debug/app"), SIZE);
            if has_manifest {
                write(&folder.join(CARGO_MANIFEST), 1);
            }
            if has_mark {
                write(&folder.join("target").join(CACHE_MARK), 43);
            }
        };
        project("rust", true, true);
        project("nested/deep/rust", true, true);
        project("no mark", true, false);
        project("no manifest", false, true);
        project("node_modules/rust", true, true);
        project(".worktrees/rust", true, true);
        project(".git/rust", true, true);
        symlink(home.join("git/rust"), home.join("git/link")).unwrap();
        let roots = [home.join("git"), home.join("git/nested")];
        let report = find_cargo_targets(&home, &roots, &Control::default()).unwrap();
        let mut names = names(&report, &home);
        names.sort();
        assert_eq!(
            names,
            [
                "git/.worktrees/rust/target",
                "git/nested/deep/rust/target",
                "git/rust/target",
            ]
        );
        assert!(matches!(
            find_cargo_targets(&home, &["/usr/share".into()], &Control::default()),
            Err(Error::OutsideFolder(_))
        ));
    }

    #[test]
    fn a_package_is_one_large_file() {
        let (_folder, home) = home();
        write(&home.join("Movies/film.mov"), 3 * SIZE);
        write(&home.join("Movies/short.mov"), 10);
        write(&home.join("VMs/linux.utm/disk 1"), SIZE);
        write(&home.join("VMs/linux.utm/disk 2"), SIZE);
        write(&home.join("VMs/tiny.utm/disk"), 10);
        write(&home.join("Pictures/All.photoslibrary/a.jpg"), 4 * SIZE);
        write(&home.join("Library/Caches/file"), 4 * SIZE);
        write(&home.join(".cache/file"), 4 * SIZE);
        write(&home.join("git/target/app"), 4 * SIZE);
        write(&home.join("git/target").join(CACHE_MARK), 43);
        let min_size = SIZE as u64 * 3 / 2;
        let query = FileQuery {
            min_size,
            includes_apps: false,
        };
        let report = search_files(&home, "", query).unwrap().personal;
        assert_eq!(names(&report, &home), ["Movies/film.mov", "VMs/linux.utm"]);
        assert!(!report.items[0].is_in_cloud());
    }

    const LIMITS: Limits = Limits {
        time: Duration::from_secs(60),
        files: 100,
        packages: 100,
    };

    fn search_files(home: &Path, folder: &str, query: FileQuery) -> Result<FileSearch, Error> {
        find_large_files(
            home,
            &[home.join(folder)],
            query,
            LIMITS,
            &Control::default(),
        )
    }

    fn large_files(home: &Path, folder: &str) -> Result<LocationReport, Error> {
        let query = FileQuery {
            min_size: SIZE as u64,
            includes_apps: false,
        };
        let search = search_files(home, folder, query)?;
        assert_eq!(search.apps, None);
        Ok(search.personal)
    }

    /// Searches also the Library folder and hidden folders.
    const ALL_FILES: FileQuery = FileQuery {
        min_size: SIZE as u64,
        includes_apps: true,
    };

    #[test]
    fn the_files_of_apps_have_an_owner_and_stay() {
        let (_folder, home) = home();
        write(&home.join("Movies/film.mov"), 9 * SIZE);
        let files = [
            ("Library/Containers/com.apple.finder/Data/cache", "Finder"),
            (
                "Library/Application Support/Sketchbook/library.db",
                "Sketchbook",
            ),
            (".ollama/models/blob", ".ollama"),
            ("git/project/.git/objects/pack/a.pack", ".git"),
            ("Documents/.recording", ".recording"),
            (
                "Library/Developer/Xcode/DerivedData/App/index",
                "Xcode derived data",
            ),
        ];
        for (index, (path, _)) in files.iter().enumerate() {
            write(&home.join(path), (8 - index) * SIZE);
        }
        // The other rules of the search stay.
        write(&home.join("git/target/app"), 9 * SIZE);
        write(&home.join("git/target").join(CACHE_MARK), 43);
        write(&home.join("go/pkg/mod/example.com/data"), 9 * SIZE);
        write(&home.join("git/node_modules/data"), 9 * SIZE);
        let search = search_files(&home, "", ALL_FILES).unwrap();
        assert!(search.is_complete);
        assert_eq!(names(&search.personal, &home), ["Movies/film.mov"]);
        assert_eq!(search.personal.items[0].owner(), None);
        let apps = search.apps.unwrap();
        assert_eq!(names(&apps, &home), files.map(|(path, _)| path));
        let owners: Vec<_> = apps.items.iter().filter_map(Item::owner).collect();
        assert_eq!(owners, files.map(|(_, owner)| owner));
        for item in &apps.items {
            assert!(!item.can_trash());
            let error = crate::trash::move_to_trash(&home, item).unwrap_err();
            assert!(matches!(error, Error::NotRemovable(_)), "{error}");
            assert!(item.path().exists());
        }
    }

    #[test]
    fn a_folder_of_an_app_is_searchable_with_the_option() {
        let (_folder, home) = home();
        write(&home.join("Library/Mail/V10/message"), SIZE);
        write(&home.join("git/.worktrees/project/film.mov"), 2 * SIZE);
        write(&home.join("git/.worktrees/film.mov"), SIZE);
        write(&home.join("git/project/.git/objects/a.pack"), SIZE);
        write(&home.join("go/pkg/mod/data"), SIZE);
        let search = search_files(&home, "Library", ALL_FILES).unwrap();
        assert!(search.personal.items.is_empty());
        let apps = search.apps.unwrap();
        assert_eq!(names(&apps, &home), ["Library/Mail/V10/message"]);
        assert_eq!(apps.items[0].owner(), Some("Mail"));
        // The selection of a hidden folder does not make its files personal.
        for (folder, expected) in [
            (
                "git/.worktrees",
                &["git/.worktrees/project/film.mov", "git/.worktrees/film.mov"][..],
            ),
            (
                "git/.worktrees/project",
                &["git/.worktrees/project/film.mov"],
            ),
            ("git/project/.git", &["git/project/.git/objects/a.pack"]),
        ] {
            let search = search_files(&home, folder, ALL_FILES).unwrap();
            assert_eq!(names(&search.personal, &home), [""; 0], "{folder}");
            assert_eq!(names(&search.apps.unwrap(), &home), expected);
            let error = large_files(&home, folder).unwrap_err();
            assert!(matches!(error, Error::NotSearchable { .. }), "{folder}");
        }
        // Only the command of the tool removes the folder.
        let error = search_files(&home, "go/pkg/mod", ALL_FILES).unwrap_err();
        assert!(matches!(error, Error::NotSearchable { .. }));
    }

    #[test]
    fn a_search_keeps_the_largest_files_up_to_its_limit() {
        let (_folder, home) = home();
        for index in 1..=30 {
            write(&home.join(format!("Movies/{index:02}.mov")), index * SIZE);
            write(&home.join(format!("Library/App/{index:02}")), index * SIZE);
        }
        let find = |files| {
            let limits = Limits { files, ..LIMITS };
            let folders = [home.clone()];
            find_large_files(&home, &folders, ALL_FILES, limits, &Control::default()).unwrap()
        };
        let search = find(3);
        assert!(!search.is_complete);
        let expected = ["Movies/30.mov", "Movies/29.mov", "Movies/28.mov"];
        assert_eq!(names(&search.personal, &home), expected);
        assert_eq!(search.apps.unwrap().items.len(), 3);
        let search = find(30);
        assert!(search.is_complete);
        assert_eq!(search.personal.items.len(), 30);
        // Some threads can have more files than the list before the end of the search.
        let mut found = Found::default();
        for index in 0..5 {
            let entry = FolderEntry {
                name: index.to_string().into(),
                kind: EntryKind::File,
                file_id: index,
                used_at: 0,
                allocated: index,
                links: 1,
                clone_id: index,
                clones: 1,
                may_share: false,
                is_mount_point: false,
                is_dataless: false,
            };
            let mut tally = Tally::default();
            tally.add(&entry, || Ok(0));
            let identity = Identity {
                device: 0,
                file: index,
            };
            found
                .files
                .push((home.join(index.to_string()), identity, tally));
            found.folders.push((home.join(index.to_string()), identity));
        }
        let limits = Limits {
            files: 1,
            packages: 2,
            ..LIMITS
        };
        found.shorten(limits, |_| false);
        assert!(found.is_shortened);
        assert_eq!(found.files[0].0, home.join("4"));
        assert_eq!((found.files.len(), found.folders.len()), (1, 2));
    }

    #[test]
    fn a_search_counts_the_folders_that_it_cannot_read() {
        let (_folder, home) = home();
        write(&home.join("Movies/film.mov"), SIZE);
        write(&home.join("VMs/linux.utm/disk"), SIZE);
        let closed = [
            home.join("Library/Mail"),
            home.join("Desktop"),
            home.join("VMs/linux.utm/closed"),
        ];
        let set_mode = |mode| {
            for folder in &closed {
                let permissions = fs::Permissions::from_mode(mode);
                fs::set_permissions(folder, permissions).unwrap();
            }
        };
        closed
            .iter()
            .for_each(|folder| fs::create_dir_all(folder).unwrap());
        set_mode(0o000);
        let all = search_files(&home, "", ALL_FILES);
        let personal = FileQuery {
            includes_apps: false,
            ..ALL_FILES
        };
        let personal = search_files(&home, "", personal);
        set_mode(0o700);
        assert_eq!(all.unwrap().unreadable, 3);
        assert_eq!(personal.unwrap().unreadable, 2);
        assert_eq!(search_files(&home, "", ALL_FILES).unwrap().unreadable, 0);
    }

    #[test]
    fn a_package_without_a_complete_size_is_not_in_the_list() {
        let (_folder, home) = home();
        let package = home.join("VMs/linux.utm");
        write(&package.join("disk"), SIZE);
        let measure = |deadline: &Deadline| {
            let identity = Identity { device: 0, file: 0 };
            let mut found = Found::default();
            found.folders.push((package.clone(), identity));
            found
                .measure_folders(0, &Control::default(), deadline)
                .unwrap();
            found.files.len()
        };
        assert_eq!(measure(&Deadline::default()), 1);
        let deadline = Deadline::after(Duration::ZERO);
        assert_eq!(measure(&deadline), 0);
        assert!(deadline.was_reached());
    }

    #[test]
    fn a_search_without_time_ends() {
        let (_folder, home) = home();
        write(&home.join("Movies/film.mov"), SIZE);
        write(&home.join("VMs/linux.utm/disk"), SIZE);
        let limits = Limits {
            time: Duration::ZERO,
            ..LIMITS
        };
        let folders = [home.clone()];
        let search =
            find_large_files(&home, &folders, ALL_FILES, limits, &Control::default()).unwrap();
        assert!(!search.is_complete);
        assert!(search.personal.items.is_empty());
    }

    #[test]
    fn a_document_with_parts_is_one_item() {
        let (_folder, home) = home();
        // The list, macOS, and the mark of the Finder identify one package each.
        write(&home.join("Documents/deck.key/Data/movie.mov"), 2 * SIZE);
        write(
            &home.join("Documents/tool.prefPane/Data/movie.mov"),
            3 * SIZE,
        );
        write(&home.join("Documents/marked/one/movie.mov"), 4 * SIZE);
        write(&home.join("Documents/marked/two/movie.mov"), 4 * SIZE);
        write(&home.join("Documents/plain/movie.mov"), SIZE);
        let status = std::process::Command::new("/usr/bin/xattr")
            .args(["-wx", "com.apple.FinderInfo", HAS_BUNDLE])
            .arg(home.join("Documents/marked"))
            .status();
        assert!(status.unwrap().success());
        let report = large_files(&home, "Documents").unwrap();
        assert_eq!(
            names(&report, &home.join("Documents")),
            ["marked", "tool.prefPane", "deck.key", "plain/movie.mov"]
        );
        assert!(matches!(
            large_files(&home, "Documents/deck.key/Data"),
            Err(Error::NotSearchable { .. })
        ));
    }

    #[test]
    fn a_search_for_large_files_avoids_the_data_of_apps() {
        let (_folder, home) = home();
        let docker = "Library/Containers/com.docker.docker/Data/vms";
        write(&home.join(docker).join("0/data/Docker.raw"), 2 * SIZE);
        write(&home.join(".cache/uv/archive"), 2 * SIZE);
        write(&home.join("go/pkg/mod/example.com/data"), 2 * SIZE);
        write(&home.join("go/src/film.mov"), 2 * SIZE);
        for folder in ["Library", docker, ".cache", "go/pkg/mod/example.com"] {
            let error = large_files(&home, folder).unwrap_err();
            assert!(matches!(error, Error::NotSearchable { .. }), "{folder}");
        }
        for folder in ["", "go"] {
            let report = large_files(&home, folder).unwrap();
            assert_eq!(names(&report, &home), ["go/src/film.mov"], "{folder}");
        }
    }

    #[test]
    fn the_logins_of_playwright_are_no_browsers() {
        let (_folder, home) = home();
        let folder = home.join("Library/Caches/ms-playwright");
        for name in [
            "chromium-1194",
            "chromium_headless_shell-1194",
            "mcp-chrome-profile",
            "daemon",
        ] {
            write(&folder.join(name).join("Default/Cookies"), SIZE);
        }
        assert_eq!(
            names(&scan_id(&home, "playwright"), &folder),
            ["chromium-1194", "chromium_headless_shell-1194"]
        );
    }
}
