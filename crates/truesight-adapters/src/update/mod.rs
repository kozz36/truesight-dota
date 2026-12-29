//! Finds newer releases of the app on GitHub and installs them over the running copy.
//!
//! - `version`: release versions, channels and which release to offer.
//! - `install`: checked download and replacement of the installed files.

mod install;
#[cfg(test)]
mod tests;
mod version;

pub use install::{discard_replaced_files, install};
pub use version::{UpdateChannel, Version};

use crate::platform::run_curl;

const RELEASES: &str = "https://api.github.com/repos/kozz36/truesight-dota/releases?per_page=30";
const DOWNLOADS: &str = "https://github.com/kozz36/truesight-dota/releases/download";
const CHECKSUMS: &str = "SHA256SUMS";

/// Why an update did not happen. The installed version keeps working in every case.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateError {
    /// GitHub could not be reached or answered something unexpected.
    Network,
    /// The download is not the published file.
    Checksum,
    /// The files next to the program cannot be replaced.
    Folder,
    /// The new version does not start on this computer.
    Broken,
    /// There are no downloads for this system.
    Unsupported,
}

/// The release archive for this system.
const fn archive_name() -> Option<&'static str> {
    if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Some("truesight-dota-linux-x86_64.tar.gz")
    } else if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        // Also for installations made with the MSI: its folder belongs to the user.
        Some("truesight-dota-windows-x86_64.zip")
    } else {
        None
    }
}

/// The newest release of `channel`, which can be older than the running version. Blocks on the
/// network.
pub fn newest(channel: UpdateChannel) -> Result<Option<Version>, UpdateError> {
    let archive = archive_name().ok_or(UpdateError::Unsupported)?;
    let list = run_curl(RELEASES, &["--proto", "=https"], "release list")
        .map_err(|_| UpdateError::Network)?;
    version::newest_in(&list, channel, archive).ok_or(UpdateError::Network)
}
