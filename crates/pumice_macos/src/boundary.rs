//! Decides which files are not single files of the user.
//!
//! The search for large files reads folders that the catalog does not describe. This
//! module keeps it away from the data of apps and tools, and from the parts of a
//! document.

use std::{
    ffi::OsStr,
    path::{Component, Path, PathBuf},
};

use objc2::rc::autoreleasepool;
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{
    NSNumber, NSString, NSURL, NSURLIsPackageKey, NSURLIsUbiquitousItemKey, NSURLResourceKey,
};
use pumice_core::{Group, LOCATIONS, Location, Removal};

const LIBRARY: &str = "Library";
/// The folders in the Library folder that contain one folder for each app.
const SHARED_FOLDERS: [&str; 5] = [
    "Application Support",
    "Caches",
    "Containers",
    "Group Containers",
    "Logs",
];
/// The folder in the Library folder with the files of iCloud Drive, and its name in
/// the Finder.
const CLOUD_FOLDER: (&str, &str) = ("Mobile Documents", "iCloud Drive");
/// The extensions of folders that the user sees as one file. macOS knows only the
/// packages of the installed apps, so this list adds the common ones.
const PACKAGES: [&str; 19] = [
    "app",
    "bundle",
    "framework",
    "logicx",
    "band",
    "fcpbundle",
    "pvm",
    "vmwarevm",
    "utm",
    "sparsebundle",
    "xcarchive",
    "rtfd",
    "key",
    "pages",
    "numbers",
    "scriv",
    "lrdata",
    "lrlibrary",
    "cocatalog",
];
/// The libraries of the apps of Apple. Only their app should remove the contents,
/// and macOS asks for a permission before another app reads them.
const LIBRARIES: [&str; 6] = [
    "photoslibrary",
    "musiclibrary",
    "tvlibrary",
    "imovielibrary",
    "aplibrary",
    "photoboothlibrary",
];

/// Returns whether the name has one of the extensions, in any case.
pub(crate) fn has_extension(name: &OsStr, extensions: &[&str]) -> bool {
    Path::new(name)
        .extension()
        .and_then(OsStr::to_str)
        .is_some_and(|extension| {
            extensions
                .iter()
                .any(|known| known.eq_ignore_ascii_case(extension))
        })
}

pub(crate) fn is_hidden(name: &OsStr) -> bool {
    name.as_encoded_bytes().starts_with(b".")
}

/// Returns whether the folder is the library of an app of Apple.
pub(crate) fn is_library(name: &OsStr) -> bool {
    has_extension(name, &LIBRARIES)
}

/// Returns whether the Finder shows the folder as one file.
pub(crate) fn is_package(folder: &Path) -> bool {
    let name = folder.file_name().unwrap_or_default();
    has_extension(name, &PACKAGES) || is_library(name) || has_flag(folder, package_key())
}

/// Returns the outermost package that contains the path, or that is the path.
pub(crate) fn package_of(home: &Path, path: &Path) -> Option<PathBuf> {
    let relative = path.strip_prefix(home).ok()?;
    let mut folder = home.to_owned();
    relative.components().find_map(|part| {
        folder.push(part);
        is_package(&folder).then(|| folder.clone())
    })
}

/// Returns whether iCloud synchronizes the item with the other devices of the user.
pub(crate) fn is_in_cloud(path: &Path) -> bool {
    // SAFETY: The constant is a valid object during the whole run of the app.
    has_flag(path, unsafe { NSURLIsUbiquitousItemKey })
}

fn package_key() -> &'static NSURLResourceKey {
    // SAFETY: The constant is a valid object during the whole run of the app.
    unsafe { NSURLIsPackageKey }
}

/// Reads a property of a file that is true or false. An error counts as false.
fn has_flag(path: &Path, key: &NSURLResourceKey) -> bool {
    autoreleasepool(|_| {
        let Some(url) = NSURL::from_file_path(path) else {
            return false;
        };
        let mut value = None;
        // SAFETY: Both keys have a number as their value.
        let result = unsafe { url.getResourceValue_forKey_error(&mut value, key) };
        if let Err(error) = result {
            log::debug!("Cannot read {key} of {}: {error}", path.display());
            return false;
        }
        value
            .and_then(|value| value.downcast::<NSNumber>().ok())
            .is_some_and(|value| value.as_bool())
    })
}

/// Returns whether the path is in the Library folder, or whether a part of the path
/// below the home folder is hidden. Apps and tools keep their data there.
pub(crate) fn is_app_data(home: &Path, path: &Path) -> bool {
    path.strip_prefix(home)
        .is_ok_and(|relative| relative.starts_with(LIBRARY) || relative.iter().any(is_hidden))
}

/// Returns the name of the app or the tool that a file belongs to. The names of the
/// folders decide, so the result can be the name of a folder. `app_name` finds an app
/// by its identifier.
pub(crate) fn owner(
    home: &Path,
    path: &Path,
    app_name: &mut dyn FnMut(&str) -> Option<String>,
) -> String {
    let location = LOCATIONS.iter().find(|location| {
        let folder = home.join(location.path);
        location.group != Group::Logs && is_app_data(home, &folder) && path.starts_with(folder)
    });
    if let Some(location) = location {
        return location.title.to_owned();
    }
    let relative = path.strip_prefix(home).unwrap_or(path);
    let mut parts = relative.iter();
    if !relative.starts_with(LIBRARY) {
        let hidden = parts.find(|name| is_hidden(name));
        return hidden.unwrap_or_default().display().to_string();
    }
    // The last part is the file itself.
    let folders: Vec<&OsStr> = relative.parent().unwrap_or(relative).iter().collect();
    match folders[..] {
        [_, folder, ..] if folder == CLOUD_FOLDER.0 => CLOUD_FOLDER.1.to_owned(),
        [_, folder, name, ..] if SHARED_FOLDERS.iter().any(|shared| folder == *shared) => {
            let name = name.to_string_lossy();
            let app = identifiers(&name).find_map(app_name);
            app.unwrap_or_else(|| name.into_owned())
        }
        [_, folder, ..] => folder.display().to_string(),
        _ => LIBRARY.to_owned(),
    }
}

/// Returns the parts of a folder name that can be the identifier of an app. The name
/// of a group starts with the number of the developer or with a prefix, such as
/// `group.com.example.app`.
fn identifiers(name: &str) -> impl Iterator<Item = &str> {
    std::iter::successors(Some(name), |name| Some(name.split_once('.')?.1))
        .filter(|name| name.contains('.'))
}

/// Returns the name of an installed app.
pub(crate) fn app_name(identifier: &str) -> Option<String> {
    autoreleasepool(|_| {
        let identifier = NSString::from_str(identifier);
        let app =
            NSWorkspace::sharedWorkspace().URLForApplicationWithBundleIdentifier(&identifier)?;
        let path = app.to_file_path()?;
        Some(path.file_stem()?.display().to_string())
    })
}

/// Returns the folders of the catalog that Pumice never moves to the Trash.
pub(crate) fn untouchable_folders(home: &Path) -> impl Iterator<Item = (PathBuf, &Location)> {
    LOCATIONS
        .iter()
        .filter(|location| location.removal != Removal::Trash)
        .map(|location| (home.join(location.path), location))
}

/// Returns why the search for large files does not read a folder, and what the user
/// can do. `None` means that the folder belongs to the user.
pub(crate) fn reason_against_search(home: &Path, folder: &Path) -> Option<String> {
    reason(home, folder, folder)
}

/// Returns why a large file does not move to the Trash, and what the user can do.
/// `None` means that the file or the package belongs to the user.
pub(crate) fn reason_against_move(home: &Path, path: &Path) -> Option<String> {
    reason(home, path, path.parent().unwrap_or(home))
}

/// Returns the reason for a path. The container must not be a part of a package.
fn reason(home: &Path, path: &Path, container: &Path) -> Option<String> {
    let owner = untouchable_folders(home).find(|(folder, _)| path.starts_with(folder));
    if let Some((_, Location { title, removal, .. })) = owner {
        let advice = match removal {
            Removal::ShowOnly(advice) => (*advice).to_owned(),
            _ => format!("Measure the disk, open {title} in the list, and use the command there"),
        };
        return Some(format!("It belongs to {title}. {advice}"));
    }
    let relative = path.strip_prefix(home).ok()?;
    if let Some(Component::Normal(first)) = relative.components().next() {
        const ADVICE: &str =
            "Measure the disk instead. The list then shows what you can remove there";
        if first == LIBRARY {
            return Some(format!(
                "Apps keep their data in your Library folder, and a missing file can damage an app. {ADVICE}"
            ));
        }
        // A hidden file directly in the home folder is also the data of a tool.
        if is_hidden(first) {
            return Some(format!(
                "Tools keep their data in hidden folders such as {}. {ADVICE}",
                first.display()
            ));
        }
    }
    // The user can select a hidden folder in another folder, such as `.git`.
    let folders = container.strip_prefix(home).ok()?;
    if let Some(hidden) = folders.iter().find(|name| is_hidden(name)) {
        return Some(format!(
            "Tools keep their data in hidden folders such as {}, and a missing file can damage a project. To see the large files there, include the hidden folders in the search",
            hidden.display()
        ));
    }
    reason_against_part(home, container)
}

/// Returns why the search does not read a part of a package.
pub(crate) fn reason_against_part(home: &Path, container: &Path) -> Option<String> {
    let package = package_of(home, container)?;
    let name = package.file_name().unwrap_or_default().display();
    Some(format!(
        "An app needs all parts of {name} together. Search the folder that contains {name}"
    ))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn the_data_of_apps_and_tools_is_not_personal() {
        let home = Path::new("/Users/mina");
        for path in [
            "Library",
            "Library/Containers/com.docker.docker/Data/vms/0/data/Docker.raw",
            "Library/Mobile Documents/com~apple~CloudDocs",
            ".cache/uv",
            ".ollama/models/blob",
            "go/pkg/mod/example.com",
            "git/harbor/.git/objects",
            "git/.worktrees/harbor/Movies",
        ] {
            let path = home.join(path);
            assert!(reason_against_search(home, &path).is_some(), "{path:?}");
            assert!(reason_against_move(home, &path).is_some(), "{path:?}");
        }
        for path in ["Documents", "go/src"] {
            let path = home.join(path);
            assert_eq!(reason_against_search(home, &path), None);
            assert_eq!(reason_against_move(home, &path), None);
        }
        assert_eq!(reason_against_search(home, home), None);
        // The name of the hidden folder itself is sufficient for a search.
        let git = home.join("git/harbor/.git");
        assert!(reason_against_search(home, &git).unwrap().contains(".git"));
        assert!(reason_against_move(home, &git.join("index")).is_some());
        // Only the name of the file is hidden, so no tool owns the folder.
        assert_eq!(
            reason_against_move(home, &home.join("Movies/.recording")),
            None
        );
    }

    #[test]
    fn the_folders_name_the_owner() {
        let home = Path::new("/Users/mina");
        let mut app_name = |id: &str| (id == "com.example.harbor").then(|| "Harbor".to_owned());
        for (path, expected) in [
            ("Library/Containers/com.example.harbor/Data/a", "Harbor"),
            (
                "Library/Group Containers/A1B2C3D4E5.com.example.harbor/a",
                "Harbor",
            ),
            (
                "Library/Group Containers/group.com.example.harbor/a",
                "Harbor",
            ),
            (
                "Library/Caches/com.example.removed/a",
                "com.example.removed",
            ),
            (
                "Library/Application Support/Sketchbook/.cache/a",
                "Sketchbook",
            ),
            ("Library/Application Support/a.db", "Application Support"),
            (
                "Library/Mobile Documents/com~apple~CloudDocs/a",
                "iCloud Drive",
            ),
            ("Library/Mail/V10/a", "Mail"),
            ("Library/Logs/Harbor/a.log", "Harbor"),
            ("Library/a", "Library"),
            (
                "Library/Containers/com.docker.docker/Data/vms/0/a",
                "Docker disk image",
            ),
            (".Trash/film.mov", "Trash"),
            (".vagrant.d/boxes/a", ".vagrant.d"),
            ("git/harbor/.git/objects/a", ".git"),
            ("Downloads/.recording", ".recording"),
        ] {
            let owner = owner(home, &home.join(path), &mut app_name);
            assert_eq!(owner, expected, "{path}");
        }
    }

    #[test]
    fn macos_knows_the_name_of_an_app() {
        assert_eq!(app_name("com.apple.finder").as_deref(), Some("Finder"));
        assert_eq!(app_name("io.github.seijikohara.pumice.tests"), None);
    }

    #[test]
    fn the_reason_shows_another_way() {
        let home = Path::new("/Users/mina");
        let reason = |path| reason_against_search(home, &home.join(path)).unwrap();
        assert!(reason("Library/Containers/com.docker.docker/Data/vms").contains("docker system"));
        assert!(reason("go/pkg/mod").contains("open Go modules in the list"));
        assert!(reason("Library/Caches").contains("Measure the disk"));
    }

    #[test]
    fn macos_and_the_list_know_the_packages() {
        let folder = tempfile::tempdir().unwrap();
        let home = folder.path().canonicalize().unwrap();
        // macOS knows the first extension on each Mac. The list knows the second one,
        // also without its app.
        for (name, is_known) in [
            ("a.kext", true),
            ("a.scriv", true),
            ("plain", false),
            ("node.js", false),
        ] {
            let path = home.join(name);
            fs::create_dir(&path).unwrap();
            assert_eq!(is_package(&path), is_known, "{name}");
        }
        let inner = home.join("a.scriv/Files/Data");
        assert_eq!(package_of(&home, &inner), Some(home.join("a.scriv")));
        // The package moves only as a whole, and the search does not enter it.
        let package = home.join("a.scriv");
        assert!(reason_against_move(&home, &inner).is_some());
        assert_eq!(reason_against_move(&home, &package), None);
        assert!(reason_against_search(&home, &package).is_some());
        assert_eq!(package_of(&home, &home.join("plain/file")), None);
        assert!(!is_in_cloud(&home));
        assert!(!is_in_cloud(&home.join("missing")));
    }
}
