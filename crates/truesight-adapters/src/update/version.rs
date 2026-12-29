//! Release versions and channels.

use super::CHECKSUMS;
use crate::json::{JsonVal, parse_json_root};
use std::fmt;

/// `major.minor.patch`, or `major.minor.patch-rc.N` for a test version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version {
    numbers: [u32; 3],
    /// The official version comes after all of its test versions.
    rc: u32,
}

const OFFICIAL: u32 = u32::MAX;

impl Version {
    /// The running version.
    pub fn current() -> Option<Self> {
        Self::parse(env!("CARGO_PKG_VERSION"))
    }

    /// Reads a version or a release tag. Nothing but digits, dots, `v` and `-rc.` is accepted, so
    /// the text of a parsed version is safe in an address.
    pub fn parse(text: &str) -> Option<Self> {
        let number = |text: &str| {
            let digits = (1..=6).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_digit());
            digits.then(|| text.parse().ok()).flatten()
        };
        let text = text.strip_prefix('v').unwrap_or(text);
        let (numbers, rc) = match text.split_once("-rc.") {
            Some((numbers, rc)) => (numbers, number(rc)?),
            None => (text, OFFICIAL),
        };
        let mut parts = numbers.split('.').map(number);
        let numbers = [parts.next()??, parts.next()??, parts.next()??];
        parts.next().is_none().then_some(Self { numbers, rc })
    }

    pub fn is_test(self) -> bool {
        self.rc != OFFICIAL
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [major, minor, patch] = self.numbers;
        write!(f, "{major}.{minor}.{patch}")?;
        if self.is_test() {
            write!(f, "-rc.{}", self.rc)?;
        }
        Ok(())
    }
}

/// Which releases are offered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateChannel {
    /// Only official versions.
    Official,
    /// Test versions too; an official version is offered as soon as it is newer.
    Test,
}

impl UpdateChannel {
    pub const ALL: [Self; 2] = [Self::Official, Self::Test];

    /// The channel of someone who has not chosen one: that of the version they run.
    pub fn of_running_version() -> Self {
        if Version::current().is_some_and(Version::is_test) {
            Self::Test
        } else {
            Self::Official
        }
    }

    pub const fn as_config_str(self) -> &'static str {
        match self {
            Self::Official => "official",
            Self::Test => "test",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim().trim_matches('"');
        Self::ALL.into_iter().find(|c| c.as_config_str() == text)
    }
}

/// The newest complete release in a GitHub release list. `None` when it is not such a list.
pub(super) fn newest_in(
    list: &str,
    channel: UpdateChannel,
    archive: &str,
) -> Option<Option<Version>> {
    let JsonVal::Arr(releases) = parse_json_root(list)? else {
        return None;
    };
    let is_true = |release: &JsonVal, key| matches!(release.get(key), Some(JsonVal::Word("true")));
    let has_file = |release: &JsonVal, name| match release.get("assets") {
        Some(JsonVal::Arr(files)) => files
            .iter()
            .any(|file| file.get("name").and_then(JsonVal::as_str) == Some(name)),
        _ => false,
    };
    let offered = releases.iter().filter_map(|release| {
        let version = Version::parse(release.get("tag_name")?.as_str()?)?;
        let is_test = version.is_test() || is_true(release, "prerelease");
        // Files are uploaded one by one, so a fresh release can be incomplete.
        let complete = has_file(release, archive) && has_file(release, CHECKSUMS);
        let wanted = !is_test || channel == UpdateChannel::Test;
        (wanted && complete && !is_true(release, "draft")).then_some(version)
    });
    Some(offered.max())
}
