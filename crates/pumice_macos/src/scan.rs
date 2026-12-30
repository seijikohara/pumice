//! Finds the items that use disk space.

use std::{
    fs::{self, File, Metadata},
    io,
    os::unix::fs::MetadataExt as _,
    path::{Path, PathBuf},
};

use pumice_core::{
    CARGO_TARGETS, Control, Error, Group, LARGE_FILES, LOCATIONS, Location, Parts, Removal,
};

use crate::{
    boundary::{
        has_extension, is_hidden, is_in_cloud, is_library, is_package, package_of,
        reason_against_search, untouchable_folders,
    },
    folder::{EntryKind, FolderEntry, FolderReader, open_folder, private_size},
    parallel,
    usage::{Reader, Tally, Usage, measure},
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

    fn new(
        location: &'static Location,
        found: Vec<(PathBuf, Identity, Tally)>,
        unreadable: Tally,
    ) -> Self {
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

/// The items that a scan found. The scan measures the folders later.
#[derive(Default)]
struct Found {
    files: Vec<(PathBuf, Identity, Tally)>,
    folders: Vec<(PathBuf, Identity)>,
    unreadable: Tally,
}

impl Found {
    fn add_file(&mut self, path: PathBuf, device: u64, entry: &FolderEntry, folder: &File) {
        let mut tally = Tally::default();
        tally.add(entry, || private_size(folder, &entry.name));
        let file = entry.file_id;
        self.files.push((path, Identity { device, file }, tally));
    }

    /// Measures the folders. Items below the minimum size disappear.
    fn report(
        mut self,
        location: &'static Location,
        min_size: u64,
        control: &Control,
    ) -> Result<LocationReport, Error> {
        let paths = self.folders.iter().map(|(path, _)| path.clone()).collect();
        let tallies = measure(paths, control)?;
        let folders = self.folders.into_iter().zip(tallies);
        self.files.extend(
            folders
                .map(|((path, identity), tally)| (path, identity, tally))
                .filter(|(.., tally)| min_size == 0 || tally.clone().usage().size >= min_size),
        );
        Ok(LocationReport::new(location, self.files, self.unreadable))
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
    match list(&root, location.parts) {
        Ok(found) => found.report(location, 0, control),
        Err(error) => Ok(LocationReport::empty(location, error.into())),
    }
}

/// Lists the parts of a location.
fn list(root: &Path, parts: Parts) -> io::Result<Found> {
    let folder = open_folder(root)?;
    let metadata = folder.metadata()?;
    let entries = FolderReader::new().read(&folder)?;
    let mut found = Found::default();
    if parts == Parts::Whole {
        let identity = Identity::from(&metadata);
        found.folders.push((root.to_owned(), identity));
        return Ok(found);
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
            EntryKind::File => found.add_file(path, metadata.dev(), &entry, &folder),
            EntryKind::Folder => found.folders.push((
                path,
                Identity {
                    device: metadata.dev(),
                    file: entry.file_id,
                },
            )),
            EntryKind::Other => {}
        }
    }
    Ok(found)
}

/// Searches a folder tree. The function decides about the entries of each folder,
/// and returns whether the search enters a subfolder.
fn search(
    roots: Vec<PathBuf>,
    control: &Control,
    visit: impl Fn(&Path, &File, u64, &[FolderEntry], &mut Found) -> Vec<PathBuf> + Sync,
) -> Result<Found, Error> {
    let states = parallel::run(
        roots,
        control,
        |path: PathBuf, state: &mut Reader<Found>, more| {
            let content = open_folder(&path).and_then(|folder| {
                let entries = state.folders.read(&folder)?;
                Ok((folder.metadata()?.dev(), folder, entries))
            });
            match content {
                Ok((device, folder, entries)) => {
                    more.extend(visit(&path, &folder, device, &entries, &mut state.result));
                }
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => {
                    log::debug!("Cannot read {}: {error}", path.display());
                    state.result.unreadable.add_unreadable();
                }
            }
        },
    )?;
    let mut found = Found::default();
    for state in states {
        found.files.extend(state.result.files);
        found.folders.extend(state.result.folders);
        found.unreadable.merge(state.result.unreadable);
    }
    Ok(found)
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
        entry.kind == EntryKind::Folder
            && !entry.is_mount_point
            && !entry.is_dataless
            && is_open
            && entry.name != NODE_MODULES
            && entry.name != GIT_DATA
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
    let found = search(
        resolve_roots(home, roots)?,
        control,
        |path, _, device, entries, found| {
            let is_project = entries
                .iter()
                .any(|entry| entry.kind == EntryKind::File && entry.name == CARGO_MANIFEST);
            // Many tools put the worktrees of a project into a hidden folder.
            subfolders(home, path, entries, true)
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
    found.report(&CARGO_TARGETS, 0, control)
}

/// Searches for the large files of the user. The search does not enter the folders of
/// apps and tools, and it finds a package only as a whole.
///
/// # Errors
///
/// Returns [`Error::NotSearchable`] if a folder contains the data of apps or tools.
pub(crate) fn find_large_files(
    home: &Path,
    folders: &[PathBuf],
    min_size: u64,
    control: &Control,
) -> Result<LocationReport, Error> {
    let roots = resolve_roots(home, folders)?;
    for root in &roots {
        if let Some(reason) = reason_against_search(home, root) {
            let path = root.clone();
            return Err(Error::NotSearchable { path, reason });
        }
    }
    let untouchable: Vec<PathBuf> = untouchable_folders(home).map(|(path, _)| path).collect();
    let mut found = search(roots, control, |path, handle, device, entries, found| {
        // Another part of Pumice shows the caches.
        if entries.iter().any(|entry| entry.name == CACHE_MARK) {
            return Vec::new();
        }
        let mut large = entries
            .iter()
            .filter(|entry| {
                entry.kind == EntryKind::File
                    && entry.allocated >= min_size
                    && !is_hidden(&entry.name)
            })
            .peekable();
        // An app can mark a folder without an extension as a package.
        let package = large.peek().and_then(|_| package_of(home, path));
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
        subfolders(home, path, entries, false)
            .filter(|entry| !is_library(&entry.name))
            .filter_map(|entry| {
                let folder = path.join(&entry.name);
                if untouchable.contains(&folder) {
                    None
                } else if entry.name.as_encoded_bytes().contains(&b'.') && is_package(&folder) {
                    let file = entry.file_id;
                    found.folders.push((folder, Identity { device, file }));
                    None
                } else {
                    Some(folder)
                }
            })
            .collect()
    })?;
    // Two parts of a package lead to the same folder.
    found.folders.sort_by(|(a, _), (b, _)| a.cmp(b));
    found.folders.dedup();
    found.report(&LARGE_FILES, min_size, control)
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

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
        for id in ["cargo-targets", "large-files", "damaged-preferences"] {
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
        let report = find_large_files(
            &home,
            std::slice::from_ref(&home),
            min_size,
            &Control::default(),
        )
        .unwrap();
        assert_eq!(names(&report, &home), ["Movies/film.mov", "VMs/linux.utm"]);
        assert!(!report.items[0].is_in_cloud());
    }

    fn large_files(home: &Path, folder: &str) -> Result<LocationReport, Error> {
        let folders = [home.join(folder)];
        find_large_files(home, &folders, SIZE as u64, &Control::default())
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
