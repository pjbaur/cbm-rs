#![allow(dead_code)]
// consumed by Reader/platform/UI tasks (4-8); lib.rs in Task 4 makes pub items reachable

use std::time::Duration;

pub mod addrs;
pub mod linux;
#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(target_os = "linux")]
use linux as platform;
#[cfg(target_os = "macos")]
use macos as platform;

/// One snapshot of the 16 /proc/net/dev-style counters, stamped with
/// the read time shared by all samples of one platform read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Statistics {
    pub timestamp: Duration,
    pub rx_bytes: u64,
    pub rx_packets: u64,
    pub rx_errs: u64,
    pub rx_drop: u64,
    pub rx_fifo: u64,
    pub rx_frame: u64,
    pub rx_compressed: u64,
    pub rx_multicast: u64,
    pub tx_bytes: u64,
    pub tx_packets: u64,
    pub tx_errs: u64,
    pub tx_drop: u64,
    pub tx_fifo: u64,
    pub tx_frame: u64,
    pub tx_compressed: u64,
    pub tx_multicast: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sample {
    pub name: String,
    pub statistics: Statistics,
}

/// Per-interface speed state, ported from statistics::Interface in the
/// C version. Holds the last two samples to difference them.
pub struct Interface {
    name: String,
    updated: bool,
    initialized: bool,
    warmup_count: u32,
    statistics: [Statistics; 2],
    receive_speed: f64,
    transmit_speed: f64,
    receive_max: f64,
    transmit_max: f64,
}

impl Interface {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_string(),
            updated: false,
            initialized: false,
            warmup_count: 0,
            statistics: [Statistics::default(); 2],
            receive_speed: 0.0,
            transmit_speed: 0.0,
            receive_max: 0.0,
            transmit_max: 0.0,
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn set_updated(&mut self, updated: bool) {
        self.updated = updated;
    }

    pub fn is_updated(&self) -> bool {
        self.updated
    }

    pub fn update(&mut self, statistics: &Statistics) {
        self.updated = true;

        // First sample: baseline only, no speeds yet.
        if !self.initialized {
            self.statistics[0] = *statistics;
            self.initialized = true;
            return;
        }

        self.statistics[1] = self.statistics[0];
        self.statistics[0] = *statistics;

        let x0 = self.statistics[1];
        let x1 = self.statistics[0];
        let dt = x1.timestamp.as_secs_f64() - x0.timestamp.as_secs_f64();

        let counters_reset = x1.rx_bytes < x0.rx_bytes || x1.tx_bytes < x0.tx_bytes;
        if dt <= 0.0 || counters_reset {
            // Reset/wrap (macOS 4 GiB wrap lands here) or non-positive
            // dt: delta is meaningless. Report zero, keep the new
            // baseline, leave maxima untouched.
            self.receive_speed = 0.0;
            self.transmit_speed = 0.0;
            self.warmup_count += 1;
            return;
        }

        self.receive_speed = (x1.rx_bytes - x0.rx_bytes) as f64 / dt;
        self.transmit_speed = (x1.tx_bytes - x0.tx_bytes) as f64 / dt;
        self.warmup_count += 1;

        // Skip the first 8 updates so boot-time backlog does not show
        // up as a false initial peak.
        if self.warmup_count < 8 {
            return;
        }
        if self.receive_speed > self.receive_max {
            self.receive_max = self.receive_speed;
        }
        if self.transmit_speed > self.transmit_max {
            self.transmit_max = self.transmit_speed;
        }
    }

    pub fn receive_speed(&self) -> f64 {
        self.receive_speed
    }

    pub fn transmit_speed(&self) -> f64 {
        self.transmit_speed
    }

    pub fn receive_max(&self) -> f64 {
        self.receive_max
    }

    pub fn transmit_max(&self) -> f64 {
        self.transmit_max
    }

    pub fn total_speed(&self) -> f64 {
        self.receive_speed + self.transmit_speed
    }

    /// Lifetime rx+tx byte counters of the latest sample; zero means
    /// the interface has never carried traffic (hide-idle test).
    pub fn lifetime_bytes(&self) -> u64 {
        self.statistics[0]
            .rx_bytes
            .saturating_add(self.statistics[0].tx_bytes)
    }
}

/// Owns the interface list; one `update()` per display tick.
pub struct Reader {
    interfaces: Vec<Interface>,
}

impl Default for Reader {
    fn default() -> Self {
        Self::new()
    }
}

impl Reader {
    pub fn new() -> Self {
        Self {
            interfaces: Vec::new(),
        }
    }

    /// Fold one platform read into the interface list: mark-stale,
    /// find-or-append by name, update, drop what never appeared.
    pub fn apply(&mut self, samples: &[Sample]) {
        for iface in &mut self.interfaces {
            iface.set_updated(false);
        }
        for sample in samples {
            if let Some(iface) = self.interfaces.iter_mut().find(|i| i.name() == sample.name) {
                iface.update(&sample.statistics);
            } else {
                let mut iface = Interface::new(&sample.name);
                iface.update(&sample.statistics);
                self.interfaces.push(iface);
            }
        }
        self.interfaces.retain(|i| i.is_updated());
    }

    /// Sample the platform now and apply it.
    pub fn update(&mut self) -> std::io::Result<()> {
        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default();
        let samples = platform::read_samples(timestamp)?;
        self.apply(&samples);
        Ok(())
    }

    pub fn interfaces(&self) -> &[Interface] {
        &self.interfaces
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stats(rx: u64, tx: u64, secs: u64) -> Statistics {
        Statistics {
            timestamp: Duration::from_secs(secs),
            rx_bytes: rx,
            tx_bytes: tx,
            ..Default::default()
        }
    }

    #[test]
    fn new_interface_zeroes_members() {
        let iface = Interface::new("eth0");
        assert_eq!(iface.name(), "eth0");
        assert_eq!(iface.receive_speed(), 0.0);
        assert_eq!(iface.transmit_speed(), 0.0);
        assert_eq!(iface.receive_max(), 0.0);
        assert_eq!(iface.transmit_max(), 0.0);
    }

    #[test]
    fn marked_updated_after_first_sample() {
        let mut iface = Interface::new("eth0");
        iface.update(&stats(0, 0, 1));
        assert!(iface.is_updated());
    }

    #[test]
    fn counter_reset_does_not_spike() {
        let mut iface = Interface::new("eth0");
        let mut rx = 100_000u64;
        let mut tx = 80_000u64;
        for i in 0..20u64 {
            iface.update(&stats(rx, tx, 100 + i));
            rx += 1000;
            tx += 1000;
        }
        assert!((iface.receive_speed() - 1000.0).abs() < 1e-9);
        assert!((iface.receive_max() - 1000.0).abs() < 1e-9);

        iface.update(&stats(100, 50, 120)); // counters reset
        assert_eq!(iface.receive_speed(), 0.0);
        assert_eq!(iface.transmit_speed(), 0.0);
        assert!((iface.receive_max() - 1000.0).abs() < 1e-9);
        assert!(iface.is_updated());

        iface.update(&stats(600, 300, 121)); // recovery from new baseline
        assert!((iface.receive_speed() - 500.0).abs() < 1e-9);
    }

    #[test]
    fn late_interface_gets_own_warmup() {
        let mut early = Interface::new("eth0");
        let mut late = Interface::new("wlan0");
        let mut rx = 1000u64;
        for i in 0..50u64 {
            early.update(&stats(rx, rx, 100 + i));
            rx += 100;
        }
        assert!(early.receive_max() > 0.0);

        late.update(&stats(500_000, 500_000, 200));
        late.update(&stats(500_010, 500_010, 201));
        assert_eq!(late.receive_max(), 0.0); // still inside warmup
        assert!((late.receive_speed() - 10.0).abs() < 1e-9);
    }

    #[test]
    fn max_recorded_after_warmup_window() {
        let mut iface = Interface::new("eth0");
        let mut rx = 0u64;
        for i in 0..=8u64 {
            iface.update(&stats(rx, rx, i));
            rx += 100;
        }
        assert!((iface.receive_max() - 100.0).abs() < 1e-9);
    }

    #[test]
    fn lifetime_bytes_sums_latest_sample() {
        let mut iface = Interface::new("eth0");
        iface.update(&stats(100, 28, 1));
        assert_eq!(iface.lifetime_bytes(), 128);
    }

    const TWO_IFACE_FIXTURE: &str = "Inter-|   Receive                             |  Transmit\n\
     face |bytes    packets errs drop fifo frame compressed multicast|bytes    packets\n\
     \x20 lo: 123456 789 0 0 0 0 0 0  654321 432 0 0 0 0 0 0\n\
     \x20 eth0: 1000 10 0 0 0 0 0 0  2000 20 0 0 0 0 0 0\n";

    #[test]
    fn parse_extracts_interfaces() {
        let ts = Duration::new(42, 7_000);
        let out = crate::stats::linux::parse_proc_net_dev(TWO_IFACE_FIXTURE, ts);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].name, "lo");
        assert_eq!(out[1].name, "eth0");
        assert_eq!(out[1].statistics.rx_bytes, 1000);
        assert_eq!(out[1].statistics.tx_bytes, 2000);
        assert_eq!(out[1].statistics.rx_packets, 10);
        assert_eq!(out[1].statistics.timestamp, ts);
    }

    #[test]
    fn parse_skips_malformed_lines() {
        let out = crate::stats::linux::parse_proc_net_dev(
            "garbage no colon\n eth9: 1 2 3\n",
            Duration::default(),
        );
        assert!(out.is_empty());
    }

    #[test]
    fn parse_skips_non_numeric_counter() {
        // 16 fields but the 4th is not a number -> whole line skipped
        let out = crate::stats::linux::parse_proc_net_dev(
            " eth9: 1 2 3 x 5 6 7 8  9 10 11 12 13 14 15 16\n",
            Duration::default(),
        );
        assert!(out.is_empty());
    }

    #[test]
    fn reader_applies_and_removes_interfaces() {
        let mut reader = Reader::new();
        let ts = Duration::from_secs(1);
        reader.apply(&crate::stats::linux::parse_proc_net_dev(
            TWO_IFACE_FIXTURE,
            ts,
        ));
        reader.apply(&crate::stats::linux::parse_proc_net_dev(
            TWO_IFACE_FIXTURE,
            ts + Duration::from_secs(1),
        ));
        assert_eq!(reader.interfaces().len(), 2);

        // eth0 disappears from the source: removed next round.
        reader.apply(&crate::stats::linux::parse_proc_net_dev(
            "  lo: 123456 789 0 0 0 0 0 0  654321 432 0 0 0 0 0 0\n",
            ts + Duration::from_secs(2),
        ));
        assert_eq!(reader.interfaces().len(), 1);
        assert_eq!(reader.interfaces()[0].name(), "lo");
    }
}
