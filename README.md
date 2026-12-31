<div align="center">

<img src="docs/images/icon.png" alt="Icon of Pumice" width="112">

# Pumice

**Pumice fixes a symptom of your Mac, and shows what each step changes before you run the step**

[![CI](https://github.com/seijikohara/pumice/actions/workflows/ci.yml/badge.svg?branch=develop)](https://github.com/seijikohara/pumice/actions/workflows/ci.yml)
[![Latest release](https://img.shields.io/github/v/release/seijikohara/pumice?label=release)](https://github.com/seijikohara/pumice/releases/latest)
[![macOS 26 or later](https://img.shields.io/badge/macOS-26_or_later-blue)](#install)
[![License](https://img.shields.io/github/license/seijikohara/pumice)](LICENSE)

[Install](#install) | [First steps](#first-steps) | [Performance](#performance) | [Limits](#limits) | [User guide](docs/guide.md) | [Contribute](CONTRIBUTING.md)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/symptoms-dark.png">
  <img src="docs/images/symptoms-light.png" alt="A list of symptoms, and the steps for the symptom “Spotlight does not find a file”. The first step shows its changes, its losses, the way back, the time, and the command.">
</picture>

</div>

Pumice is a maintenance app for Macs with Apple silicon.

- **Symptoms:** Select one of 15 problems, such as "Spotlight does not find a file". Pumice shows the steps for the problem, and starts with the step that changes the least.
- **Explanations before each step:** Before you run a task, Pumice shows the command, the changes, your losses, the way back, and the time.
- **Undo:** Pumice returns moved files, hidden settings, and startup agents to their earlier state. The history lists each operation.
- **Developer caches:** Pumice measures the data of Xcode, Cargo, npm, Gradle, Homebrew, and other tools. An explanation for each folder describes what happens after a removal.
- **Large files:** A search finds the large files in your home folder. An option also shows the large files of apps and tools, and names the app or the folder that owns each file.
- **Hidden settings:** Change 25 settings of macOS beyond the values that the System Settings offer.
- **Startup items:** See each program that starts by itself, the developer who signed the program, and whether the item is broken.
- **Health:** Check the disk, the battery, the backup, the disk encryption, the updates, and the memory.
- **No network access:** Pumice contains no account, no telemetry, and no search for updates.

The name comes from the stone that people use to smooth and clean a surface.

## Install

| Requirement | Value |
| --- | --- |
| Mac | Apple silicon. Pumice does not support an Intel processor. |
| macOS | 26 or later. The commands and the hidden settings were checked only with macOS 26. |

### Install with Homebrew

1. Run the command:

   ```sh
   brew install --cask seijikohara/tap/pumice
   ```

2. [Approve the app](#approve-the-app).

| Task | Command |
| --- | --- |
| Update the app | `brew upgrade --cask pumice` |
| Remove the app | `brew uninstall --cask pumice` |
| Remove the app, your settings, and the history with the earlier values | `brew uninstall --zap --cask pumice` |
| Install the nightly build | `brew install --cask seijikohara/tap/pumice@nightly` |
| Update the nightly build | `brew upgrade --cask pumice@nightly` |

- **Release:** The cask contains a new release within one day.
- **Nightly build:** The build contains the latest commit of the `develop` branch. `brew upgrade` skips the build unless you name the cask, because the build has no version.
- **One cask:** You can install only one of the two casks at the same time.
- **Your changes:** The changes that you made with Pumice stay on your Mac after the removal of the app.
- **Hidden settings:** To return the hidden settings, click **Reset all to the earlier values…** on the page **Hidden settings** before you remove the app.

### Install without Homebrew

1. Download a build:

   | Build | Content | Download |
   | --- | --- | --- |
   | Release | The latest release, from the `main` branch | [`Pumice-arm64.zip`](https://github.com/seijikohara/pumice/releases/latest/download/Pumice-arm64.zip) |
   | Nightly | The latest commit of the `develop` branch | [`Pumice-nightly-arm64.zip`](https://github.com/seijikohara/pumice/releases/download/nightly/Pumice-nightly-arm64.zip) |

2. Open the archive.
3. Move **Pumice** to the **Applications** folder.
4. [Approve the app](#approve-the-app).

> [!NOTE]
> Pumice does not update itself. To update the app, repeat the steps.

### Approve the app

macOS blocks the first start of Pumice, because Apple has not notarized the app.

- **Reason:** The notarization needs a paid Apple Developer account, which the project does not have.
- **Repetition:** macOS asks again after each update, because macOS cannot recognize two builds as the same app.

> [!IMPORTANT]
> Approve the app only if you trust the repository.

1. Open **Pumice**. macOS shows a warning.
2. In the warning, select **Done**, not **Move to Trash**.
3. Open **System Settings** > **Privacy & Security**.
4. Under **Security**, select **Open Anyway** next to the message about Pumice. The button disappears about one hour after step 1.
5. Enter your login password.

Apple describes the steps in [Safely open apps on your Mac](https://support.apple.com/en-us/102445).

### Verify the download

GitHub signs a record of the origin of each build.
Before you open the archive, run the command to make sure that the repository produced your download:

```sh
gh attestation verify Pumice-arm64.zip --repo seijikohara/pumice
```

- **Nightly build:** Use the name of the nightly archive, `Pumice-nightly-arm64.zip`.
- **Error:** If the command reports an error, delete the archive, and download the archive again.

## First steps

| Goal | Action |
| --- | --- |
| See what needs your attention | Press <kbd>⌘1</kbd>, and read the first checks. |
| Solve a problem | Press <kbd>⌘2</kbd>, select the symptom, and follow the steps. |
| Find what uses the disk space | Press <kbd>⌘3</kbd>, and click **Measure**. |
| Remove a cache | Select the cache in the list, and click **Move … to the Trash…**. |
| Change a hidden setting | Press <kbd>⌘4</kbd>, and change the value. |
| Stop an agent that starts at login | Press <kbd>⌘5</kbd>, and turn the switch of the agent off. |
| Undo a change | Press <kbd>⌘6</kbd>, and click **Undo** next to the change. |
| Find a command, a symptom, or a setting | Press <kbd>⌘K</kbd>. |

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/disk-space-dark.png">
  <img src="docs/images/disk-space-light.png" alt="The page Disk space with a layer for each folder, and the list of the developer caches with their sizes">
</picture>

The [user guide](docs/guide.md) explains all pages, all tasks, and all keyboard shortcuts.

## Privacy

Pumice opens no network connection itself.

- **Links:** A link opens your browser. The links lead to the sources of the explanations and to the repository of Pumice.
- **Commands of other tools:** A cleaning command, such as `pnpm store prune`, belongs to another tool. The settings of the tool decide whether the command uses the network.
- **History:** The history stays on your Mac, in `~/Library/Application Support/Pumice/history.json`. The file contains commands, paths, output, and earlier values.

The user guide lists [everything that Pumice stores](docs/guide.md#what-pumice-stores).

## Performance

| State | Measurement | Value |
| --- | --- | --- |
| Open window | Memory | 28 MB |
| Open window without use | CPU time in 10 min | 0.02 s |
| Measurement of 908,709 files | Time | 8.4 to 14.7 s |
| Measurement of 908,709 files | Highest memory | About 137 MB |
| On the disk | Size of the app | 22 MB |

<details>
<summary>Conditions of the measurement</summary>

- **Build:** A release build on December 31, 2026
- **Mac:** Apple M2 Pro with 32 GB of memory and macOS 26.7.5
- **Memory:** The physical footprint that the command `footprint` reports
- **Open window:** The page **Health** was open, and the display slept.
- **Files:** All folders of the page **Disk space**, except for the protected folders. Other programs ran at the same time.
- **Program for the measurement of the files:** The example `measure`, which uses the same code as the app without a window

</details>

## Limits

### Disk space

- **Free space:** The free space grows only after you empty the Trash, because the Trash keeps the moved items.
- **Shared files:** Files on APFS can share their data. The free space can then grow less than the size of the files, and Pumice shows a warning if the difference is large.
- **Files of apps and tools:** Pumice only shows the large files in your Library folder and in hidden folders such as `.git`. The files cannot move to the Trash, because a missing file can damage the app that owns the file.
- **Long searches:** A search for large files ends after 5 minutes. Each of the two lists, your files and the files of apps and tools, contains at most the 10,000 largest files.
- **Closed folders:** A search leaves out the folders that Pumice cannot read, and shows their number.
- **iCloud:** If iCloud synchronizes a file, a move to the Trash also removes the file from your other devices. Pumice shows a warning before the move.

### Tasks and settings

- **No undo for tasks:** You cannot undo a task or a cleaning command, because both act immediately and do not use the Trash. Pumice shows the consequences before you run the task or the command.
- **Tasks without a result:** If Pumice ends during a task or cannot write the result, the history shows **Unknown**. The entry explains how to check the effect.
- **Administrator tasks:** Five tasks need the password of an administrator. After you enter the password, Pumice cannot stop the task, because macOS does not let Pumice stop a command of the administrator.
- **Visible effects:** A workflow of the project runs all tasks and changes all hidden settings on a temporary Mac of GitHub. The workflow cannot see the screen, so the workflow does not confirm a visible effect.

### macOS

- **Startup items:** Pumice starts and stops only the launch agents in your own `LaunchAgents` folder. For all other items, use the System Settings.
- **Permissions:** Without Full Disk Access, Pumice cannot read some folders, the last backup, and the login items. The user guide explains [the effects](docs/guide.md#give-full-disk-access).
- **Security settings:** Pumice does not read or change System Integrity Protection and Gatekeeper, because both protect your Mac.

### Scope

- **No scheduled cleaning:** Pumice does not clean on a schedule. macOS creates a removed cache again, and performs its own maintenance.
- **Other functions:** Pumice does not search for malware, uninstall apps, or release memory.
- **Language:** The app is available only in English.

[Maintenance catalogs](docs/maintenance.md) lists the procedures that Pumice leaves out, with the reasons.

## Prior art

| Project | Idea |
| --- | --- |
| [OnyX](https://www.titanium-software.fr/en/onyx.html) | One app for the maintenance tasks and the hidden settings of macOS |

Pumice is an independent project and contains no code from the listed product.

## License

- **Pumice:** [MIT license](LICENSE)
- **Dependencies:** The app contains the licenses in `Contents/Resources/ThirdPartyLicenses.txt`.
