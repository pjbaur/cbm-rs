use clap::Parser;

mod format;
mod stats;

/// Display the current traffic on all network devices
#[derive(Parser)]
#[command(name = "cbm-rs", version, about)]
struct Cli;

fn main() {
    Cli::parse();
}
