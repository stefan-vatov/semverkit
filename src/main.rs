use std::{
    cmp::Ordering,
    env,
    ffi::{OsStr, OsString},
    io::{self, Write},
    process::ExitCode,
};

use semverkit::{Range, Version};

const USAGE: &str = "usage: semverkit parse <v> | compare <a> <b> | major <v> | minor <v> | patch <v> | resolve [--json] <range> <v>...";

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    match run(&args) {
        Ok(Some(output)) => {
            let _ = writeln!(io::stdout(), "{output}");
            ExitCode::SUCCESS
        }
        Ok(None) => ExitCode::from(1),
        Err(message) => {
            let _ = writeln!(io::stderr(), "{message}");
            ExitCode::from(2)
        }
    }
}

fn run(args: &[OsString]) -> Result<Option<String>, String> {
    let Some((command, operands)) = args.split_first() else {
        return Err(USAGE.to_owned());
    };

    match (command.to_str(), operands) {
        (Some("parse"), [input]) => Ok(Some(parse_version(input)?.to_string())),
        (Some("compare"), [left, right]) => {
            let left = parse_version(left)?;
            let right = parse_version(right)?;
            let result = match left.cmp_precedence(&right) {
                Ordering::Less => "-1",
                Ordering::Equal => "0",
                Ordering::Greater => "1",
            };
            Ok(Some(result.to_owned()))
        }
        (Some("major"), [input]) => bump_version(input, Version::bump_major).map(Some),
        (Some("minor"), [input]) => bump_version(input, Version::bump_minor).map(Some),
        (Some("patch"), [input]) => bump_version(input, Version::bump_patch).map(Some),
        (Some("resolve"), operands) => resolve(operands),
        _ => Err(USAGE.to_owned()),
    }
}

fn resolve(operands: &[OsString]) -> Result<Option<String>, String> {
    let json = operands.iter().any(|arg| arg == "--json");
    let mut operands = operands.iter().filter(|arg| *arg != "--json").peekable();
    let Some(input) = operands.next() else {
        return Err(USAGE.to_owned());
    };
    if operands.peek().is_none() {
        return Err(USAGE.to_owned());
    }

    let range: Range = input
        .to_str()
        .ok_or("range must be valid UTF-8")?
        .parse()
        .map_err(|error| format!("invalid range: {error}"))?;
    let candidates = operands
        .map(|candidate| parse_version(candidate))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(range.resolve(&candidates).map(|version| match json {
        // Valid SemVer contains only ASCII letters, digits, dots, hyphens, and plus signs.
        true => format!(r#"{{"version":"{version}"}}"#),
        false => version.to_string(),
    }))
}

fn parse_version(input: &OsStr) -> Result<Version, String> {
    let input = input
        .to_str()
        .ok_or_else(|| format!("invalid version {input:?}"))?;
    input
        .parse()
        .map_err(|error| format!("invalid version {input:?}: {error}"))
}

fn bump_version(input: &OsStr, bump: fn(&Version) -> Option<Version>) -> Result<String, String> {
    let version = parse_version(input)?;
    let bumped = bump(&version).ok_or_else(|| format!("version bump exceeds u64: {version}"))?;
    Ok(bumped.to_string())
}
