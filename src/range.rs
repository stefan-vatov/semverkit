use std::{cmp::Ordering, fmt, str::FromStr};

use crate::{ParseVersionError, Version};

/// A range with `||`-separated branches and comma-separated comparators.
///
/// A branch matches when all its comparators match. Each comparator takes a
/// full version, except `*`, which has no operand.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Range {
    branches: Vec<Vec<Comparator>>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ParseRangeError {
    InvalidComparator,
    InvalidVersion(ParseVersionError),
}

impl fmt::Display for ParseRangeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidComparator => {
                f.write_str("expected a comparator (=, >, >=, <, <=, ^, ~, or *)")
            }
            Self::InvalidVersion(error) => write!(f, "invalid comparator version: {error}"),
        }
    }
}

impl std::error::Error for ParseRangeError {}

impl FromStr for Range {
    type Err = ParseRangeError;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        let branches = input
            .split("||")
            .map(|branch| branch.split(',').map(|part| part.trim().parse()).collect())
            .collect::<Result<_, _>>()?;
        Ok(Self { branches })
    }
}

impl Range {
    /// Tests a candidate, including the prerelease eligibility rules for each branch.
    pub fn matches(&self, candidate: &Version) -> bool {
        self.branches.iter().any(|branch| {
            (candidate.prerelease.is_none()
                || branch.iter().any(|comparator| match comparator {
                    Comparator::Version(_, anchor) => {
                        anchor.prerelease.is_some() && core(anchor) == core(candidate)
                    }
                    Comparator::Any => false,
                }))
                && branch
                    .iter()
                    .all(|comparator| comparator.matches(candidate))
        })
    }

    /// Returns a matching candidate with highest SemVer precedence.
    pub fn resolve<'a>(
        &self,
        candidates: impl IntoIterator<Item = &'a Version>,
    ) -> Option<&'a Version> {
        candidates
            .into_iter()
            .filter(|candidate| self.matches(candidate))
            .max_by(|left, right| left.cmp_precedence(right))
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum Comparator {
    Any,
    Version(Operator, Version),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Operator {
    Equal,
    Greater,
    GreaterOrEqual,
    Less,
    LessOrEqual,
    Caret,
    Tilde,
}

impl FromStr for Comparator {
    type Err = ParseRangeError;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        if input == "*" {
            return Ok(Self::Any);
        }

        let (operator, version) = [
            (">=", Operator::GreaterOrEqual),
            ("<=", Operator::LessOrEqual),
            ("=", Operator::Equal),
            (">", Operator::Greater),
            ("<", Operator::Less),
            ("^", Operator::Caret),
            ("~", Operator::Tilde),
        ]
        .into_iter()
        .find_map(|(prefix, operator)| input.strip_prefix(prefix).map(|rest| (operator, rest)))
        .ok_or(ParseRangeError::InvalidComparator)?;
        let version = version
            .trim()
            .parse()
            .map_err(ParseRangeError::InvalidVersion)?;
        Ok(Self::Version(operator, version))
    }
}

impl Comparator {
    fn matches(&self, candidate: &Version) -> bool {
        let Self::Version(operator, anchor) = self else {
            return true;
        };
        let order = candidate.cmp_precedence(anchor);
        match operator {
            Operator::Equal => order == Ordering::Equal,
            Operator::Greater => order == Ordering::Greater,
            Operator::GreaterOrEqual => order != Ordering::Less,
            Operator::Less => order == Ordering::Less,
            Operator::LessOrEqual => order != Ordering::Greater,
            Operator::Caret => {
                order != Ordering::Less
                    && match (anchor.major, anchor.minor) {
                        (0, 0) => core(candidate) == core(anchor),
                        (0, minor) => candidate.major == 0 && candidate.minor == minor,
                        (major, _) => candidate.major == major,
                    }
            }
            Operator::Tilde => {
                order != Ordering::Less
                    && candidate.major == anchor.major
                    && candidate.minor == anchor.minor
            }
        }
    }
}

fn core(version: &Version) -> (u64, u64, u64) {
    (version.major, version.minor, version.patch)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_matches(expression: &str, accepted: &[&str], rejected: &[&str]) {
        let range: Range = expression.parse().expect(expression);
        for (expected, versions) in [(true, accepted), (false, rejected)] {
            for input in versions {
                let candidate = input.parse().expect(input);
                assert_eq!(range.matches(&candidate), expected, "{expression}: {input}");
            }
        }
    }

    #[test]
    fn comparator_branches_use_and_within_or() {
        assert_matches(
            "  > 1.2.3, <=1.2.5 || >=2.0.0, <2.0.2 || =3.0.0+source  ",
            &["1.2.4", "1.2.5", "2.0.0", "2.0.1", "3.0.0+candidate"],
            &["1.2.3", "1.2.6", "1.9.9", "2.0.2", "3.0.1"],
        );
        assert_matches("*", &["0.0.0", "2.0.0+build"], &["2.0.0-rc.1"]);
    }

    #[test]
    fn caret_and_tilde_require_the_expected_core_prefix() {
        assert_matches("^0.2.3", &["0.2.3", "0.2.9"], &["0.2.2", "0.3.0"]);
        assert_matches("^0.0.3", &["0.0.3"], &["0.0.2", "0.0.4"]);
        assert_matches("^1.2.3", &["1.2.3", "1.9.0"], &["1.2.2", "2.0.0"]);
        assert_matches(
            "~1.2.3",
            &["1.2.3", "1.2.9"],
            &["1.2.2", "1.3.0", "1.3.0-alpha"],
        );
        assert_matches("~1.2.3, <=1.3.0-alpha", &["1.2.9"], &["1.3.0-alpha"]);
    }

    #[test]
    fn caret_and_tilde_support_maximum_core_components() {
        assert_matches(
            "^18446744073709551615.0.1",
            &["18446744073709551615.1.0"],
            &["18446744073709551615.0.0"],
        );
        assert_matches(
            "~1.18446744073709551615.0",
            &["1.18446744073709551615.9"],
            &["2.0.0"],
        );
        assert_matches(
            "^0.0.18446744073709551615",
            &["0.0.18446744073709551615"],
            &["0.1.0"],
        );
    }

    #[test]
    fn prerelease_eligibility_is_specific_to_the_core_and_branch() {
        assert_matches(
            "^1.2.3-beta.2",
            &["1.2.3-beta.4", "1.2.3", "1.2.4"],
            &["1.2.3-beta.1", "1.2.4-beta.2"],
        );
        assert_matches(
            ">=1.2.3-beta.2, <1.2.3-beta.3 || >=1.2.0, *",
            &["1.2.3-beta.2", "1.2.3"],
            &["1.2.3-beta.4", "1.2.4-beta.2"],
        );
    }

    #[test]
    fn malformed_ranges_are_rejected() {
        for expression in [
            "",
            "1.2.3",
            "*1.2.3",
            ">=",
            "^1.2",
            ">=1.2.3 <2.0.0",
            "*,",
            "*, ,*",
            "|| *",
            "* ||",
            "* || || *",
            "* | *",
        ] {
            assert!(expression.parse::<Range>().is_err(), "{expression:?}");
        }
    }
}
