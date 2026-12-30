//! Commands with fixed arguments.

/// A command that a catalog of this crate contains.
///
/// The arguments are part of the program, so no input of the user can reach a
/// command with the rights of an administrator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FixedCommand {
    /// The absolute path of the program, or the name of a developer tool.
    pub program: &'static str,
    /// The arguments.
    pub arguments: &'static [&'static str],
}

impl FixedCommand {
    /// Returns the command as the user would write it in a terminal.
    pub fn display(&self) -> String {
        display_command(self.program, self.arguments)
    }
}

/// Returns a command with quotes around the parts that need them. A shell reads
/// the result as the same program with the same arguments.
pub fn display_command<S: AsRef<str>>(program: &str, arguments: &[S]) -> String {
    let mut text = quote(program);
    for argument in arguments {
        text.push(' ');
        text.push_str(&quote(argument.as_ref()));
    }
    text
}

fn quote(text: &str) -> String {
    let is_plain =
        |character: char| character.is_ascii_alphanumeric() || "-_=./:@+,%".contains(character);
    if !text.is_empty() && text.chars().all(is_plain) {
        text.to_owned()
    } else {
        format!("'{}'", text.replace('\'', r"'\''"))
    }
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use super::*;

    #[test]
    fn a_shell_reads_the_same_arguments() {
        let arguments = [
            "plain",
            "",
            "two words",
            "it's",
            "$HOME",
            "`id`",
            "a;b",
            "~",
            "*",
            "\\",
            "\"q\"",
            "値",
            "line\nbreak",
            "=x",
        ];
        let command = display_command("/usr/bin/printf", &[&["%s\\0"], &arguments[..]].concat());
        let output = Command::new("/bin/sh")
            .args(["-c", &command])
            .output()
            .unwrap();
        let expected: String = arguments.iter().map(|text| format!("{text}\0")).collect();
        assert_eq!(String::from_utf8(output.stdout).unwrap(), expected);
    }

    #[test]
    fn plain_arguments_have_no_quotes() {
        let command = FixedCommand {
            program: "/usr/bin/killall",
            arguments: &["-HUP", "mDNSResponder"],
        };
        assert_eq!(command.display(), "/usr/bin/killall -HUP mDNSResponder");
    }
}
