//! Checks an app that does not open.

use std::{
    fmt, fs,
    os::unix::fs::PermissionsExt as _,
    path::{Path, PathBuf},
};

use plist::Value;
use pumice_core::{Error, Signer};

use crate::{command::Invocation, health::system_version, signature};

/// The attribute that a browser adds to a download.
const QUARANTINE: &str = "com.apple.quarantine";
const EXECUTABLE_BITS: u32 = 0o111;

/// The result of the check of an app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppReport {
    /// The app.
    pub path: PathBuf,
    /// The name.
    pub name: String,
    /// The version.
    pub version: Option<String>,
    /// The signer.
    pub signer: Signer,
    /// Whether the app came from the internet. macOS checks such an app when it
    /// opens for the first time.
    pub is_download: bool,
    /// The reasons why the app cannot open. The list is empty if the check found
    /// none.
    pub problems: Vec<AppProblem>,
}

/// A reason why an app cannot open. The text explains the reason and the next step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AppProblem {
    /// The app has no readable description.
    NoDescription,
    /// The program in the app is missing.
    MissingProgram(PathBuf),
    /// The file system does not let the program run.
    NotExecutable(PathBuf),
    /// The app needs a newer macOS.
    NeedsSystem(String),
    /// The app has no signature.
    Unsigned,
    /// The contents do not match the signature.
    BrokenSignature(String),
}

impl fmt::Display for AppProblem {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoDescription => formatter.write_str(
                "The app has no readable Info.plist file, so macOS does not know what to open. Download the app again, and replace this copy.",
            ),
            Self::MissingProgram(program) => write!(
                formatter,
                "The program {} is missing. A copy or an update of the app stopped too early. Download the app again, and replace this copy.",
                program.display()
            ),
            Self::NotExecutable(program) => write!(
                formatter,
                "The program {} does not have the permission to run. A tool that copied the app removed the permission. Download the app again, and replace this copy.",
                program.display()
            ),
            Self::NeedsSystem(version) => write!(
                formatter,
                "The app needs macOS {version} or later. Update macOS, or download an older version of the app."
            ),
            Self::Unsigned => formatter.write_str(
                "The app has no signature. A Mac with Apple silicon does not run it. Ask the developer for a signed version.",
            ),
            Self::BrokenSignature(reason) => write!(
                formatter,
                "The contents of the app changed after the developer signed it, so macOS can refuse to open it. Download the app again from its developer, and replace this copy. The tool codesign reports: {reason}"
            ),
        }
    }
}

/// Checks an app. The function only reads.
pub(crate) fn check(path: &Path) -> Result<AppReport, Error> {
    let is_app = path.extension().is_some_and(|extension| extension == "app") && path.is_dir();
    if !is_app {
        return Err(Error::NoApp(path.to_owned()));
    }
    let mut report = AppReport {
        path: path.to_owned(),
        name: path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        version: None,
        signer: signature::signer(path)?,
        is_download: has_quarantine(path)?,
        problems: Vec::new(),
    };
    let contents = path.join("Contents");
    let description = fs::read(contents.join("Info.plist"))
        .ok()
        .and_then(|content| plist::from_bytes::<Value>(&content).ok())
        .and_then(Value::into_dictionary);
    let Some(description) = description else {
        report.problems.push(AppProblem::NoDescription);
        return Ok(report);
    };
    let text = |key: &str| description.get(key).and_then(Value::as_string);
    report.version = text("CFBundleShortVersionString").map(str::to_owned);
    // macOS uses the name of the app if the description names no program.
    let program = text("CFBundleExecutable").unwrap_or(&report.name);
    let program = contents.join("MacOS").join(program);
    match fs::metadata(&program) {
        Ok(metadata) if metadata.permissions().mode() & EXECUTABLE_BITS == 0 => {
            report.problems.push(AppProblem::NotExecutable(program));
        }
        Ok(_) => {}
        Err(_) => report.problems.push(AppProblem::MissingProgram(program)),
    }
    if let (Some(needed), Some(present)) = (text("LSMinimumSystemVersion"), system_version())
        && version(needed) > version(&present)
    {
        let needed = needed.to_owned();
        report.problems.push(AppProblem::NeedsSystem(needed));
    }
    if report.signer == Signer::Unsigned {
        report.problems.push(AppProblem::Unsigned);
    } else if let Some(reason) = signature_failure(path)? {
        report.problems.push(AppProblem::BrokenSignature(reason));
    }
    Ok(report)
}

/// Returns the numbers of a version, so that 26.10 is after 26.9.
fn version(text: &str) -> Vec<u32> {
    let mut numbers: Vec<u32> = text
        .split('.')
        .map(|number| number.parse().unwrap_or(0))
        .collect();
    while numbers.last() == Some(&0) {
        numbers.pop();
    }
    numbers
}

/// Compares all files of the app with the signature. Returns the reason of a
/// failure.
fn signature_failure(path: &Path) -> Result<Option<String>, Error> {
    let path = path.to_string_lossy();
    let arguments = ["--verify", "--deep", "--strict", "--", &path];
    let (is_valid, output) = Invocation::new(signature::CODESIGN, &arguments).answer()?;
    Ok((!is_valid).then(|| {
        let reason = output.trim();
        let prefix = format!("{path}: ");
        reason.strip_prefix(&prefix).unwrap_or(reason).to_owned()
    }))
}

fn has_quarantine(path: &Path) -> Result<bool, Error> {
    let path = path.to_string_lossy();
    let (is_present, _) = Invocation::new("/usr/bin/xattr", &["-p", QUARANTINE, &path]).answer()?;
    Ok(is_present)
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use super::*;

    const PROGRAM: &str = "Contents/MacOS/Test";

    /// Creates an app with a signature without an identity.
    fn app(folder: &Path, minimum_version: &str) -> PathBuf {
        let app = folder.join("Test.app");
        fs::create_dir_all(app.join("Contents/MacOS")).unwrap();
        fs::create_dir_all(app.join("Contents/Resources")).unwrap();
        let description = format!(
            "<plist version=\"1.0\"><dict>\
             <key>CFBundleExecutable</key><string>Test</string>\
             <key>CFBundleIdentifier</key><string>io.github.seijikohara.pumice.tests</string>\
             <key>CFBundleShortVersionString</key><string>1.2</string>\
             <key>LSMinimumSystemVersion</key><string>{minimum_version}</string>\
             </dict></plist>"
        );
        fs::write(app.join("Contents/Info.plist"), description).unwrap();
        fs::write(app.join("Contents/Resources/text"), "text").unwrap();
        fs::copy("/usr/bin/true", app.join(PROGRAM)).unwrap();
        run(Command::new(signature::CODESIGN)
            .args(["-f", "-s", "-"])
            .arg(&app));
        app
    }

    fn run(command: &mut Command) {
        let output = command.output().unwrap();
        assert!(output.status.success(), "{output:?}");
    }

    #[test]
    fn a_complete_app_has_no_problem() {
        let folder = tempfile::tempdir().unwrap();
        let app = app(folder.path(), "12.0");
        let report = check(&app).unwrap();
        assert_eq!(report.problems, []);
        assert_eq!(report.signer, Signer::AdHoc);
        assert_eq!(report.name, "Test");
        assert_eq!(report.version.as_deref(), Some("1.2"));
        assert!(!report.is_download);
        run(Command::new("/usr/bin/xattr")
            .args(["-w", QUARANTINE, "0081;00000000;Test;"])
            .arg(&app));
        assert!(check(&app).unwrap().is_download);
    }

    #[test]
    fn a_changed_file_breaks_the_signature() {
        let folder = tempfile::tempdir().unwrap();
        let app = app(folder.path(), "12.0");
        fs::write(app.join("Contents/Resources/text"), "changed").unwrap();
        let problems = check(&app).unwrap().problems;
        assert!(
            matches!(&problems[..], [AppProblem::BrokenSignature(reason)] if reason.contains("a sealed resource")),
            "{problems:?}"
        );
    }

    #[test]
    fn each_missing_part_is_a_problem() {
        let folder = tempfile::tempdir().unwrap();
        let app = app(folder.path(), "99.0");
        let program = app.join(PROGRAM);
        let problems = check(&app).unwrap().problems;
        assert_eq!(problems, [AppProblem::NeedsSystem("99.0".to_owned())]);
        fs::set_permissions(&program, fs::Permissions::from_mode(0o644)).unwrap();
        let problems = check(&app).unwrap().problems;
        assert!(problems.contains(&AppProblem::NotExecutable(program.clone())));
        fs::remove_file(&program).unwrap();
        let problems = check(&app).unwrap().problems;
        assert!(problems.contains(&AppProblem::MissingProgram(program)));
        fs::remove_file(app.join("Contents/Info.plist")).unwrap();
        assert_eq!(check(&app).unwrap().problems, [AppProblem::NoDescription]);
    }

    #[test]
    fn a_folder_without_the_extension_is_no_app() {
        let folder = tempfile::tempdir().unwrap();
        assert!(matches!(check(folder.path()), Err(Error::NoApp(_))));
    }

    #[test]
    fn versions_compare_by_their_numbers() {
        assert!(version("26.10") > version("26.9.1"));
        assert_eq!(version("26.0"), version("26"));
        assert!(version("10.15") < version("26"));
    }
}
