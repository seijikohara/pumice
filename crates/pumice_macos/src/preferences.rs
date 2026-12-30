//! Finds preferences files that macOS cannot read.

use std::{
    ffi::OsStr,
    fs::{self, File},
    io::{self, Read as _},
    path::{Path, PathBuf},
};

use pumice_core::{Control, DAMAGED_PREFERENCES, Error};

use crate::{command::Invocation, scan::Item};

const PLUTIL: &str = "/usr/bin/plutil";
/// The number of files for one command. The command line has a limited length.
const BATCH: usize = 200;
/// The folder with the preferences for this Mac only.
const BY_HOST: &str = "ByHost";

/// A preferences file that macOS cannot read.
#[derive(Clone, Debug, PartialEq)]
pub struct DamagedPreferences {
    /// The file. The user can move it to the Trash.
    pub item: Item,
    /// The explanation of `plutil`.
    pub reason: String,
}

/// Checks all preferences files of the user.
pub(crate) fn find(home: &Path, control: &Control) -> Result<Vec<DamagedPreferences>, Error> {
    let folder = home.join(DAMAGED_PREFERENCES.path);
    let mut files = list(&folder)?;
    files.extend(list(&folder.join(BY_HOST))?);
    let mut damaged = Vec::new();
    for batch in files.chunks(BATCH) {
        if control.is_canceled() {
            return Err(Error::Canceled);
        }
        for (file, reason) in check(batch)? {
            match Item::from_file(&DAMAGED_PREFERENCES, file.clone()) {
                Ok(item) => damaged.push(DamagedPreferences { item, reason }),
                // An app can delete its file at any time.
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(Error::at(file)(error)),
            }
        }
    }
    Ok(damaged)
}

/// Lists the files that this process can read. macOS protects some files, and a
/// protected file is not damaged.
fn list(folder: &Path) -> Result<Vec<PathBuf>, Error> {
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(Error::at(folder)(error)),
    };
    let mut files = Vec::new();
    for entry in entries {
        let entry = entry.map_err(Error::at(folder))?;
        let path = entry.path();
        let is_file = entry.file_type().is_ok_and(|kind| kind.is_file());
        if is_file && path.extension() == Some(OsStr::new("plist")) && is_readable(&path) {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

/// Returns whether the file has a readable content. An empty file is a normal
/// state, because macOS creates it before the first value.
fn is_readable(path: &Path) -> bool {
    File::open(path)
        .and_then(|mut file| file.read(&mut [0]))
        .is_ok_and(|count| count > 0)
}

/// Returns the files that `plutil` cannot read, with the reasons.
fn check(files: &[PathBuf]) -> Result<Vec<(PathBuf, String)>, Error> {
    let mut arguments = vec!["-lint".to_owned(), "-s".to_owned(), "--".to_owned()];
    arguments.extend(files.iter().map(|file| file.to_string_lossy().into_owned()));
    let command = Invocation::new(PLUTIL, &arguments);
    let (is_valid, output) = command.answer()?;
    if is_valid {
        return Ok(Vec::new());
    }
    // Each line consists of the path and the reason. A path can contain a colon.
    let reason = |file: &Path| {
        output.lines().find_map(|line| {
            let reason = line
                .strip_prefix(&*file.to_string_lossy())?
                .strip_prefix(": ")?;
            Some(reason.trim_start_matches('(').trim_end_matches(')'))
        })
    };
    let damaged: Vec<(PathBuf, String)> = files
        .iter()
        .filter_map(|file| Some((file.clone(), reason(file)?.to_owned())))
        .collect();
    if damaged.is_empty() {
        return Err(Error::UnknownOutput(format!("{PLUTIL} -lint")));
    }
    Ok(damaged)
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt as _;

    use super::*;

    #[test]
    fn only_a_damaged_file_is_in_the_list() {
        let folder = tempfile::tempdir().unwrap();
        let home = folder.path().canonicalize().unwrap();
        let preferences = home.join("Library/Preferences");
        fs::create_dir_all(preferences.join(BY_HOST)).unwrap();
        let good = "<?xml version=\"1.0\"?><plist version=\"1.0\"><dict/></plist>";
        fs::write(preferences.join("good.plist"), good).unwrap();
        fs::write(preferences.join("cut: off.plist"), &good[..40]).unwrap();
        fs::write(preferences.join("cut.plist"), &good[..40]).unwrap();
        fs::write(preferences.join("empty.plist"), "").unwrap();
        fs::write(preferences.join("other.txt"), "{").unwrap();
        let binary = b"bplist00\xd1\x01\x02 cut off";
        fs::write(preferences.join(BY_HOST).join("cut.plist"), binary).unwrap();
        let closed = preferences.join("closed.plist");
        fs::write(&closed, &good[..40]).unwrap();
        fs::set_permissions(&closed, fs::Permissions::from_mode(0o000)).unwrap();
        let damaged = find(&home, &Control::default()).unwrap();
        let paths: Vec<_> = damaged.iter().map(|file| file.item.path()).collect();
        assert_eq!(
            paths,
            [
                preferences.join("cut.plist"),
                preferences.join("cut: off.plist"),
                preferences.join("ByHost/cut.plist"),
            ]
        );
        assert!(damaged.iter().all(|file| !file.reason.is_empty()));
        assert!(damaged.iter().all(|file| file.item.can_trash()));
    }

    #[test]
    fn a_missing_folder_has_no_damaged_file() {
        let folder = tempfile::tempdir().unwrap();
        assert_eq!(find(folder.path(), &Control::default()).unwrap(), []);
    }
}
