# Development

The document is for developers of Pumice who test, measure, or draw the app.

- [Contribute to Pumice](../CONTRIBUTING.md) describes the crates, the commands for the checks, the rules, and the releases.
- [Maintenance catalogs](maintenance.md) describes the conditions for the entries of the catalogs.

## What the tests change

The command `cargo test --workspace` runs on the Mac of the developer, so the tests follow rules:

- **Trash and settings:** The tests do not move files to the real Trash, and do not read or change the real settings.
- **Files:** The tests create files only in temporary folders.
- **Launch agents:** The tests create launch agents only in temporary folders, and never load an agent. A script in the same folder replaces `launchctl`.
- **Administrator:** The tests compile the scripts for an administrator with `osacompile`, and never run a script. macOS shows no password window.
- **Tasks:** The tests do not run a task that changes something.

### Tests on a temporary Mac

Some tests need the real Trash or the real settings. The tests have the attribute `#[ignore]` with the reason, and `ci.yml` runs them on a temporary Mac of GitHub:

- **Trash:** The tests move temporary files to the Trash and back.
- **Settings:** The tests change only the user defaults of the test program and domains that start with `io.github.seijikohara.pumice.tests`. The end of each test removes the files of the domains from `~/Library/Preferences`.

> [!CAUTION]
> The command `cargo test --workspace -- --ignored` uses the Trash and changes the settings of the Mac that runs the command. Do not run the command on your own Mac.

### Checks by hand

Test the following functions by hand on a Mac that you can change:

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
- **Protection of your Mac:** The example needs the value `true` in both `GITHUB_ACTIONS` and `PUMICE_CHANGES_THE_MAC`. Without both values, the example fails and changes nothing.

> [!CAUTION]
> The example deletes caches, print jobs, and snapshots. Never set the variable `PUMICE_CHANGES_THE_MAC` on your own Mac.

### Steps of the check

The check changes the settings first, because some tasks delete databases that apps need. The tasks that need a new login or a restart are at the end.

| Entry | Steps |
| --- | --- |
| Task of the user | Performs the task with `Engine::run_task` |
| Task of an administrator | Runs the same programs and arguments with `sudo -n`, because nobody can enter a password |
| Spotlight index | Compares the files of the index on both volumes before and after the task. The check does not wait for the end of the new index. |
| List of apps and file types | Compares the number of the database file before and after the task. A restart of the service `lsd` has the effect of a restart of the Mac. |
| Hidden setting | 1. Writes and reads each value with the functions of the app.<br>2. Restarts the reader of the setting.<br>3. Waits until the file in `~/Library/Preferences` has the last value.<br>4. Restarts the settings service `cfprefsd`, and waits until the new service has the last value.<br>5. Restores the earlier value. |

### Results of the check

The summary of the run contains a table with the result of each entry:

| Result | Meaning |
| --- | --- |
| **Confirmed** | A program can read the effect, such as a new process number or an empty print queue. |
| **Not confirmed** | No program could read the effect. The row contains the reason. |
| **Failed** or **Missing** | A command failed, or the effect contradicts the catalog. |

- **Failure:** Each result except for **Confirmed** is a failure. The check continues with the next entry, and fails at the end.
- **Exceptions:** The constant `EXCEPTIONS` in `tasks.rs` lists the tasks that can have the result **Not confirmed** without a failure. The row then contains **Permitted** with the reason.

| Exception | Reason |
| --- | --- |
| Show the local snapshots | The images of GitHub stop Time Machine, so the check cannot always create a snapshot. |
| Delete the local snapshots | The images of GitHub stop Time Machine, so the check cannot always create a snapshot. |

The check has two limits:

- **Screen:** The check cannot see the visible effect.
- **Login:** The check cannot log out. For a setting that needs a new login, the check restarts only the settings service.

## Measure the time

The example `measure` prints the time of each function that only reads:

```sh
cargo run --release -p pumice_macos --example measure -- ~/git
```

- **Arguments:** The arguments are the folders in which the example searches for the build folders of Cargo.
- **Protected folders:** The example leaves out the folders that macOS protects.
- **Two runs:** Run the example two times. The first run reads from the disk, and the second run reads from the memory.

## Draw the images

The example `screenshots` draws the images of the documentation without a visible window:

```sh
cargo run -p pumice --example screenshots -- docs/images
```

To draw all states of the pages, select another folder:

```sh
cargo run -p pumice --example screenshots -- target/screenshots --all
```

- **Selection:** A name after the folder limits the images, such as `symptoms`.
- **Content:** The images show an invented Mac, so the images contain no data of your Mac.

## Change Info.plist

The file `resources/Info.plist` contains the properties of the app bundle. macOS shows the following texts when macOS asks for the access to a protected folder:

| Key | Reason |
| --- | --- |
| `NSAppDataUsageDescription` | Pumice measures the disk image of Docker Desktop, which is in the data of another app. A search can also read the sizes of other files of apps. |
| `NSDesktopFolderUsageDescription` | A search in the Desktop folder reads the files of the folder. |
| `NSDocumentsFolderUsageDescription` | A search in the Documents folder reads the files of the folder. |
| `NSDownloadsFolderUsageDescription` | Pumice looks for installers in the Downloads folder. A search can also read the files of the folder. |

- **Oldest system:** `LSMinimumSystemVersion` also selects the oldest system for the compiler, because `script/bundle` reads the key.
- **One instance:** Do not add `LSMultipleInstancesProhibited`, because the key prevents that two users run the app at the same time. `instance.rs` limits the app to one running instance for each user.
