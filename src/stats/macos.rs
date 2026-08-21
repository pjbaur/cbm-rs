use std::io;
use std::time::Duration;

use super::Sample;

/// Placeholder; implemented in the macOS sysctl task.
pub fn read_samples(_timestamp: Duration) -> io::Result<Vec<Sample>> {
    unimplemented!("macOS sysctl reader arrives in a later commit")
}
