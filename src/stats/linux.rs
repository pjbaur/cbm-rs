use std::time::Duration;

use super::{Sample, Statistics};

#[cfg(target_os = "linux")]
use std::fs;
#[cfg(target_os = "linux")]
use std::io;

/// Parse the contents of /proc/net/dev; all samples share `timestamp`.
/// Lines without a colon or with fewer than 16 counter fields are
/// skipped, matching the C sscanf == 16 check.
pub fn parse_proc_net_dev(content: &str, timestamp: Duration) -> Vec<Sample> {
    let mut samples = Vec::new();
    for line in content.lines() {
        let Some(colon) = line.find(':') else {
            continue;
        };
        let name = line[..colon].trim_start();

        let mut fields = line[colon + 1..]
            .split_whitespace()
            .map(|f| f.parse::<u64>());
        let mut counters = [0u64; 16];
        let mut ok = true;
        for slot in &mut counters {
            match fields.next() {
                Some(Ok(v)) => *slot = v,
                _ => {
                    ok = false;
                    break;
                }
            }
        }
        if !ok {
            continue;
        }

        let s = counters;
        samples.push(Sample {
            name: name.to_string(),
            statistics: Statistics {
                timestamp,
                rx_bytes: s[0],
                rx_packets: s[1],
                rx_errs: s[2],
                rx_drop: s[3],
                rx_fifo: s[4],
                rx_frame: s[5],
                rx_compressed: s[6],
                rx_multicast: s[7],
                tx_bytes: s[8],
                tx_packets: s[9],
                tx_errs: s[10],
                tx_drop: s[11],
                tx_fifo: s[12],
                tx_frame: s[13],
                tx_compressed: s[14],
                tx_multicast: s[15],
            },
        });
    }
    samples
}

/// Read live samples from /proc/net/dev.
#[cfg(target_os = "linux")]
pub fn read_samples(timestamp: Duration) -> io::Result<Vec<Sample>> {
    let content = fs::read_to_string("/proc/net/dev")?;
    Ok(parse_proc_net_dev(&content, timestamp))
}
