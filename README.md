# semverkit

Zero-dependency Rust library and CLI for SemVer 2.0.0 parsing, precedence comparison, version bumping, and range resolution.

## Features

- **Zero runtime dependencies** — pure Rust standard library with `u64` core components and overflow checks.
- **Full SemVer 2.0.0 precedence** — separates strict equality (including build metadata) from SemVer precedence ordering (`cmp_precedence`).
- **Range resolution** — parse version ranges and resolve the best matching candidate from a local version list, with optional `--json` output.
- **Version bumping** — compute next `major`, `minor`, and `patch` releases from the CLI or library.

## Installation

```sh
cargo install --path .
```

## CLI Usage

```sh
# Parse and validate a SemVer 2.0.0 string
semverkit parse 1.4.2-rc.1+build.42

# Compare two versions by SemVer precedence
semverkit compare 1.2.0-alpha.1 1.2.0

# Bump major, minor, or patch
semverkit major 1.4.2
semverkit minor 1.4.2
semverkit patch 1.4.2

# Resolve the highest matching version for a range
semverkit resolve "^1.2.0" 1.1.9 1.2.3 1.5.0 2.0.0
semverkit resolve --json "^1.2.0" 1.1.9 1.2.3 1.5.0 2.0.0
```

## Library Usage

```rust
use std::str::FromStr;
use semverkit::{Range, Version};

let v = Version::from_str("1.4.2").unwrap();
let range = Range::from_str("^1.2.0").unwrap();
assert!(range.matches(&v));
```

## Development

```sh
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## License

MIT — see [LICENSE](LICENSE).
