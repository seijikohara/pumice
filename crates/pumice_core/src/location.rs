//! The folders that use disk space and that macOS or a tool can fill again.

use crate::{
    command::FixedCommand,
    source::{Source, local, web},
};

/// The kind of a location.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Group {
    /// The caches of developer tools.
    Developer,
    /// The logs and the crash reports.
    Logs,
    /// The files of the user.
    Personal,
}

/// The parts of a location that the user can remove one by one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Parts {
    /// The folder as a whole.
    Whole,
    /// Each file and each folder in the folder, without the given names.
    Children {
        /// The names of the children that belong to another location.
        except: &'static [&'static str],
    },
    /// Each folder in the folder whose name starts with one of the texts.
    Named {
        /// The starts of the names.
        starts: &'static [&'static str],
    },
    /// The files in the folder with one of the extensions, in lowercase.
    Files {
        /// The extensions without the dot.
        extensions: &'static [&'static str],
    },
}

/// How Pumice removes a location.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Removal {
    /// Pumice moves the parts to the Trash.
    Trash,
    /// A command of the tool removes the data. The Trash does not receive them.
    Command(FixedCommand),
    /// Pumice only shows the size. The text explains what the user can do.
    ShowOnly(&'static str),
}

/// What happens to the data after the removal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Recovery {
    /// A tool creates or downloads the data again.
    Automatic,
    /// A tool creates or downloads a part of the data again. The effect of the
    /// location explains which part is lost.
    Partial,
    /// The data is lost after the user empties the Trash.
    Never,
}

/// The permission that Pumice needs to read a location.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Access {
    /// Each app can read the folder.
    Open,
    /// macOS asks the user at the first access.
    Question,
    /// macOS denies the access without a question until the user gives Full Disk
    /// Access.
    FullDisk,
}

/// A folder that uses disk space.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Location {
    /// A stable name.
    pub id: &'static str,
    /// The kind.
    pub group: Group,
    /// The name, such as "Xcode derived data".
    pub title: &'static str,
    /// The path in the home folder.
    pub path: &'static str,
    /// The parts that the user can remove.
    pub parts: Parts,
    /// What the folder contains, and what happens after the removal.
    pub effect: &'static str,
    /// How Pumice removes the data.
    pub removal: Removal,
    /// Whether the data returns.
    pub recovery: Recovery,
    /// The permission that Pumice needs to read the folder.
    pub access: Access,
    /// The documents that describe the folder.
    pub sources: &'static [Source],
}

impl Location {
    /// Returns whether macOS limits the access to the folder.
    pub fn is_protected(&self) -> bool {
        self.access != Access::Open
    }
}

const CHILDREN: Parts = Parts::Children { except: &[] };

const CARGO_HOME: Source = web(
    "Cargo Home",
    "https://doc.rust-lang.org/cargo/guide/cargo-home.html",
);
const GRADLE_HOME: Source = web(
    "Gradle-managed Directories",
    "https://docs.gradle.org/current/userguide/directory_layout.html",
);
const XCODE_SPACE: Source = web(
    "How to free up Xcode disk space on a Mac",
    "https://dev.to/alicodesdev/how-to-free-up-xcode-disk-space-on-a-mac-35h7",
);
const PNPM_STORE: Source = web("pnpm store", "https://pnpm.io/cli/store");

/// Returns the usual properties of the cache of a developer tool.
const fn cache(
    id: &'static str,
    title: &'static str,
    path: &'static str,
    parts: Parts,
    effect: &'static str,
    sources: &'static [Source],
) -> Location {
    Location {
        id,
        group: Group::Developer,
        title,
        path,
        parts,
        effect,
        removal: Removal::Trash,
        recovery: Recovery::Automatic,
        access: Access::Open,
        sources,
    }
}

/// Returns a cache that the command of its tool removes.
const fn managed_cache(
    id: &'static str,
    title: &'static str,
    path: &'static str,
    effect: &'static str,
    command: FixedCommand,
    sources: &'static [Source],
) -> Location {
    Location {
        removal: Removal::Command(command),
        ..cache(id, title, path, Parts::Whole, effect, sources)
    }
}

/// All locations.
pub const LOCATIONS: &[Location] = &[
    cache(
        "xcode-derived-data",
        "Xcode derived data",
        "Library/Developer/Xcode/DerivedData",
        CHILDREN,
        "The build results and the search index of each project. Xcode builds and indexes the whole project again the next time you open it. Quit Xcode first.",
        &[XCODE_SPACE],
    ),
    Location {
        recovery: Recovery::Partial,
        ..cache(
            "xcode-ios-device-support",
            "Xcode device support files",
            "Library/Developer/Xcode/iOS DeviceSupport",
            CHILDREN,
            "The system symbols of each connected iOS version, which Xcode needs for debugging. Xcode copies them again when you connect a device with this version, which takes some minutes. Symbols of a version that no device of yours has any more do not return.",
            &[XCODE_SPACE],
        )
    },
    Location {
        recovery: Recovery::Never,
        ..cache(
            "xcode-archives",
            "Xcode archives",
            "Library/Developer/Xcode/Archives",
            CHILDREN,
            "The app versions that you archived for the App Store, with their debug symbols. Nothing creates them again. Without the symbols you cannot read the crash reports of these versions, so keep the archives of all versions that people still use.",
            &[XCODE_SPACE],
        )
    },
    Location {
        recovery: Recovery::Never,
        ..managed_cache(
            "simulators",
            "Simulator devices",
            "Library/Developer/CoreSimulator/Devices",
            "The simulated devices with their apps and data. The command deletes only the devices whose iOS version is no longer installed. No simulator can start these devices, and their apps and data do not return. The size contains all devices, so the command frees less.",
            FixedCommand {
                program: "xcrun",
                arguments: &["simctl", "delete", "unavailable"],
            },
            &[XCODE_SPACE],
        )
    },
    cache(
        "simulator-caches",
        "Simulator caches",
        "Library/Developer/CoreSimulator/Caches",
        Parts::Whole,
        "The prepared system files of the simulators. macOS creates them again when a simulator starts, so the first start takes longer.",
        &[XCODE_SPACE],
    ),
    cache(
        "swift-package-manager",
        "Swift package cache",
        "Library/Caches/org.swift.swiftpm",
        Parts::Whole,
        "The downloaded Swift packages. Xcode and Swift download the packages again at the next build.",
        &[local("swift package purge-cache --help")],
    ),
    cache(
        "cocoapods",
        "CocoaPods cache",
        "Library/Caches/CocoaPods",
        Parts::Whole,
        "The downloaded pods. The next pod install downloads them again.",
        &[web(
            "CocoaPods command-line reference",
            "https://guides.cocoapods.org/terminal/commands.html",
        )],
    ),
    cache(
        "cargo-registry-cache",
        "Cargo crate archives",
        ".cargo/registry/cache",
        Parts::Whole,
        "The downloaded crates. Cargo downloads the crates again at the next build. A build without a network connection fails until then.",
        &[CARGO_HOME],
    ),
    cache(
        "cargo-registry-sources",
        "Cargo crate sources",
        ".cargo/registry/src",
        Parts::Whole,
        "The unpacked source code of the crates. Cargo unpacks the archives again at the next build, without a download.",
        &[CARGO_HOME],
    ),
    cache(
        "cargo-git-checkouts",
        "Cargo Git checkouts",
        ".cargo/git/checkouts",
        Parts::Whole,
        "The source code of dependencies from Git repositories. Cargo checks it out again at the next build, without a download.",
        &[CARGO_HOME],
    ),
    cache(
        "cargo-git-repositories",
        "Cargo Git repositories",
        ".cargo/git/db",
        Parts::Whole,
        "The clones of dependencies from Git repositories. Cargo clones them again at the next build that needs a new checkout.",
        &[CARGO_HOME],
    ),
    cache(
        "npm",
        "npm cache",
        ".npm/_cacache",
        Parts::Whole,
        "The downloaded npm packages. npm downloads a package again when a project needs it. The node_modules folders of your projects stay.",
        &[web(
            "npm cache",
            "https://docs.npmjs.com/cli/v11/commands/npm-cache",
        )],
    ),
    cache(
        "npx",
        "npx packages",
        ".npm/_npx",
        Parts::Whole,
        "The packages that npx installed to run a command once. npx installs a package again at its next use.",
        &[web(
            "npm cache",
            "https://docs.npmjs.com/cli/v11/commands/npm-cache",
        )],
    ),
    managed_cache(
        "pnpm-store",
        "pnpm store",
        "Library/pnpm/store",
        "The packages of all pnpm projects. The projects share these files, so the store uses less space of its own than its size suggests. The command removes only the packages that no project uses. pnpm downloads them again if a project needs them.",
        FixedCommand {
            program: "pnpm",
            arguments: &["store", "prune"],
        },
        &[PNPM_STORE],
    ),
    cache(
        "yarn-classic",
        "Yarn cache",
        "Library/Caches/Yarn",
        Parts::Whole,
        "The packages that Yarn 1 downloaded. Yarn downloads them again at the next install.",
        &[web(
            "yarn cache",
            "https://classic.yarnpkg.com/lang/en/docs/cli/cache/",
        )],
    ),
    cache(
        "yarn-berry",
        "Yarn global cache",
        ".yarn/berry/cache",
        Parts::Whole,
        "The package archives of Yarn 2 and later. A project with Plug'n'Play reads its packages directly from here, so run yarn install in the project before you start it again.",
        &[web(
            "Yarn configuration (globalFolder)",
            "https://yarnpkg.com/configuration/yarnrc",
        )],
    ),
    cache(
        "bun",
        "Bun cache",
        ".bun/install/cache",
        Parts::Whole,
        "The packages that Bun downloaded. Bun downloads them again at the next install.",
        &[web(
            "Bun global cache",
            "https://bun.com/docs/pm/global-cache",
        )],
    ),
    cache(
        "gradle-caches",
        "Gradle caches",
        ".gradle/caches",
        Parts::Whole,
        "The downloaded libraries, the compiled scripts, and the build cache. Gradle downloads and creates them again, so the next build of each project takes much longer. Stop running builds first.",
        &[GRADLE_HOME],
    ),
    cache(
        "gradle-distributions",
        "Gradle versions",
        ".gradle/wrapper/dists",
        CHILDREN,
        "The Gradle versions that the wrapper downloaded. The wrapper downloads a version again when a project needs it.",
        &[GRADLE_HOME],
    ),
    Location {
        recovery: Recovery::Partial,
        ..cache(
            "maven",
            "Maven local repository",
            ".m2/repository",
            Parts::Whole,
            "The downloaded libraries, and the libraries that you installed with mvn install. Maven downloads the first kind again. You must build the second kind again yourself.",
            &[
                web(
                    "Maven Local Repositories",
                    "https://maven.apache.org/repositories/local.html",
                ),
                web(
                    "Introduction to Repositories",
                    "https://maven.apache.org/guides/introduction/introduction-to-repositories.html",
                ),
            ],
        )
    },
    managed_cache(
        "go-build",
        "Go build cache",
        "Library/Caches/go-build",
        "The compiled Go packages and the test results. Go compiles all packages again at the next build.",
        FixedCommand {
            program: "go",
            arguments: &["clean", "-cache"],
        },
        &[local("go help clean")],
    ),
    // The files are read-only, so the Finder cannot empty them from the Trash
    // without a question for each folder.
    managed_cache(
        "go-modules",
        "Go modules",
        "go/pkg/mod",
        "The downloaded Go modules. Go downloads the modules again at the next build.",
        FixedCommand {
            program: "go",
            arguments: &["clean", "-modcache"],
        },
        &[local("go help clean")],
    ),
    cache(
        "pip",
        "pip cache",
        "Library/Caches/pip",
        Parts::Whole,
        "The downloaded Python packages and the packages that pip built. pip downloads and builds them again at the next install. Your virtual environments stay.",
        &[web(
            "pip caching",
            "https://pip.pypa.io/en/stable/topics/caching/",
        )],
    ),
    // The documentation of uv forbids direct changes in this folder.
    managed_cache(
        "uv",
        "uv cache",
        ".cache/uv",
        "The downloaded Python packages and the tools that uvx started. uv downloads them again at the next install. Your virtual environments stay.",
        FixedCommand {
            program: "uv",
            arguments: &["cache", "clean"],
        },
        &[web(
            "uv caching",
            "https://docs.astral.sh/uv/concepts/cache/",
        )],
    ),
    // The command `brew cleanup` also uninstalls the packages that no other package
    // needs, so Pumice does not run it.
    cache(
        "homebrew",
        "Homebrew downloads",
        "Library/Caches/Homebrew/downloads",
        CHILDREN,
        "The archives of the packages that you installed. The installed packages stay. Homebrew downloads an archive again when it needs it. Wait until a running brew command ends.",
        &[web("brew manual", "https://docs.brew.sh/Manpage")],
    ),
    // The folder also contains profiles of the Playwright MCP server and of the
    // Playwright command line. Such a profile can contain the logins of the user.
    cache(
        "playwright",
        "Playwright browsers",
        "Library/Caches/ms-playwright",
        Parts::Named {
            starts: &["chromium", "firefox", "webkit", "ffmpeg"],
        },
        "The browsers for automatic tests. Tests fail until you run npx playwright install, which downloads the browsers again.",
        &[web(
            "Playwright browsers",
            "https://playwright.dev/docs/browsers",
        )],
    ),
    cache(
        "puppeteer",
        "Puppeteer browsers",
        ".cache/puppeteer",
        CHILDREN,
        "The browsers for automatic tests. Scripts fail until you run npx puppeteer browsers install, which downloads the browsers again.",
        &[web(
            "Puppeteer configuration",
            "https://pptr.dev/guides/configuration",
        )],
    ),
    cache(
        "cypress",
        "Cypress versions",
        "Library/Caches/Cypress",
        CHILDREN,
        "The Cypress app in each version that a project used. Tests fail until you run npx cypress install, which downloads the version again.",
        &[web(
            "Cypress installation",
            "https://docs.cypress.io/app/references/advanced-installation",
        )],
    ),
    Location {
        access: Access::Question,
        removal: Removal::ShowOnly(
            "Docker keeps all images, containers, and volumes in one file. Use the clean-up functions of Docker Desktop, or run `docker system prune` in a terminal. A deletion of the file would destroy all volumes.",
        ),
        recovery: Recovery::Never,
        ..cache(
            "docker",
            "Docker disk image",
            "Library/Containers/com.docker.docker/Data/vms",
            Parts::Whole,
            "The images, the containers, and the volumes of Docker Desktop.",
            &[
                web(
                    "Docker Desktop for Mac FAQ",
                    "https://docs.docker.com/desktop/troubleshoot-and-support/faqs/macfaqs/",
                ),
                web(
                    "Prune unused Docker objects",
                    "https://docs.docker.com/engine/manage-resources/pruning/",
                ),
            ],
        )
    },
    Location {
        id: "logs",
        group: Group::Logs,
        title: "Logs of your apps",
        path: "Library/Logs",
        parts: Parts::Children {
            except: &["DiagnosticReports"],
        },
        effect: "The records that apps write about their work. Nobody needs them until you search for the cause of a problem. Apps start new logs. Quit an app before you remove its log.",
        removal: Removal::Trash,
        recovery: Recovery::Never,
        access: Access::Open,
        sources: &[web(
            "File System Programming Guide",
            "https://developer.apple.com/library/archive/documentation/FileManagement/Conceptual/FileSystemProgrammingGuide/MacOSXDirectories/MacOSXDirectories.html",
        )],
    },
    Location {
        id: "crash-reports",
        group: Group::Logs,
        title: "Crash reports",
        path: "Library/Logs/DiagnosticReports",
        parts: CHILDREN,
        effect: "The reports about apps that crashed or stopped to respond. The developer of an app can ask for them. The Console app shows an empty list afterwards.",
        removal: Removal::Trash,
        recovery: Recovery::Never,
        access: Access::Open,
        sources: &[web(
            "View reports in Console on Mac",
            "https://support.apple.com/guide/console/reports-cnsl664be99a/mac",
        )],
    },
    Location {
        id: "device-backups",
        group: Group::Personal,
        title: "Backups of iPhone and iPad",
        path: "Library/Application Support/MobileSync/Backup",
        parts: CHILDREN,
        effect: "Each folder is a complete backup of a device. You cannot restore the device from a backup that you removed. Check in the Finder that a newer backup or an iCloud backup exists.",
        removal: Removal::Trash,
        recovery: Recovery::Never,
        access: Access::FullDisk,
        sources: &[web(
            "Locate and manage backups of your iPhone, iPad, and iPod touch",
            "https://support.apple.com/en-us/108809",
        )],
    },
    Location {
        id: "installers",
        group: Group::Personal,
        title: "Downloaded installers",
        path: "Downloads",
        parts: Parts::Files {
            extensions: &["dmg", "pkg", "mpkg", "xip", "iso"],
        },
        effect: "Disk images and installers. An installed app does not need them. Download an installer again if you need it later. Check first that a disk image does not contain your own files.",
        removal: Removal::Trash,
        recovery: Recovery::Never,
        access: Access::Question,
        sources: &[web(
            "Free up storage space on Mac",
            "https://support.apple.com/en-us/102624",
        )],
    },
    Location {
        id: "trash",
        group: Group::Personal,
        title: "Trash",
        path: ".Trash",
        parts: Parts::Whole,
        effect: "The files that you deleted, also the files that Pumice moved. They use disk space until you empty the Trash.",
        removal: Removal::ShowOnly(
            "Empty the Trash in the Finder to get the space. You cannot return the files after that.",
        ),
        recovery: Recovery::Never,
        access: Access::FullDisk,
        sources: &[web(
            "Free up storage space on Mac",
            "https://support.apple.com/en-us/102624",
        )],
    },
];

/// The build results of Cargo in the project folders. The scan searches for them.
pub const CARGO_TARGETS: Location = cache(
    "cargo-targets",
    "Cargo build folders",
    "",
    Parts::Whole,
    "The compiled code of one project. Cargo compiles the project and all its dependencies again at the next build.",
    &[web(
        "Build cache",
        "https://doc.rust-lang.org/cargo/reference/build-cache.html",
    )],
);

/// The large files of the user. The scan searches for them.
pub const LARGE_FILES: Location = Location {
    id: "large-files",
    group: Group::Personal,
    title: "Large files",
    path: "",
    parts: Parts::Whole,
    effect: "Your own files. Nothing creates them again, so open a file before you remove it.",
    removal: Removal::Trash,
    recovery: Recovery::Never,
    access: Access::Question,
    sources: &[web(
        "Free up storage space on Mac",
        "https://support.apple.com/en-us/102624",
    )],
};

/// The large files in the Library folder and in hidden folders. The scan searches for
/// them if the user selects the option.
pub const APP_FILES: Location = Location {
    id: "app-files",
    group: Group::Personal,
    title: "Large files of apps and tools",
    path: "",
    parts: Parts::Whole,
    effect: "The files in your Library folder and in hidden folders. Each row names the app or the tool that owns the file.",
    removal: Removal::ShowOnly(
        "Pumice does not move these files to the Trash, because a missing file can damage its app. Remove the data in the app that the row names. To find the caches that you can remove, measure the disk.",
    ),
    recovery: Recovery::Never,
    access: Access::Question,
    sources: &[web(
        "Free up storage space on Mac",
        "https://support.apple.com/en-us/102624",
    )],
};

/// The preferences files that no app can read.
pub const DAMAGED_PREFERENCES: Location = Location {
    id: "damaged-preferences",
    group: Group::Personal,
    title: "Damaged preferences files",
    path: "Library/Preferences",
    parts: Parts::Files {
        extensions: &["plist"],
    },
    effect: "macOS cannot read this file, so its app already works with its standard settings. After the removal, the app writes a new file. Quit the app first.",
    removal: Removal::Trash,
    recovery: Recovery::Never,
    access: Access::Open,
    sources: &[local("man plutil (-lint)")],
};

/// Returns the location with the name.
pub fn location(id: &str) -> Option<&'static Location> {
    LOCATIONS
        .iter()
        .chain([
            &CARGO_TARGETS,
            &LARGE_FILES,
            &APP_FILES,
            &DAMAGED_PREFERENCES,
        ])
        .find(|location| location.id == id)
}

#[cfg(test)]
mod tests {
    use std::{
        collections::BTreeSet,
        path::{Component, Path},
    };

    use super::*;

    #[test]
    fn each_name_is_unique() {
        let ids: BTreeSet<&str> = LOCATIONS.iter().map(|location| location.id).collect();
        assert_eq!(ids.len(), LOCATIONS.len());
        assert_eq!(location("npm").unwrap().title, "npm cache");
        assert_eq!(location("large-files"), Some(&LARGE_FILES));
        assert_eq!(location("app-files"), Some(&APP_FILES));
        assert_eq!(location("missing"), None);
    }

    #[test]
    fn the_recovery_agrees_with_the_effect() {
        for location in LOCATIONS {
            let is_lost = ["not return", "cannot return", "yourself"]
                .iter()
                .any(|text| location.effect.contains(text));
            assert!(
                !is_lost || location.recovery != Recovery::Automatic,
                "{}",
                location.id
            );
        }
        let recovery = |id| location(id).unwrap().recovery;
        assert_eq!(recovery("xcode-ios-device-support"), Recovery::Partial);
        assert_eq!(recovery("maven"), Recovery::Partial);
        assert_eq!(recovery("simulators"), Recovery::Never);
        assert_eq!(recovery("npm"), Recovery::Automatic);
    }

    #[test]
    fn homebrew_loses_only_its_downloads() {
        let homebrew = location("homebrew").unwrap();
        assert_eq!(homebrew.removal, Removal::Trash);
        assert_eq!(homebrew.path, "Library/Caches/Homebrew/downloads");
        let runs_brew = |location: &&Location| matches!(location.removal, Removal::Command(command) if command.program == "brew");
        assert_eq!(LOCATIONS.iter().find(runs_brew), None);
    }

    #[test]
    fn each_path_stays_in_the_home_folder() {
        for location in LOCATIONS {
            let path = Path::new(location.path);
            assert!(!location.path.is_empty(), "{}", location.id);
            assert!(
                path.components()
                    .all(|part| matches!(part, Component::Normal(_))),
                "{}",
                location.id
            );
        }
    }

    #[test]
    fn no_location_contains_another_one() {
        for outer in LOCATIONS {
            for inner in LOCATIONS {
                let is_inside = outer != inner
                    && Path::new(inner.path).starts_with(outer.path)
                    && inner.path != outer.path;
                let is_excluded = matches!(outer.parts, Parts::Children { except }
                    if except.iter().any(|name| Path::new(outer.path).join(name) == Path::new(inner.path)));
                assert!(
                    !is_inside || is_excluded,
                    "{} is counted in {}",
                    inner.id,
                    outer.id
                );
            }
        }
    }
}
