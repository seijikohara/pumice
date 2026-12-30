//! Reads who signed a program.

use std::path::Path;

use pumice_core::{Error, Signer};

use crate::command::Invocation;

pub(crate) const CODESIGN: &str = "/usr/bin/codesign";
/// The certificates that sign the parts of macOS.
const APPLE_AUTHORITIES: [&str; 2] = ["Software Signing", "macOS Software Signing"];
/// The certificate that signs all apps of the App Store.
const APP_STORE_AUTHORITY: &str = "Apple Mac OS Application Signing";

/// Returns the signer of a program or an app.
pub(crate) fn signer(path: &Path) -> Result<Signer, Error> {
    let arguments = ["-dvv".into(), path.to_string_lossy()];
    let (_, output) = Invocation::new(CODESIGN, &arguments).answer()?;
    Ok(parse(&output))
}

/// Reads the output of `codesign -dvv`.
fn parse(output: &str) -> Signer {
    let field = |name: &str| {
        output
            .lines()
            .find_map(|line| line.strip_prefix(name)?.strip_prefix('='))
    };
    if output.contains("code object is not signed at all") {
        return Signer::Unsigned;
    }
    if field("Signature") == Some("adhoc") {
        return Signer::AdHoc;
    }
    // The first certificate is the one of the signer.
    let Some(authority) = field("Authority") else {
        return Signer::Unknown;
    };
    if APPLE_AUTHORITIES.contains(&authority) {
        return Signer::Apple;
    }
    let team = field("TeamIdentifier").filter(|team| *team != "not set");
    let name = if authority == APP_STORE_AUTHORITY {
        "Mac App Store"
    } else {
        // For example "Developer ID Application: Example, Inc. (ABCDE12345)".
        let name = authority
            .split_once(": ")
            .map_or(authority, |(_, name)| name);
        team.and_then(|team| name.strip_suffix(&format!(" ({team})")))
            .unwrap_or(name)
    };
    Signer::Developer {
        name: name.to_owned(),
        team: team.map(str::to_owned),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn the_name_of_the_developer_has_no_code() {
        let output = "Executable=/Applications/A.app/Contents/MacOS/A\n\
            Authority=Developer ID Application: Example, Inc. (ABCDE12345)\n\
            Authority=Developer ID Certification Authority\n\
            TeamIdentifier=ABCDE12345\n";
        assert_eq!(
            parse(output),
            Signer::Developer {
                name: "Example, Inc.".to_owned(),
                team: Some("ABCDE12345".to_owned()),
            }
        );
        let store = "Authority=Apple Mac OS Application Signing\nTeamIdentifier=not set\n";
        assert_eq!(
            parse(store),
            Signer::Developer {
                name: "Mac App Store".to_owned(),
                team: None,
            }
        );
    }

    #[test]
    fn real_files_have_the_expected_signer() {
        assert_eq!(signer(Path::new("/bin/ls")).unwrap(), Signer::Apple);
        assert_eq!(signer(Path::new("/missing")).unwrap(), Signer::Unknown);
        let folder = tempfile::tempdir().unwrap();
        let script = folder.path().join("script");
        fs::write(&script, "#!/bin/sh\n").unwrap();
        assert_eq!(signer(&script).unwrap(), Signer::Unsigned);
        // The linker signs each local build without an identity.
        let this_test = std::env::current_exe().unwrap();
        assert_eq!(signer(&this_test).unwrap(), Signer::AdHoc);
    }
}
