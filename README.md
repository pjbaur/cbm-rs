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
* `+` and `-`: change the update interval by 100ms (minimum 100ms)
* s: cycle sort order (name, total, receive)
* i: toggle hiding idle interfaces — ones whose lifetime byte counters
  are zero, i.e. they have never carried traffic since boot. On a
  machine that has been up for a while this typically hides nothing;
  it is most useful on systems with genuinely unused interfaces.

## License

GPL-2.0, like the original. CBM was originally developed by Aaron
Isotton; this clone borrows its behavior and platform notes, not its
code.
