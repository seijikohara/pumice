# Maintenance catalogs

Pumice contains four catalogs in `crates/pumice_core`: tasks, hidden settings, locations, and symptoms. This document describes the conditions for an entry, and the entries that the catalogs leave out.

## Conditions for an entry

A task, a setting, and a location need a source in their `sources` field. They also need one of these proofs on macOS 26:

- A task uses a command that exists in macOS 26. Its manual page, its help text, or a document of Apple describes the effect.
- A setting has a name that a program of macOS 26.7 contains, and a document describes its effect. Nobody confirmed each visible effect on a screen.
- A location of a tool has a document of the tool or an article that names the folder.

The fields of a location must also agree with its text in `effect`:

- `recovery` is `Automatic` only if macOS or a tool creates all data again. Use `Partial` or `Never` in all other cases.
- `parts` must not include a folder with logins, settings, or work of the user. If a tool mixes such folders with its cache, list the names of the cache folders in `Parts::Named`.
- `access` names the permission that macOS needs before it lets Pumice read the folder.

A symptom has no source of its own, because it only refers to tasks and to pages of Pumice.

Check the entries again after each new major version of macOS.
The [check of the catalogs](development.md#check-the-catalogs-on-a-temporary-mac) performs all tasks and changes all settings on a temporary Mac.

## Commands that Pumice does not use

Pumice does not use `csrutil`, `spctl`, `tccutil`, `bputil`, `kmutil`, `kextload`, `kextutil`, and `sfltool`. It does not read or change the state of System Integrity Protection and Gatekeeper.

## Tasks that the catalog leaves out

| Task | Reason |
| --- | --- |
| Reset the icon cache | macOS 26 contains no tool for it, and a system user owns the files. No document confirms a method |
| Run the `periodic` scripts | macOS 26 does not contain `periodic`. `BACKGROUND_JOBS` explains the jobs that replace it |
| Start `newsyslog` or `tmp_cleaner` | macOS starts them on a schedule. The manual of `tmp_cleaner` asks users not to start it |
| `lsregister -gc` | No document confirms that it removes duplicates in the Open With menu. The option `-kill` does not exist anymore |
| Repair permissions | macOS protects its own files, and Disk Utility does not offer the function anymore |
| `launchctl kickstart` for the audio service | macOS blocks it since version 14.4. The task uses `killall coreaudiod` |
| Release memory | macOS uses free memory for files on purpose |
| `brew cleanup` | It also runs `brew autoremove`, which uninstalls packages that no other package needs. Pumice moves only the downloads to the Trash |

## Settings that the catalog leaves out

| Setting | Reason |
| --- | --- |
| `expose-animation-duration`, `single-app`, `no-glass`, `DSDontWriteUSBStores`, `DoNotOfferNewDisksForBackup`, `disableHotPlug`, `PMPrintingExpandedStateForPrint`, `NSNavPanelExpandedStateForSaveMode2`, `CGFontRenderingFontSmoothingDisabled`, `QLEnableTextSelection` | The programs of macOS 26.7 do not contain the name |
| `springboard-*` | macOS 26 has no Launchpad |
| `static-only` | It removes the icons from the Dock, and users report that they do not return |
| `_FXShowPosixPathInTitle` | Users report that it has no effect in macOS 26 |
| `TSMLanguageIndicatorEnabled` | Its effect is not certain |
| Settings of Safari, Mail, and TextEdit | macOS protects their files, so Pumice would need Full Disk Access |
| `showWindowTitlebarIcons` | macOS protects the file |
| Settings of Xcode | Nobody confirmed them with a present version of Xcode |
| Settings with a control in the System Settings | The System Settings are the right place |

## Locations that the catalog leaves out

| Location | Reason |
| --- | --- |
| Device support files of watchOS | No document names the folder |
| Toolchains of rustup | They are installed programs, not a cache |
| Old versions of Homebrew packages | Only `brew cleanup` knows which versions are safe to remove |
| Profiles in `~/Library/Caches/ms-playwright` | The Playwright MCP server and the Playwright command line keep profiles there. A profile can contain the logins of the user |
| `~/Library/Caches` as a whole | Some apps keep data there that they cannot create again |
| `/Library` and `/private/var` | They belong to macOS and to all users |
