use std::{
    cmp::Ordering,
    ffi::OsStr,
    io,
    process::{Command, Output},
};

use semverkit::{ParseRangeError, ParseVersionError, Range, Version};

fn semverkit(args: &[impl AsRef<OsStr>]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_semverkit"))
        .args(args)
        .output()
        .expect("run semverkit")
}

#[test]
fn parse_prints_the_version_with_metadata() {
    let output = semverkit(&["parse", "1.2.3-alpha.1+build.001"]);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(output.stdout, b"1.2.3-alpha.1+build.001\n");
    assert!(output.stderr.is_empty(), "{output:?}");
}

#[test]
fn compare_prints_only_the_precedence_result() {
    for (left, right, expected) in [
        ("1.2.3-rc.2", "1.2.3-rc.10", "-1\n"),
        ("1.2.3+build.1", "1.2.3+build.2", "0\n"),
        ("1.2.3", "1.2.3-rc.1", "1\n"),
    ] {
        let output = semverkit(&["compare", left, right]);
        assert!(output.status.success(), "{output:?}");
        assert_eq!(output.stdout, expected.as_bytes());
        assert!(output.stderr.is_empty(), "{output:?}");
    }
}

#[test]
fn compare_matches_library_for_long_numeric_identifiers() {
    let prefix = "9".repeat(4095);
    let lower = format!("1.2.3-{prefix}8");
    let middle = format!("1.2.3-{prefix}9");
    let higher = format!("1.2.3-1{prefix}9");

    for (left, right) in [(&lower, &middle), (&middle, &higher), (&lower, &higher)] {
        let left_version: Version = left.parse().expect("parse lower version");
        let right_version: Version = right.parse().expect("parse higher version");
        assert_eq!(left_version.cmp_precedence(&right_version), Ordering::Less);
        assert_eq!(
            right_version.cmp_precedence(&left_version),
            Ordering::Greater
        );

        for (left, right, expected) in [(left, right, "-1\n"), (right, left, "1\n")] {
            let output = semverkit(&["compare", left, right]);
            assert!(output.status.success(), "{output:?}");
            assert_eq!(output.stdout, expected.as_bytes());
            assert!(output.stderr.is_empty(), "{output:?}");
        }
    }
}

#[test]
fn bumps_reset_lower_components_and_clear_metadata() {
    for (operation, expected) in [
        ("major", "2.0.0\n"),
        ("minor", "1.3.0\n"),
        ("patch", "1.2.4\n"),
    ] {
        for input in ["1.2.3", "1.2.3-rc.1+build.001"] {
            let output = semverkit(&[operation, input]);
            assert!(output.status.success(), "{output:?}");
            assert_eq!(output.stdout, expected.as_bytes());
            assert!(output.stderr.is_empty(), "{output:?}");
        }
    }
}

#[test]
fn resolve_prints_the_highest_match_regardless_of_input_order() {
    let range = ">=1.0.0, <3.0.0 || ^10.1.0";
    for candidates in [
        ["2.0.0", "10.2.0+local", "20.0.0"],
        ["10.2.0+local", "20.0.0", "2.0.0"],
        ["20.0.0", "2.0.0", "10.2.0+local"],
    ] {
        let [first, second, third] = candidates;
        let output = semverkit(&["resolve", range, first, second, third]);
        assert!(output.status.success(), "{output:?}");
        assert_eq!(output.stdout, b"10.2.0+local\n");
        assert!(output.stderr.is_empty(), "{output:?}");
    }

    let output = semverkit(&[
        "resolve",
        "^1.2.3-beta.2",
        "1.2.3-beta.10",
        "1.2.3-beta.4",
        "1.2.4-beta.2",
    ]);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(output.stdout, b"1.2.3-beta.10\n");
    assert!(output.stderr.is_empty(), "{output:?}");
}

#[test]
fn resolve_agrees_with_library_at_numeric_extremes() {
    let core = "0.18446744073709551615.18446744073709551615";
    let digits = "9".repeat(4096);
    let lower = format!("{core}-{digits}");
    let higher = format!("{core}-1{digits}+winner");
    let expression = format!(">={lower}+anchor, <{core} || ^{core}");
    let range: Range = expression.parse().expect("parse range at the limit");
    let operands = [higher.as_str(), "1.0.0-rc", &lower, "1.0.0"];
    let candidates = operands.map(|input| input.parse::<Version>().expect("parse candidate"));

    assert!(range.matches(&candidates[0]));
    assert!(!range.matches(&candidates[1]));
    assert!(range.matches(&candidates[2]));
    assert!(!range.matches(&candidates[3]));
    assert_eq!(range.resolve(&candidates), Some(&candidates[0]));

    let [first, second, third, fourth] = operands;
    let output = semverkit(&["resolve", &expression, first, second, third, fourth]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(output.stdout, format!("{higher}\n").as_bytes());
    assert!(output.stderr.is_empty(), "{output:?}");

    let output = semverkit(&[
        "resolve",
        "--json",
        &expression,
        first,
        second,
        third,
        fourth,
    ]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(
        output.stdout,
        format!("{{\"version\":\"{higher}\"}}\n").as_bytes()
    );
    assert!(output.stderr.is_empty(), "{output:?}");
}

#[test]
fn resolve_agrees_with_library_for_equal_precedence_candidates() {
    let range: Range = "*".parse().expect("parse wildcard");
    for [first, second] in [
        ["1.2.3+first", "1.2.3+second"],
        ["1.2.3+second", "1.2.3+first"],
    ] {
        let output = semverkit(&["resolve", "*", first, second, "1.2.2"]);
        let candidates = [first, second, "1.2.2"]
            .map(|input| input.parse::<Version>().expect("parse candidate"));
        let winner = range
            .resolve(&candidates)
            .expect("resolve matching version");
        assert_eq!(
            candidates[0].cmp_precedence(&candidates[1]),
            Ordering::Equal
        );
        assert!(winner == &candidates[0] || winner == &candidates[1]);
        assert_eq!(output.status.code(), Some(0), "{output:?}");
        assert_eq!(output.stdout, format!("{winner}\n").as_bytes());
        assert!(output.stderr.is_empty(), "{output:?}");

        let repeated = semverkit(&["resolve", "*", first, second, "1.2.2"]);
        assert_eq!(repeated.status, output.status);
        assert_eq!(repeated.stdout, output.stdout);
        assert_eq!(repeated.stderr, output.stderr);
    }
}

#[test]
fn resolve_json_prints_the_same_version_as_plain_text() {
    for (range, candidates) in [
        ("^1.2.0", ["1.2.5", "2.0.0", "1.2.4"]),
        ("*", ["1.2.3+first", "1.2.3+second", "1.2.2"]),
        (
            "^1.2.3-beta.2",
            ["1.2.3-beta.4", "1.2.3-beta.10+Build-7.001", "1.2.4-beta.2"],
        ),
    ] {
        let [first, second, third] = candidates;
        let plain_args = ["resolve", range, first, second, third];
        let plain = semverkit(&plain_args);
        assert!(plain.status.success(), "{plain:?}");
        let version = std::str::from_utf8(&plain.stdout)
            .expect("decode plain output")
            .strip_suffix('\n')
            .expect("plain output ends with a newline");
        let expected = format!("{{\"version\":\"{version}\"}}\n");

        let json_args = ["resolve", "--json", range, first, second, third];
        let output = semverkit(&json_args);
        assert!(output.status.success(), "{output:?}");
        assert_eq!(output.stdout, expected.as_bytes());
        assert!(output.stderr.is_empty(), "{output:?}");

        let repeated = semverkit(&json_args);
        assert_eq!(repeated.status, output.status);
        assert_eq!(repeated.stdout, output.stdout);
        assert_eq!(repeated.stderr, output.stderr);

        let trailing_flag = semverkit(&["resolve", range, first, second, third, "--json"]);
        assert_eq!(trailing_flag.status, output.status);
        assert_eq!(trailing_flag.stdout, output.stdout);
        assert_eq!(trailing_flag.stderr, output.stderr);
    }
}

#[test]
fn resolve_json_preserves_failure_status_and_streams() {
    for (operands, exit_code) in [
        (&["~1.2.3", "1.2.2", "1.3.0"][..], 1),
        (&[][..], 2),
        (&["*"][..], 2),
        (&["* ||", "1.2.3"][..], 2),
        (&["*", "1.2.3", "invalid"][..], 2),
        (&["*", "1.2.3", "1.2.4+build\""][..], 2),
        (&["*", "1.2.3", "1.2.4-alpha\\"][..], 2),
        (&["*", "1.2.3", "1.2.4+build\n"][..], 2),
    ] {
        let mut args = vec!["resolve"];
        args.extend_from_slice(operands);
        let plain = semverkit(&args);
        assert_eq!(plain.status.code(), Some(exit_code), "{args:?}: {plain:?}");
        assert!(plain.stdout.is_empty(), "{plain:?}");
        args.insert(1, "--json");
        let output = semverkit(&args);
        assert_eq!(
            output.status.code(),
            Some(exit_code),
            "{args:?}: {output:?}"
        );
        assert!(output.stdout.is_empty(), "{output:?}");
        assert_eq!(output.stderr, plain.stderr);
    }
}

#[test]
fn resolve_without_a_match_exits_with_code_one() {
    let expression = "~1.2.3";
    let [first, second, third] = ["1.2.2", "1.3.0-alpha", "1.3.0"];
    let range: Range = expression.parse().expect("parse range");
    let candidates = [first, second, third].map(|input| input.parse().expect("parse candidate"));
    assert_eq!(range.resolve(&candidates), None);
    assert_eq!(range.resolve(&[]), None);

    let output = semverkit(&["resolve", expression, first, second, third]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
}

#[test]
fn resolve_range_diagnostics_omit_operands() {
    use ParseRangeError::{InvalidComparator, InvalidVersion};
    use ParseVersionError::{CoreOverflow, InvalidBuild};

    for (expression, error) in [
        ("audit-range-marker", InvalidComparator),
        ("=1.2.3+audit-range-marker_", InvalidVersion(InvalidBuild)),
        (
            "=18446744073709551616.0.0+audit-range-marker",
            InvalidVersion(CoreOverflow),
        ),
    ] {
        assert_eq!(expression.parse::<Range>(), Err(error));
        let mut args = vec!["resolve", expression, "1.2.3+audit-candidate-marker"];
        let plain = semverkit(&args);
        args.insert(1, "--json");
        let json = semverkit(&args);
        for output in [plain, json] {
            let diagnostic = std::str::from_utf8(&output.stderr).expect("decode diagnostic");
            assert_eq!(output.status.code(), Some(2), "{output:?}");
            assert!(output.stdout.is_empty(), "{output:?}");
            assert!(diagnostic.contains(&error.to_string()), "{diagnostic:?}");
            assert!(!diagnostic.contains("audit-"), "{diagnostic:?}");
        }
    }
}

#[test]
fn invalid_inputs_and_usage_exit_with_code_two() {
    for args in [
        &[][..],
        &["unknown"],
        &["parse"],
        &["parse", "1.02.3"],
        &["parse", "1.2.3", "extra"],
        &["compare", "1.2.3"],
        &["compare", "invalid", "1.2.3"],
        &["compare", "1.2.3", "invalid"],
        &["patch", "1.2.3-01"],
        &["resolve"],
        &["resolve", "*"],
        &["resolve", "* ||", "1.2.3"],
        &["resolve", "*", "1.2.3", "invalid"],
    ] {
        let output = semverkit(args);
        assert_eq!(output.status.code(), Some(2), "{args:?}: {output:?}");
        assert!(output.stdout.is_empty(), "{output:?}");
        assert!(!output.stderr.is_empty(), "{output:?}");
    }
}

#[test]
fn usage_and_parse_errors_exit_with_code_two_when_stderr_pipe_is_closed() {
    for args in [&[][..], &["parse", "invalid"][..]] {
        let (reader, writer) = io::pipe().expect("create stderr pipe");
        drop(reader);
        let output = Command::new(env!("CARGO_BIN_EXE_semverkit"))
            .args(args)
            .stderr(writer)
            .output()
            .expect("run semverkit");
        assert_eq!(output.status.code(), Some(2), "{args:?}: {output:?}");
        assert!(output.stdout.is_empty(), "{output:?}");
    }
}

#[test]
fn successful_parse_keeps_exit_code_zero_when_stdout_pipe_is_closed() {
    let (reader, writer) = io::pipe().expect("create stdout pipe");
    drop(reader);
    let output = Command::new(env!("CARGO_BIN_EXE_semverkit"))
        .args(["parse", "1.2.3"])
        .stdout(writer)
        .output()
        .expect("run semverkit");
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
}

#[test]
fn core_parse_overflow_is_a_usage_error() {
    let input = "18446744073709551616.0.0";
    assert_eq!(
        input.parse::<Version>(),
        Err(ParseVersionError::CoreOverflow)
    );
    let output = semverkit(&["parse", input]);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    assert!(!output.stderr.is_empty(), "{output:?}");
}

#[cfg(unix)]
#[test]
fn resolve_non_utf8_range_diagnostic_omits_operands() {
    use std::os::unix::ffi::OsStrExt;

    let mut args = vec![
        OsStr::new("resolve"),
        OsStr::from_bytes(b"=1.2.3+audit-range-marker\xFF"),
        OsStr::new("1.2.3+audit-candidate-marker"),
    ];
    let plain = semverkit(&args);
    args.insert(1, OsStr::new("--json"));
    let json = semverkit(&args);
    for output in [plain, json] {
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        assert!(output.stdout.is_empty(), "{output:?}");
        assert_eq!(output.stderr, b"range must be valid UTF-8\n");
    }
}

#[cfg(unix)]
#[test]
fn non_utf8_operand_is_a_usage_error() {
    use std::os::unix::ffi::OsStrExt;

    let invalid = OsStr::from_bytes(b"1.2.3+\xFF");
    for args in [
        &[OsStr::new("parse"), invalid][..],
        &[OsStr::new("resolve"), invalid, OsStr::new("1.2.3")],
        &[OsStr::new("resolve"), OsStr::new("*"), invalid],
    ] {
        let output = semverkit(args);
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        assert!(output.stdout.is_empty(), "{output:?}");
        assert!(!output.stderr.is_empty(), "{output:?}");
    }
}

#[test]
fn bump_boundaries_match_the_library() {
    for (operation, bump, input, maximum) in [
        (
            "major",
            Version::bump_major as fn(&Version) -> Option<Version>,
            "18446744073709551614.18446744073709551615.7-rc+build",
            "18446744073709551615.0.0",
        ),
        (
            "minor",
            Version::bump_minor,
            "1.18446744073709551614.18446744073709551615-rc+build",
            "1.18446744073709551615.0",
        ),
        (
            "patch",
            Version::bump_patch,
            "1.2.18446744073709551614-rc+build",
            "1.2.18446744073709551615",
        ),
    ] {
        let version: Version = input.parse().expect("parse version below the limit");
        let maximum_version: Version = maximum.parse().expect("parse version at the limit");
        assert_eq!(bump(&version).as_ref(), Some(&maximum_version));
        assert_eq!(bump(&maximum_version), None);

        let output = semverkit(&[operation, input]);
        assert!(output.status.success(), "{output:?}");
        assert_eq!(output.stdout, format!("{maximum}\n").as_bytes());
        assert!(output.stderr.is_empty(), "{output:?}");

        let output = semverkit(&[operation, maximum]);
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        assert!(output.stdout.is_empty(), "{output:?}");
        assert!(!output.stderr.is_empty(), "{output:?}");
    }
}
