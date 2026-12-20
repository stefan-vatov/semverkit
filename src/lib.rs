//! Zero-dependency SemVer 2.0.0 parsing, precedence comparison, bumping, and range resolution.

use std::{cmp::Ordering, fmt, str::FromStr};

mod range;

pub use range::{ParseRangeError, Range};

/// A SemVer version with `u64` core components.
///
/// Equality includes build metadata. Use [`Version::cmp_precedence`] for
/// SemVer ordering.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Version {
    major: u64,
    minor: u64,
    patch: u64,
    prerelease: Option<String>,
    build: Option<String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ParseVersionError {
    InvalidCore,
    CoreOverflow,
    InvalidPrerelease,
    InvalidBuild,
}

impl fmt::Display for ParseVersionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InvalidCore => "expected three decimal core components without leading zeros",
            Self::CoreOverflow => "core component exceeds u64",
            Self::InvalidPrerelease => "invalid prerelease identifiers",
            Self::InvalidBuild => "invalid build metadata identifiers",
        })
    }
}

impl std::error::Error for ParseVersionError {}

impl FromStr for Version {
    type Err = ParseVersionError;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        let (core_and_prerelease, build) = match input.split_once('+') {
            Some((prefix, build)) => (prefix, Some(build)),
            None => (input, None),
        };
        let (core, prerelease) = match core_and_prerelease.split_once('-') {
            Some((core, prerelease)) => (core, Some(prerelease)),
            None => (core_and_prerelease, None),
        };

        let mut components = core.split('.');
        let (Some(major), Some(minor), Some(patch), None) = (
            components.next(),
            components.next(),
            components.next(),
            components.next(),
        ) else {
            return Err(ParseVersionError::InvalidCore);
        };
        let major = parse_core_component(major)?;
        let minor = parse_core_component(minor)?;
        let patch = parse_core_component(patch)?;

        if prerelease.is_some_and(|value| {
            !value
                .split('.')
                .all(|id| is_identifier(id) && !(is_numeric(id) && has_leading_zero(id)))
        }) {
            return Err(ParseVersionError::InvalidPrerelease);
        }
        if build.is_some_and(|value| !value.split('.').all(is_identifier)) {
            return Err(ParseVersionError::InvalidBuild);
        }

        Ok(Self {
            major,
            minor,
            patch,
            prerelease: prerelease.map(str::to_owned),
            build: build.map(str::to_owned),
        })
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        if let Some(prerelease) = &self.prerelease {
            write!(f, "-{prerelease}")?;
        }
        if let Some(build) = &self.build {
            write!(f, "+{build}")?;
        }
        Ok(())
    }
}

impl Version {
    /// Compares SemVer precedence, ignoring build metadata.
    pub fn cmp_precedence(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| match (&self.prerelease, &other.prerelease) {
                (None, None) => Ordering::Equal,
                (None, Some(_)) => Ordering::Greater,
                (Some(_), None) => Ordering::Less,
                (Some(left), Some(right)) => compare_prereleases(left, right),
            })
    }

    /// Increments major and resets minor, patch, prerelease, and build metadata.
    /// Returns `None` if major is already `u64::MAX`.
    pub fn bump_major(&self) -> Option<Self> {
        Some(Self::release(self.major.checked_add(1)?, 0, 0))
    }

    /// Increments minor and resets patch, prerelease, and build metadata.
    /// Returns `None` if minor is already `u64::MAX`.
    pub fn bump_minor(&self) -> Option<Self> {
        Some(Self::release(self.major, self.minor.checked_add(1)?, 0))
    }

    /// Increments patch and clears prerelease and build metadata.
    /// Returns `None` if patch is already `u64::MAX`.
    pub fn bump_patch(&self) -> Option<Self> {
        Some(Self::release(
            self.major,
            self.minor,
            self.patch.checked_add(1)?,
        ))
    }

    fn release(major: u64, minor: u64, patch: u64) -> Self {
        Self {
            major,
            minor,
            patch,
            prerelease: None,
            build: None,
        }
    }
}

fn parse_core_component(component: &str) -> Result<u64, ParseVersionError> {
    if !is_numeric(component) || has_leading_zero(component) {
        return Err(ParseVersionError::InvalidCore);
    }
    component
        .parse()
        .map_err(|_| ParseVersionError::CoreOverflow)
}

fn is_identifier(identifier: &str) -> bool {
    !identifier.is_empty()
        && identifier
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
}

fn is_numeric(identifier: &str) -> bool {
    !identifier.is_empty() && identifier.bytes().all(|byte| byte.is_ascii_digit())
}

fn has_leading_zero(identifier: &str) -> bool {
    identifier.len() > 1 && identifier.starts_with('0')
}

fn compare_prereleases(left: &str, right: &str) -> Ordering {
    let mut left = left.split('.');
    let mut right = right.split('.');

    loop {
        match (left.next(), right.next()) {
            (Some(left), Some(right)) => match compare_identifiers(left, right) {
                Ordering::Equal => continue,
                order => return order,
            },
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (None, None) => return Ordering::Equal,
        }
    }
}

fn compare_identifiers(left: &str, right: &str) -> Ordering {
    match (is_numeric(left), is_numeric(right)) {
        // Valid numeric identifiers have no leading zeros, so length determines
        // magnitude first, even when the values exceed u64.
        (true, true) => left.len().cmp(&right.len()).then_with(|| left.cmp(right)),
        (true, false) => Ordering::Less,
        (false, true) => Ordering::Greater,
        (false, false) => left.cmp(right),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_versions_round_trip() {
        for input in [
            "0.0.0",
            "18446744073709551615.18446744073709551615.18446744073709551615",
            "1.2.3+001.Build-7",
            "1.2.3-0.01a.00-.18446744073709551616.-+build.007",
        ] {
            let version: Version = input.parse().expect(input);
            assert_eq!(version.to_string(), input);
        }
    }

    #[test]
    fn invalid_versions_are_rejected() {
        use ParseVersionError::*;

        for (input, error) in [
            ("18446744073709551616.0.0", CoreOverflow),
            ("0.18446744073709551616.0", CoreOverflow),
            ("0.0.18446744073709551616", CoreOverflow),
            ("01.2.3", InvalidCore),
            ("1.02.3", InvalidCore),
            ("1.2.03", InvalidCore),
            ("1.2", InvalidCore),
            ("1.2.3.4", InvalidCore),
            ("1..3", InvalidCore),
            ("v1.2.3", InvalidCore),
            (" 1.2.3", InvalidCore),
            ("1.2.3\n", InvalidCore),
            ("1.2.3-01", InvalidPrerelease),
            ("1.2.3-alpha.00", InvalidPrerelease),
            ("1.2.3-", InvalidPrerelease),
            ("1.2.3-.alpha", InvalidPrerelease),
            ("1.2.3-alpha..1", InvalidPrerelease),
            ("1.2.3-alpha.", InvalidPrerelease),
            ("1.2.3-α", InvalidPrerelease),
            ("1.2.3+", InvalidBuild),
            ("1.2.3+build..1", InvalidBuild),
            ("1.2.3+build+extra", InvalidBuild),
            ("1.2.3+build_1", InvalidBuild),
        ] {
            assert_eq!(input.parse::<Version>(), Err(error), "{input:?}");
        }
    }

    #[test]
    fn build_metadata_affects_equality_but_not_precedence() {
        let left: Version = "1.2.3-alpha+linux.001".parse().unwrap();
        let right: Version = "1.2.3-alpha+mac.001".parse().unwrap();
        assert_eq!(left.to_string(), "1.2.3-alpha+linux.001");
        assert_eq!(right.to_string(), "1.2.3-alpha+mac.001");
        assert_ne!(left, right);
        assert_eq!(left.cmp_precedence(&right), Ordering::Equal);
    }

    #[test]
    fn versions_follow_semver_precedence() {
        for (lower, higher) in [
            ("2.99.99", "10.0.0-alpha"),
            ("2.2.99", "2.10.0-alpha"),
            ("2.2.2", "2.2.10-alpha"),
            ("1.0.0-2", "1.0.0-10"),
            ("1.0.0-18446744073709551616", "1.0.0-18446744073709551617"),
            ("1.0.0-99999999999999999999", "1.0.0-100000000000000000000"),
            ("1.0.0-99", "1.0.0-0a"),
            ("1.0.0-Z", "1.0.0-a"),
            ("1.0.0-alpha10", "1.0.0-alpha2"),
            ("1.0.0-alpha", "1.0.0-alpha.1"),
            ("1.0.0-alpha.1", "1.0.0-alpha.beta"),
            ("1.0.0-rc.1", "1.0.0"),
        ] {
            let left: Version = lower.parse().expect(lower);
            let right: Version = higher.parse().expect(higher);
            assert_eq!(
                left.cmp_precedence(&right),
                Ordering::Less,
                "{lower} < {higher}"
            );
            assert_eq!(
                right.cmp_precedence(&left),
                Ordering::Greater,
                "{higher} > {lower}"
            );
        }
    }
}
