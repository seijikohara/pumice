# Development

This document adds details to [Contribute to Pumice](../CONTRIBUTING.md), which describes the crates, the commands for the checks, the rules, and the releases.
[Maintenance catalogs](maintenance.md) describes the conditions for the entries of the catalogs.

## What the tests change

The command `cargo test --workspace` runs on the Mac of the developer, so its tests follow these rules:

- They do not move files to the real Trash, and they do not read or change the real settings.
- They create files only in temporary folders.
- They create launch agents only in temporary folders, and they never load one. A script in the same folder replaces `launchctl`.
- They compile the scripts for an administrator with `osacompile`, and they never run one. macOS shows no password window.
- They do not run a task that changes something.

Some tests need the real Trash or the real settings. They have the attribute `#[ignore]` with the reason, and `ci.yml` runs them on a temporary Mac of GitHub:

- **Trash:** The tests move temporary files to the Trash and back.
- **Settings:** The tests change only the user defaults of the test program and domains that start with `io.github.seijikohara.pumice.tests`. The end of each test removes its files from `~/Library/Preferences`.

> [!CAUTION]
> The command `cargo test --workspace -- --ignored` uses the Trash and changes the settings of the Mac that runs it. Do not run it on your own Mac.

Test these functions by hand on a Mac that you can change:

- The visible effect of each task and of each setting
- The password window for the tasks of an administrator
- The start and the stop of a launch agent
- The commands of `Removal::Command`
- The way back from the Trash without Full Disk Access
- The Quit command of the Dock and a logout during a running operation
- The move of a file that iCloud synchronizes

## Check the catalogs on a temporary Mac

The example `check_catalog` performs all tasks and changes all hidden settings. The workflow `catalog.yml` starts the example on a temporary Mac of GitHub:

- **Pull request:** The workflow runs if the pull request changes a catalog, the code that runs the commands, or the check.
- **By hand:** Run `gh workflow run catalog.yml --ref <branch>`.

> [!CAUTION]
> The example deletes caches, print jobs, and snapshots. Never set the variable `PUMICE_CHANGES_THE_MAC` on your own Mac.

Without the value `true` in both `GITHUB_ACTIONS` and `PUMICE_CHANGES_THE_MAC`, the example fails and changes nothing.

The summary of the run contains a table with the result of each entry:

| Entry | Steps of the check |
| --- | --- |
| Task of the user | Performs the task with `Engine::run_task` |
| Spotlight index | Compares the files of the index on both volumes before and after the task. The check does not wait for the end of the new index. |
| Task of an administrator | Runs the same programs and arguments with `sudo -n`, because nobody can enter a password |
| Hidden setting | Writes and reads each value with the functions of the app. After a restart of the reader, the check reads the value again and restores the earlier one. |

| Result | Meaning |
| --- | --- |
| **Confirmed** | A program can read the effect, such as a new process number or an empty print queue. |
| **Not confirmed** | No program could read the effect. The row contains the reason. |
| **Failed** or **Missing** | A command failed, or the effect contradicts the catalog. |

Each result except for **Confirmed** is a failure. The check continues with the next entry, and fails at its end.

The constant `EXCEPTIONS` in `tasks.rs` lists the tasks that can have the result **Not confirmed** without a failure:

| Task | Reason |
| --- | --- |
| Show the local snapshots, Delete the local snapshots | The images of GitHub stop Time Machine, so the check cannot always create a snapshot. |

- **Screen:** The check cannot see the visible effect.
- **Login:** The check cannot log out. For a setting that needs a new login, the check restarts only the settings service.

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
| `NSAppDataUsageDescription` | Pumice measures the disk image of Docker Desktop, which is in the data of another app. A search can also read the sizes of other files of apps. |
| `NSDesktopFolderUsageDescription` | A search in the Desktop folder reads its files. |
| `NSDocumentsFolderUsageDescription` | A search in the Documents folder reads its files. |
| `NSDownloadsFolderUsageDescription` | Pumice looks for installers in the Downloads folder. A search can also read its files. |

`LSMinimumSystemVersion` also selects the oldest system for the compiler, because `script/bundle` reads it.

Do not add `LSMultipleInstancesProhibited`. It prevents that two users run the app at the same time.
`instance.rs` limits the app to one running instance for each user instead.
