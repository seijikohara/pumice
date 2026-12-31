//! Reads the attributes of all entries of a folder with few system calls.

use std::{
    ffi::{CString, OsStr, OsString},
    fs::{File, OpenOptions},
    io,
    mem::size_of,
    os::{
        fd::AsRawFd as _,
        unix::{
            ffi::{OsStrExt as _, OsStringExt as _},
            fs::{MetadataExt as _, OpenOptionsExt as _},
        },
    },
    path::Path,
};

use libc::{
    ATTR_BIT_MAP_COUNT, ATTR_CMN_ACCTIME, ATTR_CMN_DEVID, ATTR_CMN_FILEID, ATTR_CMN_FLAGS,
    ATTR_CMN_MODTIME, ATTR_CMN_NAME, ATTR_CMN_OBJTYPE, ATTR_CMN_RETURNED_ATTRS,
    ATTR_CMNEXT_CLONEID, ATTR_CMNEXT_EXT_FLAGS, ATTR_CMNEXT_PRIVATESIZE, ATTR_DIR_MOUNTSTATUS,
    ATTR_FILE_ALLOCSIZE, ATTR_FILE_LINKCOUNT, FSOPT_ATTR_CMN_EXTENDED, FSOPT_NOFOLLOW,
    FSOPT_PACK_INVAL_ATTRS, attrlist, c_int, c_void,
};

// The constants of <sys/attr.h> and <sys/stat.h> that the crate libc lacks.
const ATTR_CMN_ERROR: u32 = 0x2000_0000;
const ATTR_CMNEXT_CLONE_REFCNT: u32 = 0x0000_1000;
/// From <sys/stdio.h>.
const RENAME_NOFOLLOW_ANY: u32 = 0x10;
const DIR_MNTSTATUS_MNTPOINT: u32 = 0x1;
const SF_DATALESS: u32 = 0x4000_0000;
const EF_MAY_SHARE_BLOCKS: u64 = 0x1;
// The values of `enum vtype` in <sys/vnode.h>.
const VREG: u32 = 1;
const VDIR: u32 = 2;

// The constants of <sys/resource.h> for `setiopolicy_np`.
const IOPOL_TYPE_VFS_MATERIALIZE_DATALESS_FILES: c_int = 3;
const IOPOL_SCOPE_THREAD: c_int = 1;
const IOPOL_MATERIALIZE_DATALESS_FILES_OFF: c_int = 1;

unsafe extern "C" {
    fn setiopolicy_np(kind: c_int, scope: c_int, policy: c_int) -> c_int;
}

/// The size of the buffer for the attributes. One call returns some hundred
/// entries.
const BUFFER_SIZE: usize = 128 * 1024;
/// The size of the attribute set that starts each entry.
const ATTRIBUTE_SET_SIZE: usize = 5 * size_of::<u32>();

/// The type of an entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EntryKind {
    File,
    Folder,
    /// A symbolic link, a socket, or a device. This crate never follows it.
    Other,
}

/// An entry of a folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FolderEntry {
    pub name: OsString,
    pub kind: EntryKind,
    pub file_id: u64,
    /// The time of the last change or the last access, in seconds since 1970. The
    /// later one counts.
    pub used_at: i64,
    /// The bytes on the disk.
    pub allocated: u64,
    /// The number of names of the file.
    pub links: u32,
    /// The files with the same number share all their blocks.
    pub clone_id: u64,
    /// The number of files that share all blocks, with this file.
    pub clones: u32,
    /// Whether another file can share a part of the blocks.
    pub may_share: bool,
    /// Whether another disk starts here.
    pub is_mount_point: bool,
    /// Whether the content is only in the cloud. A read would download it.
    pub is_dataless: bool,
}

/// Prevents that this thread downloads files from a cloud.
pub(crate) fn never_download() {
    // SAFETY: The function has no preconditions and changes only this thread.
    let result = unsafe {
        setiopolicy_np(
            IOPOL_TYPE_VFS_MATERIALIZE_DATALESS_FILES,
            IOPOL_SCOPE_THREAD,
            IOPOL_MATERIALIZE_DATALESS_FILES_OFF,
        )
    };
    if result != 0 {
        log::warn!(
            "macOS can download files during the scan: {}",
            io::Error::last_os_error()
        );
    }
}

/// Opens a folder. No part of the path can be a symbolic link.
pub(crate) fn open_folder(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW_ANY)
        .open(path)
}

/// Reads all entries of folders. The buffer serves many folders.
#[derive(Debug)]
pub(crate) struct FolderReader {
    // The kernel aligns each entry to eight bytes.
    buffer: Vec<u64>,
}

impl FolderReader {
    pub fn new() -> Self {
        Self {
            buffer: vec![0; BUFFER_SIZE / size_of::<u64>()],
        }
    }

    /// Reads the entries of an open folder.
    pub fn read(&mut self, folder: &File) -> io::Result<Vec<FolderEntry>> {
        let mut request = attrlist {
            bitmapcount: ATTR_BIT_MAP_COUNT,
            reserved: 0,
            commonattr: ATTR_CMN_RETURNED_ATTRS
                | ATTR_CMN_ERROR
                | ATTR_CMN_NAME
                | ATTR_CMN_DEVID
                | ATTR_CMN_OBJTYPE
                | ATTR_CMN_MODTIME
                | ATTR_CMN_ACCTIME
                | ATTR_CMN_FLAGS
                | ATTR_CMN_FILEID,
            volattr: 0,
            dirattr: ATTR_DIR_MOUNTSTATUS,
            fileattr: ATTR_FILE_LINKCOUNT | ATTR_FILE_ALLOCSIZE,
            forkattr: ATTR_CMNEXT_CLONEID | ATTR_CMNEXT_EXT_FLAGS | ATTR_CMNEXT_CLONE_REFCNT,
        };
        let options = FSOPT_PACK_INVAL_ATTRS | FSOPT_ATTR_CMN_EXTENDED;
        let mut entries = Vec::new();
        loop {
            // SAFETY: The descriptor is open. The request and the buffer live
            // during the call, and the size is the size of the buffer.
            let count = unsafe {
                libc::getattrlistbulk(
                    folder.as_raw_fd(),
                    (&raw mut request).cast::<c_void>(),
                    self.buffer.as_mut_ptr().cast::<c_void>(),
                    BUFFER_SIZE,
                    u64::from(options),
                )
            };
            match count {
                0 => return Ok(entries),
                1.. => {}
                _ => return Err(io::Error::last_os_error()),
            }
            // SAFETY: Each byte of the numbers in the buffer is a valid byte.
            let mut rest = unsafe {
                std::slice::from_raw_parts(self.buffer.as_ptr().cast::<u8>(), BUFFER_SIZE)
            };
            for _ in 0..count {
                let length = Fields(rest).number::<4>().map(u32::from_ne_bytes);
                let (entry, next) = length
                    .and_then(|length| rest.split_at_checked(length as usize))
                    .ok_or(io::ErrorKind::InvalidData)?;
                entries.extend(parse_entry(entry));
                rest = next;
            }
        }
    }
}

/// An open folder with its entries.
pub(crate) struct Content {
    pub folder: File,
    pub entries: Vec<FolderEntry>,
    pub device: u64,
    pub file_id: u64,
}

/// Opens and reads folders in one thread, without a download.
pub(crate) struct ContentReader(FolderReader);

impl Default for ContentReader {
    fn default() -> Self {
        never_download();
        Self(FolderReader::new())
    }
}

impl ContentReader {
    /// Opens a folder, and reads its entries. macOS can ask the user first. The call then
    /// waits for the answer.
    pub fn read(&mut self, path: &Path) -> io::Result<Content> {
        let folder = open_folder(path)?;
        let entries = self.0.read(&folder)?;
        let metadata = folder.metadata()?;
        Ok(Content {
            folder,
            entries,
            device: metadata.dev(),
            file_id: metadata.ino(),
        })
    }
}

/// Reads the fields of an entry in the order of the kernel.
struct Fields<'a>(&'a [u8]);

impl Fields<'_> {
    fn number<const SIZE: usize>(&mut self) -> Option<[u8; SIZE]> {
        let (field, rest) = self.0.split_first_chunk()?;
        self.0 = rest;
        Some(*field)
    }

    fn u32(&mut self) -> Option<u32> {
        self.number().map(u32::from_ne_bytes)
    }

    fn u64(&mut self) -> Option<u64> {
        self.number().map(u64::from_ne_bytes)
    }

    /// Reads the seconds of a `timespec`.
    fn seconds(&mut self) -> Option<i64> {
        let seconds = self.number().map(i64::from_ne_bytes)?;
        self.u64()?;
        Some(seconds)
    }
}

/// Reads an entry. Returns `None` for an entry that disappeared during the call.
fn parse_entry(entry: &[u8]) -> Option<FolderEntry> {
    let mut fields = Fields(entry.get(size_of::<u32>() + ATTRIBUTE_SET_SIZE..)?);
    let error = fields.u32()?;
    if error != 0 {
        return None;
    }
    let name_field = entry.len() - fields.0.len();
    let offset = i32::from_ne_bytes(fields.number()?);
    let length = fields.u32()? as usize;
    let start = name_field.checked_add_signed(offset as isize)?;
    // The length contains the zero byte at the end.
    let name = entry.get(start..start + length.checked_sub(1)?)?;
    let _device = fields.u32()?;
    let kind = match fields.u32()? {
        VREG => EntryKind::File,
        VDIR => EntryKind::Folder,
        _ => EntryKind::Other,
    };
    let used_at = fields.seconds()?.max(fields.seconds()?);
    let flags = fields.u32()?;
    let file_id = fields.u64()?;
    // A folder has other attributes than a file. The kernel leaves no space for
    // the ones of the other type.
    let (mount_status, links, allocated) = if kind == EntryKind::Folder {
        (fields.u32()?, 1, 0)
    } else {
        (0, fields.u32()?, fields.u64()?)
    };
    let clone_id = fields.u64()?;
    let extended_flags = fields.u64()?;
    let clones = fields.u32()?;
    let is_file = kind == EntryKind::File;
    Some(FolderEntry {
        name: OsString::from_vec(name.to_vec()),
        kind,
        file_id,
        used_at,
        allocated,
        links,
        clone_id,
        clones,
        may_share: is_file && extended_flags & EF_MAY_SHARE_BLOCKS != 0,
        is_mount_point: mount_status & DIR_MNTSTATUS_MNTPOINT != 0,
        is_dataless: flags & SF_DATALESS != 0,
    })
}

/// Returns the bytes that become free if this one file disappears.
pub(crate) fn private_size(folder: &File, name: &OsStr) -> io::Result<u64> {
    let mut request = attrlist {
        bitmapcount: ATTR_BIT_MAP_COUNT,
        reserved: 0,
        commonattr: 0,
        volattr: 0,
        dirattr: 0,
        fileattr: 0,
        forkattr: ATTR_CMNEXT_PRIVATESIZE,
    };
    let name = CString::new(name.as_bytes())?;
    // The length of the answer, and the size.
    let mut answer = [0_u8; size_of::<u32>() + size_of::<u64>()];
    // SAFETY: All pointers live during the call, and the size is the size of the
    // answer.
    let result = unsafe {
        libc::getattrlistat(
            folder.as_raw_fd(),
            name.as_ptr(),
            (&raw mut request).cast::<c_void>(),
            answer.as_mut_ptr().cast::<c_void>(),
            answer.len(),
            u64::from(FSOPT_NOFOLLOW | FSOPT_ATTR_CMN_EXTENDED),
        )
    };
    if result != 0 {
        return Err(io::Error::last_os_error());
    }
    let mut fields = Fields(&answer);
    fields.u32();
    Ok(fields.u64().unwrap_or(0))
}

/// Moves an item only if the new path is free. No part of both paths can be a
/// symbolic link, except for the item itself.
pub(crate) fn rename_exclusive(from: &Path, to: &Path) -> io::Result<()> {
    let from = CString::new(from.as_os_str().as_bytes())?;
    let to = CString::new(to.as_os_str().as_bytes())?;
    // SAFETY: The paths live during the call.
    let result = unsafe {
        libc::renamex_np(
            from.as_ptr(),
            to.as_ptr(),
            libc::RENAME_EXCL | RENAME_NOFOLLOW_ANY,
        )
    };
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, os::unix::fs::symlink, process::Command};

    use super::*;

    #[test]
    fn the_attributes_are_the_ones_of_the_standard_library() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().canonicalize().unwrap();
        fs::write(root.join("file"), vec![7; 50_000]).unwrap();
        fs::hard_link(root.join("file"), root.join("second name")).unwrap();
        fs::write(root.join("値.txt"), "x").unwrap();
        fs::create_dir(root.join("folder")).unwrap();
        symlink("file", root.join("link")).unwrap();
        let entries = FolderReader::new()
            .read(&open_folder(&root).unwrap())
            .unwrap();
        assert_eq!(entries.len(), 5);
        for entry in entries {
            let metadata = fs::symlink_metadata(root.join(&entry.name)).unwrap();
            let kind = if metadata.is_file() {
                EntryKind::File
            } else if metadata.is_dir() {
                EntryKind::Folder
            } else {
                EntryKind::Other
            };
            assert_eq!(entry.kind, kind, "{:?}", entry.name);
            assert_eq!(entry.file_id, metadata.ino());
            assert_eq!(entry.used_at, metadata.mtime().max(metadata.atime()));
            assert!(!entry.is_mount_point && !entry.is_dataless);
            if kind == EntryKind::File {
                assert_eq!(entry.allocated, metadata.blocks() * 512);
                assert_eq!(u64::from(entry.links), metadata.nlink());
            }
        }
    }

    #[test]
    fn a_large_folder_needs_more_than_one_buffer() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().canonicalize().unwrap();
        for index in 0..3000 {
            fs::write(root.join(format!("{index:0200}")), "").unwrap();
        }
        let entries = FolderReader::new()
            .read(&open_folder(&root).unwrap())
            .unwrap();
        assert_eq!(entries.len(), 3000);
    }

    #[test]
    fn a_clone_shares_its_blocks() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().canonicalize().unwrap();
        fs::write(root.join("a"), vec![7; 200_000]).unwrap();
        let status = Command::new("/bin/cp")
            .arg("-c")
            .args([root.join("a"), root.join("b")])
            .status()
            .unwrap();
        assert!(status.success());
        fs::write(root.join("c"), vec![7; 200_000]).unwrap();
        // The file system writes the blocks with a delay.
        Command::new("/bin/sync").status().unwrap();
        let handle = open_folder(&root).unwrap();
        let mut entries = FolderReader::new().read(&handle).unwrap();
        entries.sort_by(|a, b| a.name.cmp(&b.name));
        let [a, b, c] = &entries[..] else {
            panic!("three files");
        };
        assert_eq!(a.clone_id, b.clone_id);
        assert_ne!(a.clone_id, c.clone_id);
        assert_eq!((a.clones, b.clones), (2, 2));
        assert!(a.may_share && b.may_share && !c.may_share);
        assert_eq!(c.clones, 1);
        assert_eq!(private_size(&handle, &a.name).unwrap(), 0);
        assert_eq!(private_size(&handle, &c.name).unwrap(), c.allocated);
    }

    #[test]
    fn a_link_in_the_path_is_an_error() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().canonicalize().unwrap();
        fs::create_dir_all(root.join("real/inner")).unwrap();
        symlink("real", root.join("link")).unwrap();
        assert!(open_folder(&root.join("real/inner")).is_ok());
        assert!(open_folder(&root.join("link/inner")).is_err());
        assert!(open_folder(&root.join("link")).is_err());
    }

    #[test]
    fn a_rename_replaces_nothing() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().canonicalize().unwrap();
        fs::write(root.join("a"), "a").unwrap();
        fs::write(root.join("b"), "b").unwrap();
        assert!(rename_exclusive(&root.join("a"), &root.join("b")).is_err());
        assert_eq!(fs::read_to_string(root.join("b")).unwrap(), "b");
        symlink(".", root.join("link")).unwrap();
        assert!(rename_exclusive(&root.join("a"), &root.join("link/c")).is_err());
        assert!(rename_exclusive(&root.join("link/a"), &root.join("c")).is_err());
        rename_exclusive(&root.join("a"), &root.join("c")).unwrap();
        assert!(root.join("c").exists());
    }
}
