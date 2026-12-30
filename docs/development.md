# Development

This document adds details to [Contribute to Pumice](../CONTRIBUTING.md), which describes the crates, the commands for the checks, the rules, and the releases.
[Maintenance catalogs](maintenance.md) describes the conditions for the entries of the catalogs.

## What the tests change

The tests run on the Mac of the developer, so they follow these rules:

- They change settings only in domains that start with `io.github.seijikohara.pumice.tests`. macOS keeps an empty file for each of these domains in `~/Library/Preferences`, and the end of each test removes it.
- They create files only in temporary folders. Some of these files move to the Trash and back.
- They create launch agents only in temporary folders, and they never load one. A script in the same folder replaces `launchctl`.
- They compile the scripts for an administrator with `osacompile`, and they never run one. macOS shows no password window.
- They do not run a task that changes something.

Test these functions by hand on a Mac that you can change:

- Each task of the catalog, except the tasks that only list something
- The visible effect of each setting
- The start and the stop of a launch agent
- The commands of `Removal::Command`
- The way back from the Trash without Full Disk Access
- The Quit command of the Dock and a logout during a running operation
- The move of a file that iCloud synchronizes

## Measurements

The example `measure` prints the time of each function that only reads. It leaves out the folders that macOS protects. The arguments are folders in which it searches for the build folders of Cargo.

```sh
cargo run --release -p pumice_macos --example measure -- ~/git
```

Run it two times. The first run reads from the disk, and the second run reads from the memory.

## Images

The following command draws the images of the documentation without a visible window:

```sh
cargo run -p pumice --example screenshots -- docs/images
```

To draw all states of the pages, select another folder:

```sh
cargo run -p pumice --example screenshots -- target/screenshots --all
```

A name after the folder limits the images, such as `symptoms`.
The images show an invented Mac, so they contain no data of your Mac.

## Info.plist

macOS shows these texts when it asks for the access to a protected folder:

| Key | Reason |
| --- | --- |
| `NSAppDataUsageDescription` | Pumice measures the disk image of Docker Desktop, which is in the data of another app. |
| `NSDesktopFolderUsageDescription` | A search in the Desktop folder reads its files. |
| `NSDocumentsFolderUsageDescription` | A search in the Documents folder reads its files. |
| `NSDownloadsFolderUsageDescription` | Pumice looks for installers in the Downloads folder. A search can also read its files. |

`LSMinimumSystemVersion` also selects the oldest system for the compiler, because `script/bundle` reads it.

Do not add `LSMultipleInstancesProhibited`. It prevents that two users run the app at the same time.
`instance.rs` limits the app to one running instance for each user instead.
