# cbm-rs Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build cbm-rs, a faithful Rust clone of CBM (Color Bandwidth Meter) with four extras: sorting, hide-idle, a grand-total row, and IPv6 addresses.

**Architecture:** Single binary crate. `stats` module holds the platform-blind traffic-math engine (ported from `src/statistics.cpp`) plus platform readers (Linux `/proc/net/dev`, macOS `NET_RT_IFLIST2` sysctl). `app` holds UI state, `ui` draws with ratatui, `main` runs a synchronous poll/sample/redraw loop keyed off the update interval — same tick semantics as the C version.

**Tech Stack:** Rust (edition 2021, stable), ratatui 0.29 + crossterm (via `ratatui::crossterm`), clap 4 (derive), libc.

**Spec:** `docs/superpowers/specs/2026-08-20-cbm-rs-clone-design.md` (same repo).

## Global Constraints

- Project root: `/Users/paulbaur/projects/cbm-rs`, fresh git repo, default branch `master`.
- Binary and package name: `cbm-rs`. License GPL-2.0 (copy text from `/Users/paulbaur/projects/cbm/COPYING`).
- Rust edition 2021, stable toolchain, no async crates.
- Dependencies exactly: `ratatui = "0.29"`, `clap = { version = "4", features = ["derive"] }`, `libc = "0.2"`. crossterm used only through `ratatui::crossterm` re-export.
- Stats semantics must match C exactly: first sample = baseline with zero speeds; counter reset/wrap or dt<=0 reports zero and keeps new baseline; maxima tracked only after 8 updates per interface; prefix scaling divides by 1000 above 1000 with prefixes "" k M G T P E Z Y.
- Output formatting: `{:>8.2}` value, space, prefix, `B/s` or `b/s`.
- Keys: `b` bits/bytes, `q` quit, `+`/`-` interval ±100ms floored at 100, Up/`p` and Down/`n` selection, `s` sort cycle Name→Total→Receive, `i` hide-idle.
- Every task ends with `cargo fmt --check`, `cargo clippy -- -D warnings`, and `cargo test` clean before commit.
- One logical change per commit; short imperative subject, body explaining what and why.

---

### Task 1: Scaffold repository

**Files:**
- Create: `Cargo.toml`, `src/main.rs`, `.gitignore`, `LICENSE` (repo root `/Users/paulbaur/projects/cbm-rs`)
- Exists already: `docs/superpowers/specs/`, `docs/superpowers/plans/`

**Interfaces:**
- Consumes: nothing.
- Produces: compilable crate `cbm-rs` with clap `--help`/`--version`; dependency set for all later tasks.

- [ ] **Step 1: Initialize git and cargo**

```bash
cd /Users/paulbaur/projects/cbm-rs
git init -b master
cargo init --name cbm-rs --edition 2021
```

(`cargo init` on a non-empty dir is fine; it only adds `Cargo.toml`, `src/main.rs`, `.gitignore`.)

- [ ] **Step 2: Overwrite `.gitignore`**

```gitignore
/target
.superpowers/
.trees/
.DS_Store
Thumbs.db
.env
.env.local
.env.*.local
.claude/settings.local.json
```

- [ ] **Step 3: Copy the license**

```bash
cp /Users/paulbaur/projects/cbm/COPYING /Users/paulbaur/projects/cbm-rs/LICENSE
```

- [ ] **Step 4: Write `Cargo.toml`**

```toml
[package]
name = "cbm-rs"
version = "0.1.0"
edition = "2021"
description = "Display in real time the network traffic speed"
license = "GPL-2.0"

[dependencies]
ratatui = "0.29"
clap = { version = "4", features = ["derive"] }
libc = "0.2"
```

- [ ] **Step 5: Write `src/main.rs` (clap skeleton)**

```rust
use clap::Parser;

/// Display the current traffic on all network devices
#[derive(Parser)]
#[command(name = "cbm-rs", version, about)]
struct Cli;

fn main() {
    Cli::parse();
}
```

- [ ] **Step 6: Verify build and flags**

Run: `cargo run -- --version` → expect `cbm-rs 0.1.0`.
Run: `cargo run -- --help` → expect usage text with `--help`/`--version`.
Run: `cargo fmt --check && cargo clippy -- -D warnings && cargo test` → clean.

- [ ] **Step 7: Commit**

```bash
git add -A
git commit -m "Scaffold cbm-rs crate with clap CLI

Cargo skeleton for the Rust clone of CBM: edition 2021, ratatui,
clap, libc. --help/--version work via clap derive. GPL-2.0 to
match the upstream C project."
```

---

### Task 2: Bandwidth formatting

**Files:**
- Create: `src/format.rs`
- Modify: `src/main.rs` (add `mod format;`)

**Interfaces:**
- Consumes: nothing.
- Produces: `pub fn format_bandwidth(bytes_per_second: f64, show_bits: bool) -> String` — used by `ui.rs` for all six speed columns.

- [ ] **Step 1: Write failing tests** (append inside `src/format.rs`)

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_bytes() {
        assert_eq!(format_bandwidth(0.0, false), "    0.00  B/s");
    }

    #[test]
    fn kilo_boundary_uses_decimal_1000() {
        assert_eq!(format_bandwidth(1234.0, false), "    1.23 kB/s");
        assert_eq!(format_bandwidth(1234.0, true), "    9.87 kb/s");
    }

    #[test]
    fn exact_1000_stays_unprefixed() {
        assert_eq!(format_bandwidth(1000.0, false), " 1000.00  B/s");
    }

    #[test]
    fn width_is_value_only() {
        // value field is width 8; " 123.45" + " " + "" + "B/s"
        assert_eq!(format_bandwidth(123.45, false), "  123.45  B/s");
    }

    #[test]
    fn prefix_caps_at_yotta() {
        // 1e30 would divide past Y; the prefix array must cap at Y (C
        // reads out of bounds here — deliberate fix in the port).
        let s = format_bandwidth(1e30, false);
        assert!(s.ends_with("YB/s"));
    }
}
```

- [ ] **Step 2: Run to verify failure**

Run: `cargo test`
Expected: FAIL — `format_bandwidth` not defined.

- [ ] **Step 3: Implement**

```rust
/// Format a bandwidth the way cbm does: value scaled by 1000s into a
/// width-8 two-decimal field, SI prefix, and B/s or b/s unit.
pub fn format_bandwidth(bytes_per_second: f64, show_bits: bool) -> String {
    const PREFIXES: [&str; 9] = ["", "k", "M", "G", "T", "P", "E", "Z", "Y"];

    let (mut value, unit) = if show_bits {
        (bytes_per_second * 8.0, "b/s")
    } else {
        (bytes_per_second, "B/s")
    };

    let mut prefix = 0;
    while prefix + 1 < PREFIXES.len() && value > 1000.0 {
        value /= 1000.0;
        prefix += 1;
    }

    format!("{value:>8.2} {}{}", PREFIXES[prefix], unit)
}
```

Add `mod format;` to `src/main.rs`.

- [ ] **Step 4: Run to verify pass**

Run: `cargo test` → PASS. `cargo fmt --check && cargo clippy -- -D warnings` → clean.

- [ ] **Step 5: Commit**

```bash
git add src/format.rs src/main.rs
git commit -m "Add cbm-compatible bandwidth formatter

Port of formatBandwidth(): decimal 1000 scaling, prefixes up to Y,
width-8 two-decimal value, B/s vs b/s. Unlike the C code the prefix
index is capped at Y to avoid reading past the array for extreme
values."
```

---

### Task 3: Stats core — Statistics, Sample, Interface

**Files:**
- Create: `src/stats/mod.rs`
- Modify: `src/main.rs` (replace `mod format;` block with `mod format; mod stats;`)

**Interfaces:**
- Consumes: nothing.
- Produces (in `crate::stats`):
  - `#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)] pub struct Statistics { pub timestamp: Duration, pub rx_bytes: u64, pub rx_packets: u64, pub rx_errs: u64, pub rx_drop: u64, pub rx_fifo: u64, pub rx_frame: u64, pub rx_compressed: u64, pub rx_multicast: u64, pub tx_bytes: u64, pub tx_packets: u64, pub tx_errs: u64, pub tx_drop: u64, pub tx_fifo: u64, pub tx_frame: u64, pub tx_compressed: u64, pub tx_multicast: u64 }`
  - `#[derive(Clone, Debug, PartialEq)] pub struct Sample { pub name: String, pub statistics: Statistics }`
  - `pub struct Interface` with `pub fn new(name: &str) -> Self`, `pub fn name(&self) -> &str`, `pub fn set_updated(&mut self, updated: bool)`, `pub fn is_updated(&self) -> bool`, `pub fn update(&mut self, statistics: &Statistics)`, `pub fn receive_speed(&self) -> f64`, `pub fn transmit_speed(&self) -> f64`, `pub fn receive_max(&self) -> f64`, `pub fn transmit_max(&self) -> f64`, `pub fn total_speed(&self) -> f64`, `pub fn lifetime_bytes(&self) -> u64`

- [ ] **Step 1: Write failing tests** (in `src/stats/mod.rs`)

```rust
#[cfg(test)]
mod tests {
    use super::*;

    fn stats(rx: u64, tx: u64, secs: u64) -> Statistics {
        Statistics { timestamp: Duration::from_secs(secs), rx_bytes: rx, tx_bytes: tx, ..Default::default() }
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
}
```

- [ ] **Step 2: Run to verify failure**

Run: `cargo test`
Expected: FAIL — `Statistics`/`Interface` not defined.

- [ ] **Step 3: Implement** (top of `src/stats/mod.rs`)

```rust
use std::time::Duration;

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
```

Add `mod stats;` to `src/main.rs` (keep `mod format;`).

- [ ] **Step 4: Run to verify pass**

Run: `cargo test` → PASS (7 new tests). `cargo fmt --check && cargo clippy -- -D warnings` → clean.

- [ ] **Step 5: Commit**

```bash
git add src/stats/mod.rs src/main.rs
git commit -m "Add interface speed engine ported from cbm

Statistics/Sample/Interface mirror src/statistics.cpp: two-sample
differencing, counter-reset and non-positive-dt handling, per-
interface 8-update warmup before maxima, decimal speeds in bytes
per second. Timestamps are Durations so tests are deterministic."
```

---

### Task 4: Reader and /proc/net/dev parser

**Files:**
- Create: `src/stats/linux.rs`, `tests/stats_reader.rs`
- Modify: `src/stats/mod.rs` (add Reader + platform dispatch)

**Interfaces:**
- Consumes: `Statistics`, `Sample`, `Interface` from Task 3.
- Produces:
  - `crate::stats::linux::pub fn parse_proc_net_dev(content: &str, timestamp: Duration) -> Vec<Sample>` (pure, all platforms)
  - `crate::stats::linux::pub fn read_samples(timestamp: Duration) -> std::io::Result<Vec<Sample>>` (`#[cfg(target_os = "linux")]`)
  - `crate::stats::macos::pub fn read_samples(timestamp: Duration) -> std::io::Result<Vec<Sample>>` (`#[cfg(target_os = "macos")]`, Task 5)
  - `crate::stats::Reader` with `pub fn new() -> Self`, `pub fn apply(&mut self, samples: &[Sample])`, `pub fn update(&mut self) -> std::io::Result<()>`, `pub fn interfaces(&self) -> &[Interface]`

- [ ] **Step 1: Write failing unit tests** (append to `src/stats/mod.rs` tests module)

```rust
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
    fn reader_applies_and_removes_interfaces() {
        let mut reader = Reader::new();
        let ts = Duration::from_secs(1);
        reader.apply(&crate::stats::linux::parse_proc_net_dev(TWO_IFACE_FIXTURE, ts));
        reader.apply(&crate::stats::linux::parse_proc_net_dev(TWO_IFACE_FIXTURE, ts + Duration::from_secs(1)));
        assert_eq!(reader.interfaces().len(), 2);

        // eth0 disappears from the source: removed next round.
        reader.apply(&crate::stats::linux::parse_proc_net_dev(
            "  lo: 123456 789 0 0 0 0 0 0  654321 432 0 0 0 0 0 0\n",
            ts + Duration::from_secs(2),
        ));
        assert_eq!(reader.interfaces().len(), 1);
        assert_eq!(reader.interfaces()[0].name(), "lo");
    }
```

Also create `tests/stats_reader.rs` (integration — exercises the public API end to end):

```rust
use cbm_rs::stats::{self, Reader};
use std::time::Duration;

const SNAP_A: &str = "  eth0: 1000 10 0 0 0 0 0 0  2000 20 0 0 0 0 0 0\n";
const SNAP_B: &str = "  eth0: 3000 30 0 0 0 0 0 0  5000 50 0 0 0 0 0 0\n";

#[test]
fn speeds_converge_across_snapshots() {
    let mut reader = Reader::new();
    reader.apply(&stats::linux::parse_proc_net_dev(SNAP_A, Duration::from_secs(0)));
    reader.apply(&stats::linux::parse_proc_net_dev(SNAP_B, Duration::from_secs(2)));
    let eth0 = &reader.interfaces()[0];
    assert!((eth0.receive_speed() - 1000.0).abs() < 1e-9);
    assert!((eth0.transmit_speed() - 1500.0).abs() < 1e-9);
    assert_eq!(eth0.lifetime_bytes(), 8000);
}
```

Note: integration tests need the crate's modules public — `src/main.rs` must become `mod format; mod stats;` plus a `src/lib.rs` with `pub mod format; pub mod stats;`. Adjust `main.rs` to keep only `mod`-free code and put shared modules behind lib. Concretely:

- Create `src/lib.rs`: `pub mod format; pub mod stats;`
- `src/main.rs` keeps `use clap::Parser;` skeleton only (no `mod` lines).

- [ ] **Step 2: Run to verify failure**

Run: `cargo test`
Expected: FAIL — `linux` module and `Reader` not defined.

- [ ] **Step 3: Implement `src/stats/linux.rs`**

```rust
use std::fs;
use std::io;
use std::time::Duration;

use super::{Sample, Statistics};

/// Parse the contents of /proc/net/dev; all samples share `timestamp`.
/// Lines without a colon or with fewer than 16 counter fields are
/// skipped, matching the C sscanf == 16 check.
pub fn parse_proc_net_dev(content: &str, timestamp: Duration) -> Vec<Sample> {
    let mut samples = Vec::new();
    for line in content.lines() {
        let Some(colon) = line.find(':') else { continue };
        let name = line[..colon].trim_start();

        let mut fields = line[colon + 1..].split_whitespace().map(|f| f.parse::<u64>());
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
```

- [ ] **Step 4: Add Reader and platform dispatch to `src/stats/mod.rs`**

```rust
#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(target_os = "linux")]
use linux as platform;
#[cfg(target_os = "macos")]
use macos as platform;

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
        Self { interfaces: Vec::new() }
    }

    /// Fold one platform read into the interface list: mark-stale,
    /// find-or-append by name, update, drop what never appeared.
    pub fn apply(&mut self, samples: &[Sample]) {
        for iface in &mut self.interfaces {
            iface.set_updated(false);
        }
        for sample in samples {
            if let Some(iface) = self
                .interfaces
                .iter_mut()
                .find(|i| i.name() == sample.name)
            {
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
```

- [ ] **Step 5: Create `src/stats/macos.rs` stub so the crate compiles on macOS**

```rust
use std::io;
use std::time::Duration;

use super::{Sample, Statistics};

/// Placeholder; implemented in the macOS sysctl task.
pub fn read_samples(_timestamp: Duration) -> io::Result<Vec<Sample>> {
    unimplemented!("macOS sysctl reader arrives in a later commit")
}
```

(Compilation gate: `cargo build` must pass on both platforms even mid-stream.)

- [ ] **Step 6: Run to verify pass**

Run: `cargo test` → PASS (4 unit + 1 integration new).
Run: `cargo fmt --check && cargo clippy -- -D warnings` → clean.

- [ ] **Step 7: Commit**

```bash
git add src/lib.rs src/main.rs src/stats/mod.rs src/stats/linux.rs src/stats/macos.rs tests/stats_reader.rs
git commit -m "Add Reader and /proc/net/dev parser

parse_proc_net_dev() is a pure string-to-samples function (testable
everywhere); Reader::apply() ports the mark/find-or-append/prune
loop from the C version. Platform dispatch via cfg; macOS gets a
stub until its sysctl reader lands."
```

---

### Task 5: macOS sysctl reader and address lookup

**Files:**
- Modify: `src/stats/macos.rs` (replace stub)
- Create: `src/stats/addrs.rs`

**Interfaces:**
- Consumes: `Sample`, `Statistics` from Task 3.
- Produces:
  - `crate::stats::macos::pub fn read_samples(timestamp: Duration) -> io::Result<Vec<Sample>>` (real implementation)
  - `crate::stats::addrs::pub fn ipv4_address(ifname: &str) -> Option<String>`
  - `crate::stats::addrs::pub fn ipv6_address(ifname: &str) -> Option<String>` — first global-scope address, link-local fallback

- [ ] **Step 1: Write failing test for the buffer walk** (in `src/stats/macos.rs`)

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn walk_synthetic_iflist2_buffer() {
        // One RTM_IFINFO2 message plus a truncated tail byte, which
        // the walk must ignore rather than read past.
        let mut msg: libc::if_msghdr2 = unsafe { std::mem::zeroed() };
        msg.ifm_type = libc::RTM_IFINFO2;
        msg.ifm_msglen = std::mem::size_of::<libc::if_msghdr2>() as u16;
        msg.ifm_index = 1;
        msg.ifm_snd_drops = 7;
        msg.ifm_data.ifi_ibytes = 500;
        msg.ifm_data.ifi_obytes = 900;
        msg.ifm_data.ifi_ipackets = 5;
        msg.ifm_data.ifi_opackets = 9;
        msg.ifm_data.ifi_ierrors = 1;
        msg.ifm_data.ifi_oerrors = 2;
        msg.ifm_data.ifi_iqdrops = 3;
        msg.ifm_data.ifi_imcasts = 4;
        msg.ifm_data.ifi_omcasts = 6;

        let mut buffer = Vec::new();
        buffer.extend_from_slice(unsafe {
            std::slice::from_raw_parts(
                &msg as *const _ as *const u8,
                msg.ifm_msglen as usize,
            )
        });
        buffer.push(0);

        let samples = parse_iflist2(&buffer, Duration::from_secs(1));
        assert_eq!(samples.len(), 1);
        let s = &samples[0].statistics;
        assert_eq!(s.rx_bytes, 500);
        assert_eq!(s.tx_bytes, 900);
        assert_eq!(s.tx_drop, 7);
        assert_eq!(s.rx_drop, 3);
        assert_eq!(s.rx_packets, 5);
        assert_eq!(s.timestamp, Duration::from_secs(1));
    }
}
```

- [ ] **Step 2: Run to verify failure**

Run: `cargo test walk_synthetic`
Expected: FAIL — `parse_iflist2` not defined.

- [ ] **Step 3: Implement the reader** (replace the stub body of `src/stats/macos.rs`)

```rust
use std::io;
use std::ptr;
use std::time::Duration;

use super::{Sample, Statistics};

/// Read per-interface statistics through the NET_RT_IFLIST2 sysctl
/// (one if_msghdr2 per interface). Kernel quirks for non-platform
/// binaries: byte counters advance in 1 KiB steps and wrap at 4 GiB;
/// Interface::update's reset handling copes with the wrap.
pub fn read_samples(timestamp: Duration) -> io::Result<Vec<Sample>> {
    let mib: [libc::c_int; 6] =
        [libc::CTL_NET, libc::PF_ROUTE, 0, 0, libc::NET_RT_IFLIST2, 0];

    let mut size: libc::size_t = 0;
    if unsafe {
        libc::sysctl(
            mib.as_ptr() as *const libc::c_int,
            6,
            ptr::null_mut(),
            &mut size,
            ptr::null(),
            0,
        )
    } != 0
    {
        return Err(io::Error::last_os_error());
    }

    let mut buffer = vec![0u8; size];
    let mut attempt = 0;
    loop {
        if buffer.is_empty()
            || unsafe {
                libc::sysctl(
                    mib.as_ptr() as *const libc::c_int,
                    6,
                    buffer.as_mut_ptr() as *mut libc::c_void,
                    &mut size,
                    ptr::null(),
                    0,
                )
            } == 0
        {
            break;
        }
        let err = io::Error::last_os_error();
        // The interface list can change between the two sysctl calls;
        // the kernel fails with ENOMEM and reports the larger size.
        if err.raw_os_error() != Some(libc::ENOMEM)
            || size <= buffer.len()
            || attempt >= 16
        {
            return Err(err);
        }
        buffer.resize(size, 0);
        attempt += 1;
    }

    Ok(parse_iflist2(&buffer[..size], timestamp))
}

/// Walk an iflist2 buffer by ifm_msglen. RTM_IFINFO2 messages are
/// longer than sizeof(if_msghdr2) because the kernel appends
/// addresses, and other message types are shorter; stop on a
/// truncated tail rather than read past the buffer.
fn parse_iflist2(buffer: &[u8], timestamp: Duration) -> Vec<Sample> {
    let mut samples = Vec::new();
    let mut offset = 0usize;
    while offset + std::mem::size_of::<u16>() <= buffer.len() {
        let message_length =
            u16::from_ne_bytes([buffer[offset], buffer[offset + 1]]) as usize;
        if message_length < std::mem::size_of::<u16>()
            || offset + message_length > buffer.len()
        {
            break;
        }
        if message_length >= std::mem::size_of::<libc::if_msghdr2>() {
            let message: libc::if_msghdr2 =
                unsafe { ptr::read_unaligned(buffer.as_ptr().add(offset) as *const _) };
            if message.ifm_type == libc::RTM_IFINFO2 {
                if let Some(name) = index_to_name(message.ifm_index) {
                    let data = &message.ifm_data;
                    // fifo/frame/compressed have no BSD counterpart
                    // and stay zero.
                    samples.push(Sample {
                        name,
                        statistics: Statistics {
                            timestamp,
                            rx_bytes: data.ifi_ibytes,
                            rx_packets: data.ifi_ipackets,
                            rx_errs: data.ifi_ierrors,
                            rx_drop: data.ifi_iqdrops,
                            rx_multicast: data.ifi_imcasts,
                            tx_bytes: data.ifi_obytes,
                            tx_packets: data.ifi_opackets,
                            tx_errs: data.ifi_oerrors,
                            tx_drop: message.ifm_snd_drops,
                            tx_multicast: data.ifi_omcasts,
                            ..Default::default()
                        },
                    });
                }
            }
        }
        offset += message_length;
    }
    samples
}

fn index_to_name(index: libc::c_ushort) -> Option<String> {
    let mut buf = [0 as libc::c_char; libc::IFNAMSIZ];
    if unsafe { libc::if_indextoname(index, buf.as_mut_ptr()) }.is_null() {
        return None;
    }
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Some(String::from_utf8_lossy(&buf[..end].iter().map(|&c| c as u8).collect()).into_owned())
}
```

(plus the `#[cfg(test)] mod tests` from Step 1)

- [ ] **Step 4: Run to verify pass**

Run: `cargo test` → PASS. `cargo fmt --check && cargo clippy -- -D warnings` → clean.

- [ ] **Step 5: Implement `src/stats/addrs.rs` (getifaddrs-based, both platforms)**

```rust
use std::ptr;

/// First IPv4 address of `ifname` via getifaddrs(3); the detail
/// panel shows "N/A" when absent.
pub fn ipv4_address(ifname: &str) -> Option<String> {
    let mut interfaces: *mut libc::ifaddrs = ptr::null_mut();
    if unsafe { libc::getifaddrs(&mut interfaces) } != 0 {
        return None;
    }
    let mut result = None;
    let mut cursor = interfaces;
    while !cursor.is_null() {
        let ifa = unsafe { &*cursor };
        cursor = ifa.ifa_next;
        if ifa.ifa_addr.is_null() {
            continue;
        }
        let family = unsafe { (*ifa.ifa_addr).sa_family as i32 };
        if family != libc::AF_INET {
            continue;
        }
        let cname = unsafe {
            std::ffi::CStr::from_ptr(ifa.ifa_name)
        };
        if cname.to_bytes() != ifname.as_bytes() {
            continue;
        }
        let addr = unsafe { &*(ifa.ifa_addr as *const libc::sockaddr_in) };
        if let Some(text) = addr_to_string(ifa.ifa_addr, family) {
            result = Some(text);
            break;
        }
    }
    unsafe { libc::freeifaddrs(interfaces) };
    result
}

/// First global-scope IPv6 address of `ifname`, falling back to
/// link-local (fe80::/10) if that is all there is.
pub fn ipv6_address(ifname: &str) -> Option<String> {
    let mut interfaces: *mut libc::ifaddrs = ptr::null_mut();
    if unsafe { libc::getifaddrs(&mut interfaces) } != 0 {
        return None;
    }
    let mut global = None;
    let mut link_local = None;
    let mut cursor = interfaces;
    while !cursor.is_null() {
        let ifa = unsafe { &*cursor };
        cursor = ifa.ifa_next;
        if ifa.ifa_addr.is_null() {
            continue;
        }
        let family = unsafe { (*ifa.ifa_addr).sa_family as i32 };
        if family != libc::AF_INET6 {
            continue;
        }
        let cname = unsafe { std::ffi::CStr::from_ptr(ifa.ifa_name) };
        if cname.to_bytes() != ifname.as_bytes() {
            continue;
        }
        let addr = unsafe { &*(ifa.ifa_addr as *const libc::sockaddr_in6) };
        let text = addr_to_string(ifa.ifa_addr, family);
        let is_link_local = addr.sin6_addr.s6_addr[0] == 0xfe
            && (addr.sin6_addr.s6_addr[1] & 0xc0) == 0x80;
        match (text, is_link_local) {
            (Some(t), false) if global.is_none() => global = Some(t),
            (Some(t), true) if link_local.is_none() => link_local = Some(t),
            _ => {}
        }
    }
    unsafe { libc::freeifaddrs(interfaces) };
    global.or(link_local)
}

/// inet_ntop for either family; returns a Rust String.
fn addr_to_string(sa: *const libc::sockaddr, family: i32) -> Option<String> {
    let (src, len, buf_len) = if family == libc::AF_INET {
        let a = unsafe { &*(sa as *const libc::sockaddr_in) };
        (&a.sin_addr as *const _ as *const libc::c_void, 4usize, libc::INET_ADDRSTRLEN)
    } else {
        let a = unsafe { &*(sa as *const libc::sockaddr_in6) };
        (&a.sin6_addr as *const _ as *const libc::c_void, 16usize, libc::INET6_ADDRSTRLEN)
    };
    let mut buf = vec![0 as libc::c_char; buf_len];
    let out = unsafe {
        libc::inet_ntop(
            family,
            src,
            buf.as_mut_ptr(),
            buf.len() as libc::socklen_t,
        )
    };
    if out.is_null() {
        return None;
    }
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Some(
        String::from_utf8_lossy(&buf[..end].iter().map(|&c| c as u8).collect()).into_owned(),
    )
}
```

Add to `src/stats/mod.rs`: `pub mod addrs;` (no cfg — getifaddrs exists on Linux and macOS) and drop the now-unused `len` variable if clippy flags it (bind with `_len`).

- [ ] **Step 6: Verify**

Run: `cargo test` → PASS.
Run: `cargo fmt --check && cargo clippy -- -D warnings` → clean.
Run: `cargo run 2>&1 | head -1` → expect panic "macOS sysctl reader arrives in a later commit" is gone; program now blocks sampling (Ctrl-C exits; wire-up is Task 8). Skip the manual run if the loop hangs; `cargo build` clean is the gate here.

- [ ] **Step 7: Commit**

```bash
git add src/stats/macos.rs src/stats/addrs.rs src/stats/mod.rs
git commit -m "Add macOS sysctl reader and getifaddrs address lookup

NET_RT_IFLIST2 walk ported from the C fork: ENOMEM retry loop,
ifm_msglen-based stepping, RTM_IFINFO2 extraction, BSD counter
mapping. The walk itself is a pure function covered by a synthetic-
buffer unit test. Address lookup adds IPv4 plus global-then-link-
local IPv6 for the detail panel."
```

---

### Task 6: App state — keys, sorting, hide-idle, selection

**Files:**
- Create: `src/app.rs`
- Modify: `src/lib.rs` (add `pub mod app;`)

**Interfaces:**
- Consumes: `Interface` from `crate::stats` (Task 3).
- Produces:
  - `pub enum SortMode { Name, Total, Receive }` with `pub fn next(self) -> SortMode`
  - `pub struct App { pub bit_mode: bool, pub interval_ms: u64, pub selected: Option<String>, pub sort: SortMode, pub hide_idle: bool }`
  - `App::new() -> App`, `App::handle_key(&mut self, key: KeyEvent, visible: &[&Interface]) -> bool` (false = quit), `App::visible_interfaces<'a>(&self, interfaces: &'a [Interface]) -> Vec<&'a Interface>`
  - `KeyEvent`, `KeyCode`, `KeyEventKind`, `Modifiers` come from `ratatui::crossterm::event`

- [ ] **Step 1: Write failing tests** (in `src/app.rs`)

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::stats::{Interface, Statistics};
    use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
    use std::time::Duration;

    fn iface_at(name: &str, rx: u64, tx: u64) -> Interface {
        // Two samples 1s apart: counters go from half to full, so
        // receive_speed() == rx/2 and transmit_speed() == tx/2.
        let mut i = Interface::new(name);
        i.update(&Statistics {
            timestamp: Duration::from_secs(0),
            rx_bytes: rx / 2,
            tx_bytes: tx / 2,
            ..Default::default()
        });
        i.update(&Statistics {
            timestamp: Duration::from_secs(1),
            rx_bytes: rx,
            tx_bytes: tx,
            ..Default::default()
        });
        i
    }

    fn key(code: KeyCode, mods: KeyModifiers) -> KeyEvent {
        use ratatui::crossterm::event::KeyEventState;
        KeyEvent { code, modifiers: mods, kind: KeyEventKind::Press, state: KeyEventState::empty() }
    }

    #[test]
    fn quit_keys() {
        let mut app = App::new();
        assert!(!app.handle_key(key(KeyCode::Char('q'), KeyModifiers::NONE), &[]));
        assert!(!app.handle_key(
            key(KeyCode::Char('c'), KeyModifiers::CONTROL),
            &[]
        ));
    }

    #[test]
    fn interval_keys_clamp_at_100() {
        let mut app = App::new();
        app.interval_ms = 250;
        app.handle_key(key(KeyCode::Char('-'), KeyModifiers::NONE), &[]);
        assert_eq!(app.interval_ms, 150);
        app.handle_key(key(KeyCode::Char('-'), KeyModifiers::NONE), &[]);
        app.handle_key(key(KeyCode::Char('-'), KeyModifiers::NONE), &[]);
        assert_eq!(app.interval_ms, 100);
        app.handle_key(key(KeyCode::Char('+'), KeyModifiers::NONE), &[]);
        assert_eq!(app.interval_ms, 200);
    }

    #[test]
    fn toggles_flip() {
        let mut app = App::new();
        assert!(!app.bit_mode);
        app.handle_key(key(KeyCode::Char('b'), KeyModifiers::NONE), &[]);
        assert!(app.bit_mode);
        assert!(!app.hide_idle);
        app.handle_key(key(KeyCode::Char('i'), KeyModifiers::NONE), &[]);
        assert!(app.hide_idle);
        app.handle_key(key(KeyCode::Char('s'), KeyModifiers::NONE), &[]);
        assert!(matches!(app.sort, SortMode::Total));
        app.handle_key(key(KeyCode::Char('s'), KeyModifiers::NONE), &[]);
        assert!(matches!(app.sort, SortMode::Receive));
        app.handle_key(key(KeyCode::Char('s'), KeyModifiers::NONE), &[]);
        assert!(matches!(app.sort, SortMode::Name));
    }

    #[test]
    fn hide_idle_filters_zero_lifetime() {
        let app = App::new();
        let ifaces = vec![iface_at("lo", 0, 0), iface_at("en0", 1000, 2000)];
        let visible = app.visible_interfaces(&ifaces);
        assert_eq!(visible.len(), 2);
        let mut app2 = App::new();
        app2.hide_idle = true;
        let visible2 = app2.visible_interfaces(&ifaces);
        assert_eq!(visible2.len(), 1);
        assert_eq!(visible2[0].name(), "en0");
    }

    #[test]
    fn sorting_orders_descending_and_is_stable() {
        let ifaces = vec![
            iface_at("a", 100, 0),
            iface_at("b", 500, 0),
            iface_at("c", 500, 0),
        ];
        let mut app = App::new();
        app.sort = SortMode::Total;
        let v = app.visible_interfaces(&ifaces);
        assert_eq!(v.iter().map(|i| i.name()).collect::<Vec<_>>(), ["b", "c", "a"]);
        app.sort = SortMode::Receive;
        let v = app.visible_interfaces(&ifaces);
        assert_eq!(v.iter().map(|i| i.name()).collect::<Vec<_>>(), ["b", "c", "a"]);
    }

    #[test]
    fn selection_follows_name_and_clamps() {
        let ifaces = vec![
            iface_at("eth0", 1, 1),
            iface_at("eth1", 1, 1),
            iface_at("eth2", 1, 1),
        ];
        let mut app = App::new();
        let visible = app.visible_interfaces(&ifaces);
        app.handle_key(key(KeyCode::Down, KeyModifiers::NONE), &visible);
        assert_eq!(app.selected.as_deref(), Some("eth0"));
        app.handle_key(key(KeyCode::Down, KeyModifiers::NONE), &visible);
        assert_eq!(app.selected.as_deref(), Some("eth1"));
        app.handle_key(key(KeyCode::Up, KeyModifiers::NONE), &visible);
        assert_eq!(app.selected.as_deref(), Some("eth0"));
        app.handle_key(key(KeyCode::Up, KeyModifiers::NONE), &visible);
        assert_eq!(app.selected.as_deref(), Some("eth0"));
        app.handle_key(key(KeyCode::Down, KeyModifiers::NONE), &visible);
        app.handle_key(key(KeyCode::Down, KeyModifiers::NONE), &visible);
        app.handle_key(key(KeyCode::Down, KeyModifiers::NONE), &visible);
        assert_eq!(app.selected.as_deref(), Some("eth2"));
        // p/n aliases
        app.handle_key(key(KeyCode::Char('p'), KeyModifiers::NONE), &visible);
        assert_eq!(app.selected.as_deref(), Some("eth1"));
        app.handle_key(key(KeyCode::Char('n'), KeyModifiers::NONE), &visible);
        assert_eq!(app.selected.as_deref(), Some("eth2"));
    }
}
```

- [ ] **Step 2: Run to verify failure**

Run: `cargo test`
Expected: FAIL — `app` module not defined.

- [ ] **Step 3: Implement `src/app.rs`**

```rust
use crate::stats::Interface;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortMode {
    Name,
    Total,
    Receive,
}

impl SortMode {
    pub fn next(self) -> Self {
        match self {
            SortMode::Name => SortMode::Total,
            SortMode::Total => SortMode::Receive,
            SortMode::Receive => SortMode::Name,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            SortMode::Name => "Name",
            SortMode::Total => "Total",
            SortMode::Receive => "Receive",
        }
    }
}

/// Everything mutable the UI needs between ticks, plus key handling.
pub struct App {
    pub bit_mode: bool,
    pub interval_ms: u64,
    pub selected: Option<String>,
    pub sort: SortMode,
    pub hide_idle: bool,
}

impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}

impl App {
    pub fn new() -> Self {
        Self {
            bit_mode: false,
            interval_ms: 1000,
            selected: None,
            sort: SortMode::Name,
            hide_idle: false,
        }
    }

    /// Handle one key press. Returns false when the program should
    /// quit. `visible` is the current display-ordered interface list.
    pub fn handle_key(&mut self, key: KeyEvent, visible: &[&Interface]) -> bool {
        if key.kind != KeyEventKind::Press {
            return true;
        }
        match key.code {
            KeyCode::Char('q') => return false,
            KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                return false
            }
            KeyCode::Char('b') => self.bit_mode = !self.bit_mode,
            KeyCode::Char('+') => self.interval_ms += 100,
            KeyCode::Char('-') => self.interval_ms = self.interval_ms.saturating_sub(100).max(100),
            KeyCode::Char('s') => self.sort = self.sort.next(),
            KeyCode::Char('i') => self.hide_idle = !self.hide_idle,
            KeyCode::Up | KeyCode::Char('p') => self.move_selection(visible, -1),
            KeyCode::Down | KeyCode::Char('n') => self.move_selection(visible, 1),
            _ => {}
        }
        true
    }

    /// Interfaces to render: hide-idle filter, then sort order.
    pub fn visible_interfaces<'a>(&self, interfaces: &'a [Interface]) -> Vec<&'a Interface> {
        let mut visible: Vec<&Interface> = if self.hide_idle {
            interfaces.iter().filter(|i| i.lifetime_bytes() > 0).collect()
        } else {
            interfaces.iter().collect()
        };
        match self.sort {
            SortMode::Name => {} // first-seen order, like the C version
            SortMode::Total => {
                visible.sort_by(|a, b| b.total_speed().total_cmp(&a.total_speed()))
            }
            SortMode::Receive => {
                visible.sort_by(|a, b| b.receive_speed().total_cmp(&a.receive_speed()))
            }
        }
        visible
    }

    fn move_selection(&mut self, visible: &[&Interface], delta: isize) {
        if visible.is_empty() {
            self.selected = None;
            return;
        }
        let current = self
            .selected
            .as_ref()
            .and_then(|n| visible.iter().position(|i| i.name() == n))
            .map_or(0, |i| i as isize);
        let next = (current + delta).clamp(0, visible.len() as isize - 1) as usize;
        self.selected = Some(visible[next].name().to_string());
    }
}
```

- [ ] **Step 4: Run to verify pass**

Run: `cargo test` → PASS (6 new tests). `cargo fmt --check && cargo clippy -- -D warnings` → clean.

- [ ] **Step 5: Commit**

```bash
git add src/app.rs src/lib.rs
git commit -m "Add app state with key handling, sorting, hide-idle

App owns bit mode, interval, selection-by-name, sort mode, and the
idle filter, mirroring the C key set plus the s/i extras. Sorting
uses total_cmp so NaN can never panic the comparator."
```

---

### Task 7: UI rendering

**Files:**
- Create: `src/ui.rs`
- Modify: `src/lib.rs` (add `pub mod ui;`)

**Interfaces:**
- Consumes: `App`, `SortMode` (Task 6), `Reader`/`Interface` (Tasks 3–4), `format_bandwidth` (Task 2), `crate::stats::addrs` (Task 5).
- Produces: `pub fn draw(f: &mut ratatui::Frame, app: &App, reader: &crate::stats::Reader, visible: &[&crate::stats::Interface])`

- [ ] **Step 1: Implement `src/ui.rs`** (drawing code — verified by running the program in Task 8; no unit test because ratatui needs a real backend. Keep the module pure: no I/O, only widget construction.)

```rust
use crate::app::{App, SortMode};
use crate::format::format_bandwidth;
use crate::stats::{addrs, Interface, Reader};
use ratatui::layout::{Constraint, Layout};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Row, Table};
use ratatui::Frame;

const HEADINGS: [&str; 6] = [
    "Interface",
    " Receive",
    "Transmit",
    "   Total",
    "Receive Max",
    "Transmit Max",
];

/// One full redraw. Layout mirrors the C screen: title row, blank
/// row, interface table (10 rows), detail panel, filler, status row.
pub fn draw(f: &mut Frame, app: &App, reader: &Reader, visible: &[&Interface]) {
    let chunks = Layout::vertical([
        Constraint::Length(1),  // title
        Constraint::Length(1),  // blank
        Constraint::Length(10), // interface table
        Constraint::Length(10), // detail panel
        Constraint::Min(0),     // filler
        Constraint::Length(1),  // status bar
    ])
    .split(f.area());

    draw_title(f, chunks[0]);
    draw_table(f, app, visible, chunks[2]);
    draw_detail(f, app, reader, visible, chunks[3]);
    draw_status(f, app, chunks[5]);
}

fn draw_title(f: &mut Frame, area: ratatui::layout::Rect) {
    let style = Style::new()
        .fg(Color::White)
        .bg(Color::Blue)
        .add_modifier(Modifier::BOLD);
    f.render_widget(Paragraph::new("Color Bandwidth Meter").style(style), area);
}

fn draw_table(f: &mut Frame, app: &App, visible: &[&Interface], area: ratatui::layout::Rect) {
    let heading_style = Style::new()
        .fg(Color::Red)
        .add_modifier(Modifier::BOLD);
    let total_style = Style::new()
        .fg(Color::Cyan)
        .add_modifier(Modifier::BOLD);

    let mut rows: Vec<Row> = vec![Row::new(HEADINGS).style(heading_style)];

    // Grand-total row first (not selectable).
    let (mut rx, mut tx) = (0.0f64, 0.0f64);
    for iface in visible {
        rx += iface.receive_speed();
        tx += iface.transmit_speed();
    }
    rows.push(
        Row::new([
            "Total".to_string(),
            format_bandwidth(rx, app.bit_mode),
            format_bandwidth(tx, app.bit_mode),
            format_bandwidth(rx + tx, app.bit_mode),
            String::new(),
            String::new(),
        ])
        .style(total_style),
    );

    for iface in visible {
        let selected = match &app.selected {
            Some(name) => name == iface.name(),
            None => false,
        };
        let style = if selected {
            Style::new().add_modifier(Modifier::BOLD)
        } else {
            Style::new()
        };
        rows.push(
            Row::new([
                iface.name().to_string(),
                format_bandwidth(iface.receive_speed(), app.bit_mode),
                format_bandwidth(iface.transmit_speed(), app.bit_mode),
                format_bandwidth(iface.total_speed(), app.bit_mode),
                format_bandwidth(iface.receive_max(), app.bit_mode),
                format_bandwidth(iface.transmit_max(), app.bit_mode),
            ])
            .style(style),
        );
    }

    let widths = [
        Constraint::Min(12),
        Constraint::Length(12),
        Constraint::Length(12),
        Constraint::Length(12),
        Constraint::Length(12),
        Constraint::Length(12),
    ];
    let table = Table::new(rows, widths).column_spacing(1);
    f.render_widget(table, area);
}

fn draw_detail(
    f: &mut Frame,
    app: &App,
    reader: &Reader,
    visible: &[&Interface],
    area: ratatui::layout::Rect,
) {
    let heading = Style::new()
        .fg(Color::Red)
        .add_modifier(Modifier::BOLD);

    // Selection falls back to the first visible interface, matching
    // the C default of active row 1.
    let selected_name = app
        .selected
        .as_deref()
        .and_then(|n| visible.iter().find(|i| i.name() == n).map(|i| i.name()))
        .or_else(|| visible.first().map(|i| i.name()))
        .unwrap_or("");
    // Look up in the full reader: selection can outlive filtering.
    let iface = reader
        .interfaces()
        .iter()
        .find(|i| i.name() == selected_name);

    let mut lines: Vec<Line> = vec![Line::from(vec![
        Span::styled("Interface  ", heading),
        Span::raw(selected_name.to_string()),
    ])];
    match iface {
        Some(i) => {
            let v4 = addrs::ipv4_address(i.name()).unwrap_or_else(|| "N/A".into());
            let v6 = addrs::ipv6_address(i.name());
            lines.push(Line::from(vec![
                Span::styled("Address    ", heading),
                Span::raw(v4),
            ]));
            if let Some(v6) = v6 {
                lines.push(Line::from(Span::raw(format!("           {v6}"))));
            }
        }
        None => lines.push(Line::from(vec![
            Span::styled("Address    ", heading),
            Span::raw("N/A".to_string()),
        ])),
    }
    f.render_widget(Paragraph::new(lines), area);
}

fn draw_status(f: &mut Frame, app: &App, area: ratatui::layout::Rect) {
    let style = Style::new()
        .fg(Color::White)
        .bg(Color::Blue)
        .add_modifier(Modifier::BOLD);
    let text = format!(
        "Up/down | q Quit | b Bits/Bytes | +- Update interval ({}ms) | s Sort ({}) | i Idle {}",
        app.interval_ms,
        app.sort.label(),
        if app.hide_idle { "off" } else { "on" },
    );
    f.render_widget(Paragraph::new(text).style(style), area);
}
```

`SortMode::label` already exists from Task 6.

- [ ] **Step 2: Verify compile and lints**

Run: `cargo fmt --check && cargo clippy -- -D warnings && cargo test` → clean (compile gate; visual gate is Task 8).

- [ ] **Step 3: Commit**

```bash
git add src/ui.rs src/lib.rs
git commit -m "Add ratatui rendering matching the cbm screen

Title bar, six-column interface table with header/total/selected
styling, detail panel with IPv4+IPv6, status bar with live interval
and sort labels. Colors follow the C pairs: white-on-blue bars,
red-bold headings."
```

---

### Task 8: Main loop and terminal lifecycle

**Files:**
- Modify: `src/main.rs`

**Interfaces:**
- Consumes: everything above.
- Produces: the runnable `cbm-rs` binary.

- [ ] **Step 1: Write `src/main.rs`**

```rust
use std::io::{self, Stdout};
use std::time::Duration;

use cbm_rs::app::App;
use cbm_rs::stats::Reader;
use cbm_rs::ui;
use clap::Parser;
use ratatui::crossterm::event::{self, Event, KeyEventKind};
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;

/// Display the current traffic on all network devices
#[derive(Parser)]
#[command(name = "cbm-rs", version, about)]
struct Cli;

type Tui = Terminal<CrosstermBackend<Stdout>>;

fn main() -> std::process::ExitCode {
    Cli::parse();
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("cbm-rs: {err}");
            std::process::ExitCode::FAILURE
        }
    }
}

fn run() -> io::Result<()> {
    let mut terminal = setup_terminal()?;
    let result = app_loop(&mut terminal);
    restore_terminal(&mut terminal)?;
    result
}

fn setup_terminal() -> io::Result<Tui> {
    let mut stdout = io::stdout();
    ratatui::crossterm::terminal::enable_raw_mode()?;
    ratatui::crossterm::execute!(
        stdout,
        ratatui::crossterm::terminal::EnterAlternateScreen
    )?;
    Terminal::new(CrosstermBackend::new(stdout))
}

/// Restore cooked mode and the primary screen. Called on every exit
/// path so a crash never leaves the terminal broken.
fn restore_terminal(terminal: &mut Tui) -> io::Result<()> {
    ratatui::crossterm::terminal::disable_raw_mode()?;
    ratatui::crossterm::execute!(
        terminal.backend_mut(),
        ratatui::crossterm::terminal::LeaveAlternateScreen
    )?;
    terminal.show_cursor()
}

fn app_loop(terminal: &mut Tui) -> io::Result<()> {
    let mut app = App::new();
    let mut reader = Reader::new();

    loop {
        // Wait for a key press for at most one update interval, then
        // sample and redraw — same tick semantics as cbm's
        // timeout(interval) + getch() loop.
        if event::poll(Duration::from_millis(app.interval_ms))? {
            if let Event::Key(key) = event::read()? {
                if key.kind == KeyEventKind::Press {
                    // Selection moves within the visible list.
                    let visible = app.visible_interfaces(reader.interfaces());
                    if !app.handle_key(key, &visible) {
                        return Ok(());
                    }
                }
            }
        }

        reader.update()?;
        let visible = app.visible_interfaces(reader.interfaces());
        terminal.draw(|f| ui::draw(f, &app, &reader, &visible))?;
    }
}
```

- [ ] **Step 2: Verify manually on macOS**

Run: `cargo run` (in a real terminal, not piped).
Expected: title bar "Color Bandwidth Meter", table with `lo0`/`en0`/etc. showing live speeds, detail panel with addresses, status bar. Then check keys:
- `b` flips all values ×8 (bits)
- `+`/`-` changes the interval shown in the status bar (min 100ms)
- Up/Down/`p`/`n` move the bold row and update the detail panel
- `s` reorders by Total, then Receive, then Name
- `i` hides never-used interfaces (e.g. `awdl0`/`utun` with zero counters on a quiet machine)
- `q` and Ctrl-C exit cleanly with the terminal restored (prompt not garbled; `reset` not needed)

- [ ] **Step 3: Verify suite and lints**

Run: `cargo fmt --check && cargo clippy -- -D warnings && cargo test` → clean.

- [ ] **Step 4: Commit**

```bash
git add src/main.rs
git commit -m "Wire the poll/sample/redraw main loop

Terminal setup/teardown on every exit path, crossterm poll with the
user interval as the tick, stats update + full redraw per tick.
Ctrl-C arrives as a key event under raw mode and quits like SIGINT
did in the C version."
```

---

### Task 9: README and CI

**Files:**
- Create: `README.md`, `.github/workflows/ci.yml`

**Interfaces:**
- Consumes: finished binary from Task 8.
- Produces: docs and CI matching the C fork's practice.

- [ ] **Step 1: Write `README.md`**

```markdown
# cbm-rs

Rust clone of CBM (Color Bandwidth Meter): display in real time the
network traffic speed of every interface, in a terminal UI.

Upstream C project: https://github.com/resurrecting-open-source-projects/cbm

## Build

    $ cargo build --release
    $ ./target/release/cbm-rs

## Platforms

Linux (reads `/proc/net/dev`) and macOS (per-interface counters via
the `sysctl(3)` `NET_RT_IFLIST2` interface, addresses via
`getifaddrs(3)`). Note: the macOS kernel reports byte counters to
non-system programs in 1 KiB steps, wrapped at 4 GiB; cbm-rs copes
with the wrap, but idle or very low traffic can read as zero between
steps.

## Keys

* Up/Down or p/n: select an interface to show details about
* q: quit
* b: switch between bits per second and bytes per second
* + and -: change the update interval by 100ms (minimum 100ms)
* s: cycle sort order (name, total, receive)
* i: toggle hiding idle interfaces (never carried traffic)

## License

GPL-2.0, like the original. CBM was originally developed by Aaron
Isotton; this clone borrows its behavior and platform notes, not its
code.
```

- [ ] **Step 2: Write `.github/workflows/ci.yml`**

```yaml
name: CI

on:
  push:
    branches: [master]
  pull_request:

jobs:
  build:
    strategy:
      matrix:
        os: [ubuntu-latest, macos-latest]
    runs-on: ${{ matrix.os }}
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable
        with:
          components: rustfmt, clippy
      - run: cargo fmt --check
      - run: cargo clippy -- -D warnings
      - run: cargo test
      - run: cargo build --release
```

- [ ] **Step 3: Verify**

Run: `cargo fmt --check && cargo clippy -- -D warnings && cargo test && cargo build --release` → clean.

- [ ] **Step 4: Commit**

```bash
git add README.md .github/workflows/ci.yml
git commit -m "Add README and two-platform CI

Build/run instructions, key reference including the sort and idle
extras, macOS counter quirks carried over from the C fork, and a
Linux+macOS matrix running fmt, clippy, tests, and a release build."
```

---

## Self-Review

- Spec coverage: stats engine (Tasks 3–4), Linux reader (4), macOS reader + addresses (5), formatting (2), app/keys/extras (6), UI layout incl. total row and IPv6 (7), loop/error handling (8), tests/CI/docs (9 + per-task). C-UB prefix fix called out in Task 2. Selection-by-name across reorders: Task 6 tests. Hide-idle deterministic rule: Task 6 test. Nothing unassigned.
- Placeholders: Task 5's stub is replaced within the same task; no TBD/TODO steps.
- Type consistency: `format_bandwidth(f64, bool) -> String`, `parse_proc_net_dev(&str, Duration) -> Vec<Sample>`, `Reader::apply(&[Sample])`, `App::handle_key(KeyEvent, &[&Interface]) -> bool`, `ui::draw(&mut Frame, &App, &Reader, &[&Interface])` — checked across all consumer tasks.
