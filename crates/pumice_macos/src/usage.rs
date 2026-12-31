//! Measures the disk space of folders.

use std::{
    collections::HashMap,
    io,
    path::PathBuf,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use pumice_core::{Control, Error};

use crate::{
    folder::{EntryKind, FolderEntry, FolderReader, never_download, open_folder, private_size},
    parallel::{self, Deadline},
};

/// The disk space of a file or a folder.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Usage {
    /// The bytes on the disk. A file with several names, and copies that share
    /// their blocks, count once.
    pub size: u64,
    /// The bytes that become free after the removal. The value is smaller than
    /// [`Self::size`] if files outside use the same blocks.
    pub freed: u64,
    /// The number of files.
    pub files: u64,
    /// The time of the last change or the last access of a file.
    pub last_used: Option<SystemTime>,
    /// The number of folders that macOS did not let Pumice read. If the number is
    /// not zero, the real size is larger.
    pub unreadable: u64,
}

/// The blocks of a file.
#[derive(Clone, Copy, Debug)]
struct Blocks {
    allocated: u64,
    /// The part that no other file uses.
    private: u64,
    clone_id: u64,
    clones: u32,
}

/// Files that share something, and the number of them that the tally contains.
#[derive(Clone, Copy, Debug)]
struct Shared {
    blocks: Blocks,
    total: u32,
    seen: u32,
}

/// Adds up files that can share their blocks.
#[derive(Clone, Debug, Default)]
pub(crate) struct Tally {
    size: u64,
    freed: u64,
    files: u64,
    last_used: Option<i64>,
    unreadable: u64,
    /// Whether the time ended before the tally contained all files.
    is_partial: bool,
    /// The files with several names, by the number of the file.
    linked: HashMap<u64, Shared>,
    /// The identical copies, by the number of their contents.
    cloned: HashMap<u64, Shared>,
}

impl Tally {
    /// Adds a file. The function asks for the private size only if another file
    /// can share a part of the blocks, because the answer takes a system call.
    pub fn add(&mut self, entry: &FolderEntry, private: impl FnOnce() -> io::Result<u64>) {
        self.files += 1;
        self.last_used = self.last_used.max(Some(entry.used_at));
        let private = if entry.clones > 1 {
            0
        } else if entry.may_share {
            private().unwrap_or(entry.allocated)
        } else {
            entry.allocated
        };
        let blocks = Blocks {
            allocated: entry.allocated,
            private,
            clone_id: entry.clone_id,
            clones: entry.clones,
        };
        if entry.links > 1 {
            count(&mut self.linked, entry.file_id, blocks, entry.links, 1);
        } else {
            self.add_blocks(blocks, true);
        }
    }

    /// Adds a file with all its names, or with a part of them.
    fn add_blocks(&mut self, blocks: Blocks, is_complete: bool) {
        if blocks.clones > 1 {
            let seen = u32::from(is_complete);
            count(
                &mut self.cloned,
                blocks.clone_id,
                blocks,
                blocks.clones,
                seen,
            );
        } else {
            self.size += blocks.allocated;
            if is_complete {
                self.freed += blocks.private;
            }
        }
    }

    pub fn add_unreadable(&mut self) {
        self.unreadable += 1;
    }

    /// Returns whether the size is too small, because the time ended.
    pub fn is_partial(&self) -> bool {
        self.is_partial
    }

    pub fn merge(&mut self, other: Self) {
        self.size += other.size;
        self.freed += other.freed;
        self.files += other.files;
        self.last_used = self.last_used.max(other.last_used);
        self.unreadable += other.unreadable;
        self.is_partial |= other.is_partial;
        for (key, shared) in other.linked {
            count(
                &mut self.linked,
                key,
                shared.blocks,
                shared.total,
                shared.seen,
            );
        }
        for (key, shared) in other.cloned {
            count(
                &mut self.cloned,
                key,
                shared.blocks,
                shared.total,
                shared.seen,
            );
        }
    }

    pub fn usage(mut self) -> Usage {
        for shared in std::mem::take(&mut self.linked).into_values() {
            self.add_blocks(shared.blocks, shared.seen >= shared.total);
        }
        for shared in self.cloned.values() {
            self.size += shared.blocks.allocated;
            if shared.seen >= shared.total {
                self.freed += shared.blocks.allocated;
            }
        }
        Usage {
            size: self.size,
            freed: self.freed,
            files: self.files,
            last_used: self
                .last_used
                .and_then(|seconds| u64::try_from(seconds).ok())
                .map(|seconds| UNIX_EPOCH + Duration::from_secs(seconds)),
            unreadable: self.unreadable,
        }
    }
}

fn count(map: &mut HashMap<u64, Shared>, key: u64, blocks: Blocks, total: u32, seen: u32) {
    map.entry(key)
        .or_insert(Shared {
            blocks,
            total,
            seen: 0,
        })
        .seen += seen;
}

/// The state of a thread that reads folders.
pub(crate) struct Reader<T> {
    pub folders: FolderReader,
    pub result: T,
}

impl<T: Default> Default for Reader<T> {
    fn default() -> Self {
        never_download();
        Self {
            folders: FolderReader::new(),
            result: T::default(),
        }
    }
}

/// Measures folders. The result has the same order.
///
/// The scan follows no symbolic link, and it stays on the disk of each folder. After
/// the deadline, the tallies of the other folders are partial.
pub(crate) fn measure(
    folders: Vec<PathBuf>,
    control: &Control,
    deadline: &Deadline,
) -> Result<Vec<Tally>, Error> {
    let mut tallies = vec![Tally::default(); folders.len()];
    let jobs = folders.into_iter().enumerate().collect();
    let states = parallel::run(
        jobs,
        control,
        |(index, path): (usize, PathBuf), state: &mut Reader<HashMap<usize, Tally>>, more| {
            let tally = state.result.entry(index).or_default();
            if deadline.is_over() {
                tally.is_partial = true;
                return;
            }
            let folder = open_folder(&path);
            let entries = folder.and_then(|folder| Ok((state.folders.read(&folder)?, folder)));
            let (entries, folder) = match entries {
                Ok(content) => content,
                // Another program can delete a folder during the scan.
                Err(error) if error.kind() == io::ErrorKind::NotFound => return,
                Err(error) => {
                    log::debug!("Cannot read {}: {error}", path.display());
                    tally.add_unreadable();
                    return;
                }
            };
            for entry in entries {
                match entry.kind {
                    EntryKind::File => tally.add(&entry, || private_size(&folder, &entry.name)),
                    EntryKind::Folder if !entry.is_mount_point && !entry.is_dataless => {
                        more.push((index, path.join(&entry.name)));
                    }
                    EntryKind::Folder | EntryKind::Other => {}
                }
            }
        },
    )?;
    for (index, tally) in states.into_iter().flat_map(|state| state.result) {
        tallies[index].merge(tally);
    }
    Ok(tallies)
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        os::unix::fs::{MetadataExt as _, PermissionsExt as _, symlink},
        path::Path,
        process::Command,
    };

    use super::*;

    fn usage(folder: &Path) -> Usage {
        let folders = vec![folder.to_owned()];
        measure(folders, &Control::default(), &Deadline::default())
            .unwrap()
            .remove(0)
            .usage()
    }

    fn clone(from: &Path, to: &Path) {
        let status = Command::new("/bin/cp")
            .arg("-c")
            .args([from, to])
            .status()
            .unwrap();
        assert!(status.success());
    }

    fn blocks(file: &Path) -> u64 {
        fs::metadata(file).unwrap().blocks() * 512
    }

    #[test]
    fn the_size_is_the_one_of_du() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().canonicalize().unwrap();
        for index in 0..50 {
            let inner = root.join(format!("{}/{}", index % 5, index % 3));
            fs::create_dir_all(&inner).unwrap();
            fs::write(inner.join(index.to_string()), vec![1; index * 900]).unwrap();
        }
        let output = Command::new("/usr/bin/du")
            .arg("-sk")
            .arg(&root)
            .output()
            .unwrap();
        let text = String::from_utf8(output.stdout).unwrap();
        let expected: u64 = text.split_whitespace().next().unwrap().parse().unwrap();
        let usage = usage(&root);
        assert_eq!(usage.size, expected * 1024);
        assert_eq!((usage.freed, usage.files), (usage.size, 50));
        let age = SystemTime::now().duration_since(usage.last_used.unwrap());
        assert!(age.unwrap() < Duration::from_secs(60));
    }

    #[test]
    fn a_file_with_two_names_counts_once() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().canonicalize().unwrap();
        fs::create_dir_all(root.join("a")).unwrap();
        fs::create_dir_all(root.join("b")).unwrap();
        fs::write(root.join("a/file"), vec![1; 100_000]).unwrap();
        fs::hard_link(root.join("a/file"), root.join("b/file")).unwrap();
        let size = blocks(&root.join("a/file"));
        let all = usage(&root);
        assert_eq!((all.size, all.freed, all.files), (size, size, 2));
        let part = usage(&root.join("a"));
        assert_eq!((part.size, part.freed), (size, 0));
    }

    #[test]
    fn copies_that_share_their_blocks_count_once() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().canonicalize().unwrap();
        fs::create_dir_all(root.join("a")).unwrap();
        fs::create_dir_all(root.join("b")).unwrap();
        fs::write(root.join("a/file"), vec![1; 100_000]).unwrap();
        clone(&root.join("a/file"), &root.join("b/file"));
        // The second copy also has a second name.
        fs::hard_link(root.join("b/file"), root.join("b/link")).unwrap();
        Command::new("/bin/sync").status().unwrap();
        let size = blocks(&root.join("a/file"));
        let all = usage(&root);
        assert_eq!((all.size, all.freed, all.files), (size, size, 3));
        let part = usage(&root.join("b"));
        assert_eq!((part.size, part.freed), (size, 0));
    }

    #[test]
    fn a_changed_copy_frees_its_own_part() {
        use std::io::{Seek as _, Write as _};
        const SIZE: usize = 1 << 20;
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().canonicalize().unwrap();
        fs::create_dir(root.join("b")).unwrap();
        fs::write(root.join("file"), vec![1; SIZE]).unwrap();
        Command::new("/bin/sync").status().unwrap();
        clone(&root.join("file"), &root.join("b/file"));
        let mut copy = fs::OpenOptions::new()
            .write(true)
            .open(root.join("b/file"))
            .unwrap();
        copy.seek(io::SeekFrom::Start(0)).unwrap();
        copy.write_all(&vec![2; SIZE / 4]).unwrap();
        copy.sync_all().unwrap();
        let usage = usage(&root.join("b"));
        assert!(usage.size >= SIZE as u64);
        assert!(usage.freed > 0 && usage.freed < SIZE as u64, "{usage:?}");
    }

    #[test]
    fn links_and_closed_folders_do_not_count() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().canonicalize().unwrap();
        let outside = root.join("outside");
        let inside = root.join("inside");
        fs::create_dir_all(&outside).unwrap();
        fs::create_dir_all(inside.join("closed")).unwrap();
        fs::write(outside.join("file"), vec![1; 100_000]).unwrap();
        symlink(&outside, inside.join("folder link")).unwrap();
        symlink(outside.join("file"), inside.join("file link")).unwrap();
        fs::set_permissions(inside.join("closed"), fs::Permissions::from_mode(0o000)).unwrap();
        let usage = usage(&inside);
        fs::set_permissions(inside.join("closed"), fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!((usage.size, usage.files, usage.unreadable), (0, 0, 1));
        assert_eq!(usage.last_used, None);
    }

    #[test]
    fn a_canceled_scan_returns_no_sizes() {
        let control = Control::default();
        control.cancel();
        assert!(matches!(
            measure(vec!["/usr/share".into()], &control, &Deadline::default()),
            Err(Error::Canceled)
        ));
    }
}
