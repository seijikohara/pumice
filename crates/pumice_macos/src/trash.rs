//! Moves items to the Trash and back.

use std::{
    fs::{self, Metadata},
    io,
    os::unix::fs::{DirEntryExt as _, MetadataExt as _},
    path::{Component, Path, PathBuf},
};

use objc2::rc::autoreleasepool;
use objc2_foundation::{NSFileManager, NSURL};
use pumice_core::{Error, LARGE_FILES, Parts, Place, Removal, TrashedItem};

use crate::{
    boundary::reason_against_move,
    folder::{open_folder, rename_exclusive},
    scan::{Identity, Item},
};

/// The Trash of the user on the startup disk.
const USER_TRASH: &str = ".Trash";
/// The names of the Trash on the startup disk and on other disks.
const TRASH_FOLDERS: [&str; 2] = [USER_TRASH, ".Trashes"];

/// Moves an item to the Trash. Returns its new place.
///
/// The function refuses an item that is not in its location, that is behind a
/// symbolic link, or that another item replaced after the scan.
pub(crate) fn move_to_trash(home: &Path, item: &Item) -> Result<Place, Error> {
    if let Removal::ShowOnly(reason) = item.location().removal {
        return Err(Error::NotRemovable(reason.to_owned()));
    }
    if !item.can_trash() {
        return Err(Error::NotRemovable(
            "The command of its tool removes it".to_owned(),
        ));
    }
    if !is_in_location(home, item) {
        return Err(Error::OutsideFolder(item.path().to_owned()));
    }
    // The location of a large file is the home folder, so its limits need a check.
    if item.location() == &LARGE_FILES
        && let Some(reason) = reason_against_move(home, item.path())
    {
        return Err(Error::NotRemovable(reason));
    }
    check_identity(item)?;
    move_verified(home, item.path(), item.identity())
}

/// Moves an item to the Trash, and moves it back if it is another one.
fn move_verified(home: &Path, path: &Path, identity: Identity) -> Result<Place, Error> {
    let trashed = trash(path)?;
    let Some(trashed) = trashed.or_else(|| find_in_trash(home, identity.file)) else {
        log::error!("macOS did not report the new path of {}", path.display());
        return Ok(Place::Unknown);
    };
    check_moved(path, identity, trashed, |path| fs::symlink_metadata(path))
}

/// Checks that macOS moved the item of the scan. Another program can replace the
/// item between the check and the move.
fn check_moved(
    path: &Path,
    identity: Identity,
    trashed: PathBuf,
    read: impl Fn(&Path) -> io::Result<Metadata>,
) -> Result<Place, Error> {
    match read(&trashed) {
        Ok(moved) if Identity::from(&moved) != identity => {
            rename_exclusive(&trashed, path).map_err(Error::at(&trashed))?;
            Err(Error::ChangedSinceScan(path.to_owned()))
        }
        Ok(_) => Ok(Place::Trash { path: trashed }),
        // macOS moved the item. Without Full Disk Access, it can refuse to show the
        // contents of the Trash.
        Err(error) => {
            log::warn!("Cannot check {}: {error}", trashed.display());
            Ok(Place::Trash { path: trashed })
        }
    }
}

/// Moves an item from the Trash to its original path. The function replaces
/// nothing, and it leaves another item with the same name in the Trash.
pub(crate) fn put_back(home: &Path, item: &TrashedItem) -> Result<(), Error> {
    let Place::Trash { path: trashed } = &item.place else {
        return Err(Error::NothingToUndo);
    };
    let original = item.original.as_path();
    let is_in_trash = trashed
        .components()
        .any(|part| TRASH_FOLDERS.iter().any(|name| part.as_os_str() == *name));
    if !is_in_trash || !is_below(home, original) {
        return Err(Error::OutsideFolder(original.to_owned()));
    }
    let is_at = |path: &Path| fs::symlink_metadata(path).map(|now| now.ino() == item.file_id);
    // The user can put the item back in the Finder.
    if is_at(original).unwrap_or(false) {
        return Ok(());
    }
    match is_at(trashed) {
        Ok(true) => {}
        Ok(false) => return Err(Error::NotInTrash(original.to_owned())),
        Err(error) => {
            return Err(match error.kind() {
                io::ErrorKind::NotFound => Error::NotInTrash(original.to_owned()),
                io::ErrorKind::PermissionDenied => Error::NoTrashAccess,
                _ => Error::at(trashed)(error),
            });
        }
    }
    let parent = original.parent().unwrap_or(original);
    open_folder(parent).map_err(Error::at(parent))?;
    rename_exclusive(trashed, original).map_err(|error| {
        if error.kind() == io::ErrorKind::AlreadyExists {
            Error::Occupied(original.to_owned())
        } else if error.raw_os_error() == Some(libc::EPERM) {
            Error::NoTrashAccess
        } else {
            Error::at(trashed)(error)
        }
    })?;
    // Another program can replace the item between the check and the move.
    if is_at(original).map_err(Error::at(original))? {
        return Ok(());
    }
    rename_exclusive(original, trashed).map_err(Error::at(original))?;
    Err(Error::NotInTrash(original.to_owned()))
}

/// Finds an item after an interrupted move.
pub(crate) fn locate(home: &Path, item: &TrashedItem) -> Place {
    let is_at_original =
        fs::symlink_metadata(&item.original).is_ok_and(|now| now.ino() == item.file_id);
    if is_at_original {
        return Place::Original;
    }
    find_in_trash(home, item.file_id).map_or(Place::Unknown, |path| Place::Trash { path })
}

/// Searches the Trash of the user for an item.
fn find_in_trash(home: &Path, file_id: u64) -> Option<PathBuf> {
    let folder = home.join(USER_TRASH);
    match fs::read_dir(&folder) {
        Ok(entries) => entries
            .flatten()
            .find(|entry| entry.ino() == file_id)
            .map(|entry| entry.path()),
        Err(error) => {
            log::warn!("Cannot read {}: {error}", folder.display());
            None
        }
    }
}

/// Returns whether the path is below the folder, and contains no `..`.
fn is_below(folder: &Path, path: &Path) -> bool {
    path.strip_prefix(folder).is_ok_and(|relative| {
        relative.components().next().is_some()
            && relative
                .components()
                .all(|part| matches!(part, Component::Normal(_)))
    })
}

fn is_in_location(home: &Path, item: &Item) -> bool {
    let location = item.location();
    let root = home.join(location.path);
    let is_root = !location.path.is_empty() && item.path() == root;
    match location.parts {
        Parts::Whole if is_root => is_below(home, item.path()),
        _ => is_below(&root, item.path()),
    }
}

/// Checks that the item is still the one of the scan.
fn check_identity(item: &Item) -> Result<(), Error> {
    let path = item.path();
    let parent = path
        .parent()
        .ok_or_else(|| Error::OutsideFolder(path.to_owned()))?;
    // This call fails if a part of the path is a symbolic link.
    open_folder(parent).map_err(|error| match error.raw_os_error() {
        Some(libc::ELOOP) => Error::OutsideFolder(path.to_owned()),
        _ => Error::at(parent)(error),
    })?;
    let metadata = fs::symlink_metadata(path).map_err(Error::at(path))?;
    if Identity::from(&metadata) == item.identity() {
        Ok(())
    } else {
        Err(Error::ChangedSinceScan(path.to_owned()))
    }
}

/// Returns the new path. `None` means that macOS moved the item, but did not say
/// where.
fn trash(path: &Path) -> Result<Option<PathBuf>, Error> {
    let failure = |message: String| Error::Trash {
        path: path.to_owned(),
        message,
    };
    autoreleasepool(|_| {
        let url = NSURL::from_file_path(path)
            .ok_or_else(|| failure("The path is not valid".to_owned()))?;
        let mut trashed = None;
        NSFileManager::defaultManager()
            .trashItemAtURL_resultingItemURL_error(&url, Some(&mut trashed))
            .map_err(|error| failure(error.localizedDescription().to_string()))?;
        Ok(trashed.and_then(|url| url.to_file_path()))
    })
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use pumice_core::{Control, location};

    use super::*;
    use crate::scan::scan;

    /// A folder that is the home folder of the tests. A successful move uses the real
    /// Trash, so the tests with such a move run only on the Mac of the workflow.
    struct Home {
        _folder: tempfile::TempDir,
        path: PathBuf,
    }

    impl Home {
        fn new() -> Self {
            let folder = tempfile::tempdir().unwrap();
            let path = folder.path().canonicalize().unwrap();
            fs::create_dir_all(path.join("Library/Logs/App")).unwrap();
            fs::write(path.join("Library/Logs/App/a.log"), "the log").unwrap();
            Self {
                _folder: folder,
                path,
            }
        }

        fn item(&self) -> Item {
            let report = scan(&self.path, location("logs").unwrap(), &Control::default());
            report.unwrap().items.remove(0)
        }
    }

    /// Moves the item, and returns its record and its path in the Trash.
    fn trashed(home: &Home, item: &Item) -> (TrashedItem, PathBuf) {
        let place = move_to_trash(&home.path, item).unwrap();
        let Place::Trash { path } = &place else {
            panic!("the place is {place:?}");
        };
        let path = path.clone();
        let record = TrashedItem {
            original: item.path().to_owned(),
            file_id: item.identity().file,
            size: item.usage().size,
            place,
        };
        (record, path)
    }

    /// Creates an item that is already in the Trash of the invented home.
    fn in_trash(home: &Home, name: &str, content: &str) -> TrashedItem {
        let path = home.path.join(USER_TRASH).join(name);
        fs::create_dir_all(home.path.join(USER_TRASH)).unwrap();
        fs::write(&path, content).unwrap();
        TrashedItem {
            original: home.path.join("Library/Logs").join(name),
            file_id: fs::symlink_metadata(&path).unwrap().ino(),
            size: 1,
            place: Place::Trash { path },
        }
    }

    #[test]
    fn the_data_of_apps_never_moves_as_a_large_file() {
        let home = Home::new();
        for path in [
            "Library/Containers/com.docker.docker/Data/vms/0/data/Docker.raw",
            "Library/Logs/App/a.log",
            ".cache/uv/archive",
            "go/pkg/mod/data",
            "git/harbor/.git/objects/a.pack",
            "Documents/deck.key/Data/movie.mov",
        ] {
            let path = home.path.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, "the data").unwrap();
            let item = Item::from_file(&LARGE_FILES, path.clone()).unwrap();
            let result = move_to_trash(&home.path, &item);
            assert!(matches!(result, Err(Error::NotRemovable(_))), "{path:?}");
            assert!(path.exists());
        }
    }

    #[test]
    #[ignore = "the test uses the real Trash"]
    fn an_item_moves_to_the_trash_and_back() {
        let home = Home::new();
        let item = home.item();
        let (record, trashed) = trashed(&home, &item);
        assert!(!item.path().exists());
        assert_eq!(
            fs::read_to_string(trashed.join("a.log")).unwrap(),
            "the log"
        );
        // Something new at the original path must stay.
        fs::write(item.path(), "new").unwrap();
        assert!(matches!(
            put_back(&home.path, &record),
            Err(Error::Occupied(_))
        ));
        assert_eq!(fs::read_to_string(item.path()).unwrap(), "new");
        fs::remove_file(item.path()).unwrap();
        put_back(&home.path, &record).unwrap();
        assert!(!trashed.exists());
        assert_eq!(
            fs::read_to_string(item.path().join("a.log")).unwrap(),
            "the log"
        );
        // The item is already there, as after a click on Put Back in the Finder.
        put_back(&home.path, &record).unwrap();
    }

    #[test]
    fn another_item_with_the_same_name_stays_in_the_trash() {
        let home = Home::new();
        let old = in_trash(&home, "target", "the old item");
        let Place::Trash { path } = &old.place else {
            unreachable!();
        };
        // The user empties the Trash, and a new item gets the free name.
        fs::rename(path, home.path.join("gone")).unwrap();
        assert!(matches!(
            put_back(&home.path, &old),
            Err(Error::NotInTrash(_))
        ));
        fs::write(path, "the new item").unwrap();
        assert!(matches!(
            put_back(&home.path, &old),
            Err(Error::NotInTrash(_))
        ));
        assert_eq!(fs::read_to_string(path).unwrap(), "the new item");
        assert!(!old.original.exists());
    }

    #[test]
    fn a_missing_folder_is_not_a_missing_item() {
        let home = Home::new();
        let mut item = in_trash(&home, "a", "x");
        item.original = home.path.join("Library/Gone/a");
        assert!(matches!(
            put_back(&home.path, &item),
            Err(Error::File { path, .. }) if path == home.path.join("Library/Gone")
        ));
    }

    #[test]
    fn a_closed_trash_does_not_turn_a_move_into_a_failure() {
        let home = Home::new();
        let item = home.item();
        let trashed = PathBuf::from("/Users/invented/.Trash/App");
        let denied = |_: &Path| Err(io::Error::from_raw_os_error(libc::EPERM));
        let place = check_moved(item.path(), item.identity(), trashed.clone(), denied);
        assert_eq!(place.unwrap(), Place::Trash { path: trashed });
    }

    #[test]
    fn a_closed_trash_explains_the_missing_access() {
        use std::os::unix::fs::PermissionsExt as _;

        let home = Home::new();
        let item = in_trash(&home, "a", "x");
        let trash = home.path.join(USER_TRASH);
        // The mode has the same effect as the missing access.
        let set_mode = |mode| fs::set_permissions(&trash, fs::Permissions::from_mode(mode));
        set_mode(0o000).unwrap();
        let result = put_back(&home.path, &item);
        set_mode(0o700).unwrap();
        assert!(matches!(result, Err(Error::NoTrashAccess)));
        put_back(&home.path, &item).unwrap();
    }

    #[test]
    fn finds_an_item_after_an_interruption() {
        let home = Home::new();
        let mut item = in_trash(&home, "a", "x");
        let place = std::mem::replace(&mut item.place, Place::Planned);
        assert_eq!(locate(&home.path, &item), place);
        put_back(
            &home.path,
            &TrashedItem {
                place,
                ..item.clone()
            },
        )
        .unwrap();
        assert_eq!(locate(&home.path, &item), Place::Original);
        fs::rename(&item.original, home.path.join("elsewhere")).unwrap();
        fs::write(&item.original, "another item").unwrap();
        assert_eq!(locate(&home.path, &item), Place::Unknown);
    }

    #[test]
    fn a_replaced_item_stays() {
        let home = Home::new();
        let item = home.item();
        fs::rename(item.path(), home.path.join("old")).unwrap();
        fs::create_dir(item.path()).unwrap();
        fs::write(item.path().join("important"), "new").unwrap();
        assert!(matches!(
            move_to_trash(&home.path, &item),
            Err(Error::ChangedSinceScan(_))
        ));
        assert!(item.path().join("important").exists());
    }

    #[test]
    #[ignore = "the test uses the real Trash"]
    fn an_item_that_changes_during_the_move_returns() {
        let home = Home::new();
        let item = home.item();
        fs::rename(item.path(), home.path.join("old")).unwrap();
        fs::write(item.path(), "new").unwrap();
        // This call starts after the first check, as in a race.
        assert!(matches!(
            move_verified(&home.path, item.path(), item.identity()),
            Err(Error::ChangedSinceScan(_))
        ));
        assert_eq!(fs::read_to_string(item.path()).unwrap(), "new");
    }

    #[test]
    fn a_link_in_the_place_of_an_item_stays_with_its_target() {
        let home = Home::new();
        let item = home.item();
        let target = home.path.join("target");
        fs::rename(item.path(), &target).unwrap();
        symlink(&target, item.path()).unwrap();
        assert!(matches!(
            move_to_trash(&home.path, &item),
            Err(Error::ChangedSinceScan(_))
        ));
        assert!(target.join("a.log").exists());
    }

    #[test]
    fn a_link_in_the_path_stops_the_move() {
        let home = Home::new();
        let item = home.item();
        let library = home.path.join("Library");
        // The identity of the item stays the same behind the link.
        fs::rename(&library, home.path.join("other")).unwrap();
        symlink(home.path.join("other"), &library).unwrap();
        assert!(matches!(
            move_to_trash(&home.path, &item),
            Err(Error::OutsideFolder(_))
        ));
        assert!(home.path.join("other/Logs/App/a.log").exists());
    }

    #[test]
    fn an_item_of_another_folder_stays() {
        let home = Home::new();
        let item = home.item();
        let other = home.path.join("Library/Logs/App");
        assert!(matches!(
            move_to_trash(&other, &item),
            Err(Error::OutsideFolder(_))
        ));
        assert!(item.path().exists());
    }

    #[test]
    fn a_location_with_a_command_does_not_use_the_trash() {
        let home = Home::new();
        fs::create_dir_all(home.path.join(".Trash")).unwrap();
        fs::write(home.path.join(".Trash/file"), "x").unwrap();
        fs::create_dir_all(home.path.join("go/pkg/mod")).unwrap();
        fs::write(home.path.join("go/pkg/mod/file"), "x").unwrap();
        for id in ["trash", "go-modules"] {
            let report = scan(&home.path, location(id).unwrap(), &Control::default());
            let item = report.unwrap().items.remove(0);
            assert!(!item.can_trash());
            assert!(matches!(
                move_to_trash(&home.path, &item),
                Err(Error::NotRemovable(_))
            ));
            assert!(item.path().exists());
        }
    }

    #[test]
    fn a_path_must_be_below_its_folder() {
        let folder = Path::new("/home/user");
        assert!(is_below(folder, Path::new("/home/user/a/b")));
        for path in ["/home/user", "/home/user/../other", "/home/username", "a"] {
            assert!(!is_below(folder, Path::new(path)), "{path}");
        }
    }

    #[test]
    fn only_an_item_in_the_trash_moves_back() {
        let home = Home::new();
        let item = in_trash(&home, "a", "x");
        let file = home.path.join("file");
        fs::write(&file, "x").unwrap();
        let outside = TrashedItem {
            place: Place::Trash { path: file.clone() },
            ..item.clone()
        };
        assert!(put_back(&home.path, &outside).is_err());
        let to_outside = TrashedItem {
            original: "/tmp/new".into(),
            ..item
        };
        assert!(put_back(&home.path, &to_outside).is_err());
        assert!(file.exists());
    }
}
