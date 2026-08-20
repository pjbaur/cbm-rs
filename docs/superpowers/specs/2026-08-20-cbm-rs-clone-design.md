# cbm-rs Design

Date: 2026-08-20
Status: approved design, pre-implementation

## Goal

cbm-rs is a faithful Rust clone of CBM (Color Bandwidth Meter,
`/Users/paulbaur/projects/cbm`): a terminal program that displays live
receive/transmit traffic speeds per network interface. Primary goals are
parity with the C version's behavior plus four small extras (sorting,
hide-idle, a grand-total row, IPv6 addresses). It is both a usable tool
and a Rust learning project; idiomatic Rust is preferred where it does
not change observable behavior.

## Non-goals

- Windows support.
- Async runtime (single synchronous loop suffices).
- Drop-in binary compatibility beyond CLI flags and visual output.
- Library crate split (module boundaries inside one crate instead).

## Project layout

Fresh git repository at `/Users/paulbaur/projects/cbm-rs`. Binary name
`cbm-rs`. License GPL-2.0 (matching upstream cbm lineage). Rust stable,
edition 2021.

```
cbm-rs/
  Cargo.toml
  src/
    main.rs        # clap args, terminal setup/teardown, run loop
    app.rs         # App state + key handling
    stats/mod.rs   # Sample, Statistics, Interface, Reader
    stats/linux.rs # /proc/net/dev reader
    stats/macos.rs # NET_RT_IFLIST2 sysctl reader
    format.rs      # bandwidth formatting
    ui.rs          # ratatui drawing
  tests/           # integration tests
  .github/workflows/ci.yml
```

Dependencies: `ratatui`, `crossterm`, `clap` (derive), `libc`. No
async crates.

## Stats engine (port of src/statistics.cpp)

Types:

- `Statistics`: `timestamp: SystemTime`-derived instant plus u64
  rx/tx counters (bytes, packets, errs, drop, fifo, frame,
  compressed, multicast). All samples from one platform read share a
  single timestamp.
- `Sample { name: String, statistics: Statistics }`.
- `Interface`: per-interface state — name, last two `Statistics`,
  receive/transmit speeds, receive/transmit maxima, warmup count.
- `Reader`: owns interfaces, produces samples via platform readers.

Behavior (identical to C):

1. First sample for an interface: store baseline, speeds stay zero.
2. Subsequent samples: speed = (current bytes - previous bytes) /
   dt, dt from the two timestamps.
3. Counter reset or wrap (current rx or tx < previous) or dt <= 0:
   report zero speeds, keep the new sample as baseline, leave maxima
   untouched. This covers the macOS 4 GiB counter wrap.
4. Warmup: maxima are only updated after 8 updates of an interface,
   avoiding false initial peaks.
5. `Reader::apply_samples`: clear updated flags, find-or-append each
   sample by name, update, then remove interfaces that were not seen
   this round. Interfaces render in first-seen order.

Platform readers:

- Linux: read `/proc/net/dev`; per line containing `:`, name is text
  before the colon (leading whitespace trimmed), then 16 counters
  parsed from whitespace-separated fields (rx bytes..multicast, tx
  bytes..multicast). Malformed lines are skipped. For tests and
  determinism, parsing is timestamp-agnostic:
  `Reader::apply(samples_with_timestamp)` is the core entry point,
  and the production Linux path is `read_proc_net_dev()` (string) +
  current-time stamp + apply.
- macOS: `sysctl(CTL_NET, PF_ROUTE, 0, 0, NET_RT_IFLIST2, 0)`; size
  query then buffer read, retry with grown buffer on ENOMEM (max 16
  attempts); walk messages by `ifm_msglen`; take `RTM_IFINFO2`
  (`if_msghdr2`); name via `if_indextoname`; map `ifi_*` counters
  (rx drop from `ifi_iqdrops`, tx drop from `ifm_snd_drops`); fields
  with no BSD counterpart (fifo, frame, compressed) stay zero.
  Known kernel quirk carried over from the C port notes: counters
  advance in 1 KiB steps and wrap at 4 GiB for non-platform
  binaries; case 3 above handles the wrap.

Interface addresses for the detail panel come from `getifaddrs(3)`
on both platforms: first IPv4 address, and for IPv6 the first
global-scope address (fall back to link-local), "N/A" when absent.

## Formatting (port of formatBandwidth)

- Bits mode multiplies by 8 and uses `b/s`; bytes mode uses `B/s`.
- Value divided by 1000 repeatedly while > 1000, prefix from
  "" k M G T P E Z Y.
- Output: width-8, fixed 2 decimals, then space, prefix, unit.

## App state and keys

State: bit mode (default off), update interval ms (default 1000),
selected interface (tracked by name), sort mode, hide-idle flag.

Event loop: `crossterm::event::poll(Duration::from_millis(interval))`
— wait for a key up to the interval — then handle any key, sample
stats, redraw. Tick semantics match the C `timeout(interval)` +
`getch()` loop.

Keys:

| Key | Action |
| --- | --- |
| b | toggle bits/bytes |
| q | quit |
| + | interval += 100 ms |
| - | interval -= 100 ms (floored at 100) |
| Up / p | select previous interface |
| Down / n | select next interface |
| s | cycle sort: Name, Total, Receive |
| i | toggle hide-idle |

Selection moves over the visible interface list only, bounded at the
first and last interface (not the header row).

## UI (ratatui)

Layout mirrors the C screen:

- Title bar, top row, full width: "Color Bandwidth Meter" — white on
  blue, bold.
- Interface table at row 2, inset 2 columns, width = terminal width
  minus 4: columns Interface | Receive | Transmit | Total | Receive
  Max | Transmit Max. Header styled red bold. Selected row bold.
- Grand-total row (extra): first data row of the table; sums the
  speeds of every visible interface; distinct style; never selected.
- Detail panel below the table: rows "Interface" (name) and
  "Address" (IPv4 line, IPv6 line).
- Status bar, bottom row, full width: "Up/down | q Quit | b
  Bits/Bytes | +- Update interval (Nms) | s Sort | i Idle".

## Extras semantics

- **Sorting**: `s` cycles Name (first-seen order, the C default),
  Total descending (receive+transmit), Receive descending. Stable
  within equal keys. Selection follows the interface by name across
  reorders.
- **Hide idle**: `i` toggles. An interface is idle when its lifetime
  byte counters are both zero (rx_bytes == 0 && tx_bytes == 0).
  Deterministic: no flicker from momentary zero speed. The grand
  total sums only visible interfaces.
- **Total row**: sum of visible interfaces' receive, transmit, and
  total speeds; max columns show blank (maxima are per-interface
  concepts).
- **IPv6**: shown in the detail panel alongside IPv4, as described
  under platform readers.

## Error handling

- Terminal state is restored on every exit path (RAII guard around
  the ratatui/crossterm terminal).
- Any stats read failure (missing `/proc/net/dev`, sysctl error)
  restores the terminal, prints `cbm-rs: <message>` to stderr, and
  exits 1 — same behavior as the C version.
- Panics also restore the terminal via the same guard.

## Testing

- Unit tests in `stats`: port of `src/tests/test-statistics.cpp`
  (parser fixtures, speed math, warmup of 8, counter reset/wrap,
  interface add/remove), plus sort logic and hide-idle predicate.
- Unit tests in `format`: prefix boundaries (999.99 vs 1000), bits
  mode, output width.
- Integration test: feed synthetic `/proc/net/dev` snapshots with
  controlled timestamps through `Reader::apply`; verify speeds and
  maxima across iterations.
- CI (GitHub Actions): ubuntu-latest and macos-latest jobs running
  `cargo fmt --check`, `cargo clippy --D warnings`, `cargo test`,
  `cargo build --release`.
- Manual verification before completion: run on macOS, confirm live
  interfaces render, all keys work.

## Documentation

README: build instructions (`cargo build --release`), key reference
including `s` and `i`, platform notes (macOS counter quirks carried
over from the C fork), GPL-2.0 license text, credit to CBM's authors
and the resurrecting-open-source-projects fork.
