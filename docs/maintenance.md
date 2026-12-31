# Maintenance catalogs

The document is for developers who add or change an entry of the four catalogs in `crates/pumice_core`: tasks, hidden settings, locations, and symptoms.

- [Conditions for an entry](#conditions-for-an-entry)
- [Commands that Pumice does not use](#commands-that-pumice-does-not-use)
- [Tasks that the catalog leaves out](#tasks-that-the-catalog-leaves-out)
- [Settings that the catalog leaves out](#settings-that-the-catalog-leaves-out)
- [Locations that the catalog leaves out](#locations-that-the-catalog-leaves-out)

## Conditions for an entry

A task, a setting, and a location need a source in the field `sources`. Each entry also needs a proof on macOS 26:

| Entry | Proof |
| --- | --- |
| Task | The command exists in macOS 26. The manual page, the help text, or a document of Apple describes the effect. |
| Setting | A program of macOS 26.7 contains the name, and a document describes the effect. Nobody confirmed each visible effect on a screen. |
| Location of a tool | A document of the tool or an article names the folder. |
| Symptom | None. A symptom only refers to tasks and to pages of Pumice. |

The other fields of a location must agree with the text in `effect`:

| Field | Condition |
| --- | --- |
| `recovery` | Use `Automatic` only if macOS or a tool creates all data again. Use `Partial` or `Never` in all other cases. |
| `parts` | The field must not include a folder with logins, settings, or work of the user. If a tool keeps logins, settings, or work next to a cache, list the names of the cache folders in `Parts::Named`. |
| `access` | The field names the permission that macOS needs before macOS lets Pumice read the folder. |

- **Major version of macOS:** Check the entries again after each major version of macOS.
- **Check of the catalogs:** The [check on a temporary Mac](development.md#check-the-catalogs-on-a-temporary-mac) performs all tasks and changes all settings.

## Commands that Pumice does not use

Pumice does not read or change the state of System Integrity Protection and Gatekeeper. Pumice does not use the following commands:

- `csrutil`
- `spctl`
- `tccutil`
- `bputil`
- `kmutil`
- `kextload`
- `kextutil`
- `sfltool`

## Tasks that the catalog leaves out

| Task | Reason |
| --- | --- |
| Reset the icon cache | macOS 26 contains no tool for the icon cache, and a system user owns the files. No document confirms a method. |
| Run the `periodic` scripts | macOS 26 does not contain `periodic`. `BACKGROUND_JOBS` explains the jobs that macOS performs instead. |
| Start `newsyslog` or `tmp_cleaner` | macOS starts both programs on a schedule. The manual of `tmp_cleaner` asks users not to start the program. |
| `lsregister -gc` | No document confirms that the command removes duplicates in the Open With menu. |
| `lsregister -kill` | The option `-kill` does not exist in macOS 26. |
| Repair permissions | macOS protects the files of the system, and Disk Utility does not offer the function. |
| `launchctl kickstart` for the audio service | macOS 14.4 and later block the command. The task uses `killall coreaudiod`. |
| Release memory | macOS uses free memory for files on purpose. |
| `brew cleanup` | The command also runs `brew autoremove`, which uninstalls packages that no other package needs. Pumice moves only the downloads to the Trash. |

## Settings that the catalog leaves out

| Setting | Reason |
| --- | --- |
| `expose-animation-duration`, `single-app`, `no-glass`, `DSDontWriteUSBStores`, `DoNotOfferNewDisksForBackup`, `disableHotPlug`, `PMPrintingExpandedStateForPrint`, `NSNavPanelExpandedStateForSaveMode2`, `CGFontRenderingFontSmoothingDisabled`, `QLEnableTextSelection` | The programs of macOS 26.7 do not contain the name. |
| `springboard-*` | macOS 26 has no Launchpad. |
| `static-only` | The setting removes the icons from the Dock, and users report that the icons do not return. |
| `_FXShowPosixPathInTitle` | Users report that the setting has no effect in macOS 26. |
| `TSMLanguageIndicatorEnabled` | The effect is not certain. |
| Settings of Safari, Mail, and TextEdit | macOS protects the files of the settings, so Pumice would need Full Disk Access. |
| `showWindowTitlebarIcons` | macOS protects the file of the setting. |
| Settings of Xcode | Nobody confirmed the settings with the latest version of Xcode. |
| Settings with a control in the System Settings | The System Settings already offer the control. |

## Locations that the catalog leaves out

| Location | Reason |
| --- | --- |
| Device support files of watchOS | No document names the folder. |
| Toolchains of rustup | The toolchains are installed programs, not a cache. |
| Old versions of Homebrew packages | Only `brew cleanup` knows which versions are safe to remove. |
| Profiles in `~/Library/Caches/ms-playwright` | The Playwright MCP server and the Playwright command line keep profiles in the folder. A profile can contain the logins of the user. |
| `~/Library/Caches` as a whole | Some apps keep data in the folder that the apps cannot create again. |
| `/Library` and `/private/var` | The folders belong to macOS and to all users. |
