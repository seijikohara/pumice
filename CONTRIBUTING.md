# Contribute to Pumice

The document is for Rust developers who want to change Pumice.

- **Language:** Pumice is a native macOS app, written in Rust.
- **User interface:** [GPUI](https://gpui.rs) draws the window on the GPU.
- **Data:** The app keeps the history and the earlier values of the settings in a JSON file. The user defaults of macOS keep the settings of the app.

[Development](docs/development.md) describes what the tests change, the checks by hand, the measurements, and the images.

## Build from source

You need [rustup](https://rustup.rs) and the Xcode Command Line Tools. `rust-toolchain.toml` selects the Rust version.

| Task | Command |
| --- | --- |
| Run the app | `cargo run --release` |
| Build `target/bundle/Pumice.app` | `script/bundle` |
| Run the tests | `cargo test --workspace` |
| Run the linter | `cargo clippy --workspace --all-targets --all-features -- -D warnings` |
| Check the documentation of the code | `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps` |
| Format the code | `cargo fmt --all` |
| Render the images of the documentation | `cargo run -p pumice --example screenshots -- docs/images` |

- **Approval:** A build on your own Mac needs no approval.
- **Missing tools:** If the build fails with `xcrun: error: invalid active developer path`, run `xcode-select --install`.

> [!WARNING]
> Your build works on your own Mac, not on test data. A task that you run, a setting that you change, and an item that you move are real.

## Source code

The workspace has three crates:

| Crate | Content | Rule |
| --- | --- | --- |
| `crates/pumice_core` | The catalogs, the rules for the health, the parsers, and the history | No `unsafe` code, no commands, and no dependency on GPUI |
| `crates/pumice_macos` | All calls to macOS and all commands | All `unsafe` code of the app, and no dependency on GPUI |
| `crates/pumice` | The app: window, pages, menus, and the settings of the app | Calls to macOS only through `pumice_macos`. The pages use the interface in `mac.rs`. |

Each operation that changes the Mac follows the same path:

```mermaid
flowchart TD
    click["The user confirms an operation in pumice/src/ui"]
    engine["Engine in pumice_macos/src/engine.rs gets the operation"]
    before{"Can the engine write the operation to the history?"}
    undo{"Can the user undo the operation?"}
    run["The engine performs the operation"]
    refuse["The operation does not start"]
    after["The engine adds the result to the history"]
    click --> engine --> before
    before -- Yes --> run
    before -- No --> undo
    undo -- Yes --> refuse
    undo -- No --> run
    run --> after
```

### Files

| Path | Content |
| --- | --- |
| `crates/pumice_core/src/symptom.rs` | The symptoms and the order of their tasks |
| `crates/pumice_core/src/task.rs` | The maintenance tasks, their commands, and their effects |
| `crates/pumice_core/src/setting.rs` | The hidden settings and their values |
| `crates/pumice_core/src/location.rs` | The folders that use disk space, and how Pumice removes their contents |
| `crates/pumice_core/src/health.rs` | Decides what the values of the Mac mean |
| `crates/pumice_core/src/history.rs` | The entries of the history and their results |
| `crates/pumice_macos/src/engine.rs` | `Engine`, the entry point for the app |
| `crates/pumice_macos/src/command.rs` | Runs the commands, also with the rights of an administrator |
| `crates/pumice_macos/src/scan.rs` | Finds the items that use disk space |
| `crates/pumice_macos/src/boundary.rs` | Separates the files of the user from the data of apps and tools, and names the owner of the data |
| `crates/pumice_macos/src/trash.rs` | Moves items to the Trash and back |
| `crates/pumice_macos/src/startup.rs` | Lists the startup items, and starts or stops the agents of the user |
| `crates/pumice_macos/src/quit.rs` | Delays the end of the app until the running operation ends |
| `crates/pumice_macos/examples/check_catalog` | Performs all tasks and changes all hidden settings on a temporary Mac |
| `crates/pumice/src/mac.rs` | The interface between the window and the Mac. The tests replace the interface. |
| `crates/pumice/src/model` | The state of the pages |
| `crates/pumice/src/ui` | Draws the window with the components of GPUI Kit |
| `crates/pumice/src/testing.rs` | An invented Mac for the tests and the images of the documentation |
| `script/bundle` | Creates and signs the app bundle |
| `script/third-party-licenses` | Collects the licenses of the dependencies for the app bundle |
| `.github/workflows/ci.yml` | Checks each pull request and each commit on `develop` |
| `.github/workflows/build.yml` | Tests a commit, and builds the app bundle for `nightly.yml` and `release.yml` |
| `.github/workflows/catalog.yml` | Runs `check_catalog` on a temporary Mac of GitHub |
| `.github/workflows/nightly.yml` | Replaces the nightly build |
| `.github/workflows/release.yml` | Publishes a release |

### Rules for a change

#### Catalogs

- **Proof for each entry:** An entry needs a source and a proof on macOS 26. Read the [conditions](docs/maintenance.md#conditions-for-an-entry) first.
- **Result of the check:** After a change of a task or a setting, read the results of the [check on a temporary Mac](docs/development.md#check-the-catalogs-on-a-temporary-mac).
- **Check for each task:** Explain in the field `check` how the user finds out whether a task without a recorded result did its work.
- **Question before a loss:** Ask before a task or a command deletes data. Name the data in the question.

#### Operations on the Mac

- **Only fixed commands for an administrator:** Each command with the rights of an administrator is a constant in `task.rs`. No input can reach the command.
- **No change to the protection of macOS:** Never use a tool in the [list of excluded commands](docs/maintenance.md#commands-that-pumice-does-not-use).
- **No direct deletion:** Move an item to the Trash, or run the command of the tool that owns the item.
- **No symbolic links:** Never follow a symbolic link from a measured folder to another folder.
- **Record of each change:** Write each change to the history before the start, and add the result at the end. Offer the way back if one exists.
- **Exception for the record:** A task or a cleaning command also runs without a record, because nobody can undo the task or the command.

#### Code and tests

- **No commands in the core:** `pumice_core` receives text and values, and starts no command.
- **No change to the Mac of the developer:** The tests of the window use the invented Mac in `testing.rs`. The other tests follow the [rules for the tests](docs/development.md#what-the-tests-change).
- **Tests with the real Mac:** A test that uses the real Trash or the real settings needs the attribute `#[ignore]` with a reason.
- **Next step in each error:** Describe the cause in plain words, and tell the user what to do.
- **Invented names in tests and images:** Never add real names, paths, or apps of your Mac to the repository.
- **Reason for each `unsafe` block:** Describe in a `SAFETY` comment why the call is correct.

## Components and dependencies

- **Components:** Build the window with the components of [GPUI Kit](https://gpui-kit.com). Create an own element only if GPUI Kit has no component with the function, and describe the reason in a comment.
- **Versions:** Keep each crate at its latest version. The command `cargo update --dry-run --verbose` lists the crates with a newer version.
- **Older versions:** If another crate needs an older version, write the reason above the entry in `Cargo.toml`.
- **Unused crates:** Remove each crate and each feature that the code does not use.

## Sign the app with your own certificate

By default, `script/bundle` creates an ad hoc signature, so macOS cannot recognize two builds as the same app.
Each build can need the permissions again.

A certificate from your own keychain gives your builds the same identity on your own Mac:

1. Open **Keychain Access**, and select **Keychain Access** > **Certificate Assistant** > **Create a Certificate**.
2. Enter a name, such as `Pumice Development`.
3. Select the identity type **Self Signed Root**.
4. Select the certificate type **Code Signing**.
5. Run the script with the name of the certificate:

   ```sh
   CODESIGN_IDENTITY="Pumice Development" script/bundle
   ```

> [!CAUTION]
> Never add a certificate or its private key to the repository.

## Branches

| Branch | Content | Effect of each new commit |
| --- | --- | --- |
| `develop` | The latest state. `develop` is the default branch. | A workflow replaces the prerelease `nightly`. |
| `main` | The released state | A workflow publishes a release with a new tag. |

To submit a change:

1. Create a branch from `develop`.
2. Write the commit messages in the format of [Conventional Commits](https://www.conventionalcommits.org).
3. Open a pull request to `develop`.
4. After the check succeeds, merge the pull request with **Squash and merge** or **Rebase and merge**.

## Publish a release

1. Open a pull request from `develop` to `main`:

   ```sh
   gh pr create --base main --head develop --title "Release" --body ""
   ```

2. After the check succeeds, merge the pull request with **Create a merge commit**.

The release workflow then tests the commit, builds the app, and creates the tag and the release.

- **Format of the tag:** `vYYYY.MM.DD-N`, for example `v2026.12.28-1`
- **Date:** The date in Japan at the start of the workflow
- **Number:** `N` counts the releases of the date and starts at 1.

| Situation | Action |
| --- | --- |
| You want to build the same commit again. | Run `gh workflow run release.yml --ref main`. The release gets the next number. |
| You want to update the cask before the daily update of the [Homebrew tap](https://github.com/seijikohara/homebrew-tap). | Run `gh workflow run update.yml --repo seijikohara/homebrew-tap`. |
| The release workflow fails. | Correct the cause, and run the workflow again. A failed workflow publishes no release. |
| The nightly workflow fails. | Correct the cause, and run the workflow again. The previous nightly build stays available. |

## Protected branches and tags

[Rulesets](https://github.com/seijikohara/pumice/rules) protect the branches and the release tags.
The rules apply to everyone, including administrators.

| Ruleset | Target | Rules |
| --- | --- | --- |
| `develop` | `develop` | No deletion and no force push. A change needs a pull request, a successful check, and a linear history. |
| `main` | `main` | No deletion and no force push. A change needs a pull request, a successful check, and a merge commit. |
| `release tags` | `v*` | Nobody can move or delete a tag. |

The tag `nightly` has no protection, because each nightly build moves the tag.

## Write the documents

The [document standard](https://github.com/seijikohara/homebrew-tap/blob/main/docs/document-standard.md) applies to all apps of the Homebrew tap.
The most important rules:

- **Sentences:** Write one fact in each sentence, in the active voice, with at most 25 words.
- **Nouns:** Repeat the noun instead of a demonstrative such as `this` or `those`.
- **Facts:** State measured values and conditions. Do not state an opinion or a guess.
- **Form:** Prefer a list or a table to a long explanation.
- **README:** Describe what the app does for its user. Technical elements belong in `CONTRIBUTING.md`.
