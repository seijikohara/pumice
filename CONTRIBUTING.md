# Contribute to Pumice

This document is for Rust developers who want to change Pumice.

## Build from source

You need [rustup](https://rustup.rs) and the Xcode Command Line Tools.
`rust-toolchain.toml` selects the Rust version.

| Task | Command |
| --- | --- |
| Run the app | `cargo run --release` |
| Build `target/bundle/Pumice.app` | `script/bundle` |
| Run the tests | `cargo test --workspace` |
| Run the linter | `cargo clippy --workspace --all-targets --all-features -- -D warnings` |
| Check the documentation of the code | `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps` |
| Format the code | `cargo fmt --all` |
| Render the images of the documentation | `cargo run -p pumice --example screenshots -- docs/images` |

A build on your own Mac needs no approval.
If the build fails with `xcrun: error: invalid active developer path`, run `xcode-select --install`.

The app that you build works on your own Mac, not on test data.
A task that you run, a setting that you change, and an item that you move are real.

[Development](docs/development.md) describes what the tests change, the checks by hand, the measurements, and the images.

## Source code

| Path | Content |
| --- | --- |
| `crates/pumice_core` | The catalogs, the rules for the health, the parsers, and the history. It contains no `unsafe` code, starts no command, and does not depend on GPUI. |
| `crates/pumice_macos` | All calls to macOS and all commands. All `unsafe` code of the app is in this crate. It does not depend on GPUI. |
| `crates/pumice` | The app: window, pages, menus, and the settings of the app |
| `script/bundle` | Creates and signs the app bundle |
| `script/third-party-licenses` | Collects the licenses of the dependencies for the app bundle |
| `.github/workflows/ci.yml` | Checks each pull request and each commit on `develop` |
| `.github/workflows/build.yml` | Tests a commit and builds the app bundle for the next two workflows |
| `.github/workflows/catalog.yml` | Performs all tasks and changes all hidden settings on a temporary Mac |
| `.github/workflows/nightly.yml` | Replaces the nightly build |
| `.github/workflows/release.yml` | Publishes a release |

These modules contain the most important decisions:

| Module | Content |
| --- | --- |
| `pumice_core/src/symptom.rs` | Lists the symptoms and the order of their tasks |
| `pumice_core/src/task.rs` | Lists the maintenance tasks, their commands, and their effects |
| `pumice_core/src/setting.rs` | Lists the hidden settings and their values |
| `pumice_core/src/location.rs` | Lists the folders that use disk space, and how Pumice removes their contents |
| `pumice_core/src/health.rs` | Decides what the values of the Mac mean |
| `pumice_core/src/history.rs` | Records each change |
| `pumice_macos/src/engine.rs` | Contains `Engine`, the entry point for the app |
| `pumice_macos/src/command.rs` | Runs the commands, also with the rights of an administrator |
| `pumice_macos/src/scan.rs` | Finds the items that use disk space |
| `pumice_macos/src/boundary.rs` | Separates the files of the user from the data of apps and tools, and names the owner of the data |
| `pumice_macos/src/trash.rs` | Moves items to the Trash and back |
| `pumice_macos/src/startup.rs` | Lists the startup items, and stops the ones of the user |
| `pumice_macos/src/quit.rs` | Delays the end of the app until the running operation ends |
| `pumice/src/mac.rs` | Separates the window from the Mac, so the tests can replace the Mac |
| `pumice/src/model` | Holds the state of the pages |
| `pumice/src/ui` | Draws the window |

### Rules for a change

- **Proof for each entry of a catalog:** An entry needs a source and a proof on macOS 26. Read the [conditions](docs/maintenance.md#conditions-for-an-entry) first. After a change of a task or a setting, read the results of the [check on a temporary Mac](docs/development.md#check-the-catalogs-on-a-temporary-mac).
- **Only fixed commands for an administrator:** Each command with the rights of an administrator is a constant in `task.rs`. No input can reach it.
- **No change to the protection of macOS:** Never use a tool in the [list of excluded commands](docs/maintenance.md#commands-that-pumice-does-not-use).
- **No direct deletion:** Move an item to the Trash, or run the command of the tool that owns it.
- **No symbolic links:** Never follow a symbolic link from a measured folder to another folder.
- **No change without a record:** Write each change to the history before it starts, and its result afterwards. Offer the way back if one exists. Only a task or a cleaning command also runs without a record, because nobody can undo it.
- **A check for each task:** Explain in `check` how the user finds out whether an interrupted task did its work.
- **No loss without a question:** Ask before a task or a command deletes data. Name the data in the question.
- **No commands in the core:** `pumice_core` receives text and values, and starts no command.
- **No change to the Mac of the developer:** The tests of the window use the invented Mac in `testing.rs`. A test that uses the real Trash or the real settings needs the attribute `#[ignore]` with a reason. The other tests follow the [rules for the tests](docs/development.md#what-the-tests-change).
- **A next step in each error:** Describe the cause in plain words, and tell the user what to do.
- **Invented names in tests and images:** Never add real names, paths, or apps of your Mac to the repository.
- **A reason for each `unsafe` block:** Describe in a `SAFETY` comment why the call is correct.

## Sign the app with your own certificate

`script/bundle` creates an ad hoc signature by default.
macOS then cannot recognize a new build as the same app, so each build can need the permissions again.
A certificate from your own keychain solves this problem on your own Mac:

1. Open **Keychain Access**, and select **Keychain Access** > **Certificate Assistant** > **Create a Certificate**.
2. Enter a name, such as `Pumice Development`.
3. Select the identity type **Self Signed Root** and the certificate type **Code Signing**.
4. Run the script with the name of the certificate:

   ```sh
   CODESIGN_IDENTITY="Pumice Development" script/bundle
   ```

Never add a certificate or its private key to the repository.

## Branches

| Branch | Content | A new commit publishes |
| --- | --- | --- |
| `develop` | The latest state. This is the default branch. | The prerelease `nightly`, which replaces the previous one |
| `main` | The released state | A release with a new tag |

To submit a change:

1. Create a branch from `develop`.
2. Use [Conventional Commits](https://www.conventionalcommits.org) for the commit messages.
3. Open a pull request to `develop`.
4. Merge the pull request with **Squash and merge** or **Rebase and merge** after the check succeeds.

## Publish a release

1. Open a pull request from `develop` to `main`:

   ```sh
   gh pr create --base main --head develop --title "Release" --body ""
   ```

2. Merge the pull request with **Create a merge commit** after the check succeeds.

The release workflow then tests the commit, builds the app, and creates the tag and the release.
The tag has the format `vYYYY.MM.DD-N`, for example `v2026.12.28-1`.
The date is the date in Japan. `N` counts the releases of that day and starts at 1.

To build the same commit again, run `gh workflow run release.yml --ref main`.
The new release gets the next number.

The [Homebrew tap](https://github.com/seijikohara/homebrew-tap) looks for a new release once a day.
To update the cask immediately, run `gh workflow run update.yml --repo seijikohara/homebrew-tap`.

If the release workflow fails, no release appears. Correct the cause, and run the workflow again.
If the nightly workflow fails, the previous nightly build stays available.

## Protected branches and tags

[Rulesets](https://github.com/seijikohara/pumice/rules) protect the branches and the release tags.
They apply to everyone, including administrators.

| Ruleset | Target | Rules |
| --- | --- | --- |
| `develop` | `develop` | No deletion and no force push. Changes need a pull request, a successful check, and a linear history. |
| `main` | `main` | No deletion and no force push. Changes need a pull request, a successful check, and a merge commit. |
| `release tags` | `v*` | A tag cannot move, and nobody can delete it. |

The tag `nightly` has no protection, because it moves with each nightly build.
