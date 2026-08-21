use cbm_rs::stats::{self, Reader};
use std::time::Duration;

const SNAP_A: &str = "  eth0: 1000 10 0 0 0 0 0 0  2000 20 0 0 0 0 0 0\n";
const SNAP_B: &str = "  eth0: 3000 30 0 0 0 0 0 0  5000 50 0 0 0 0 0 0\n";

#[test]
fn speeds_converge_across_snapshots() {
    let mut reader = Reader::new();
    reader.apply(&stats::linux::parse_proc_net_dev(
        SNAP_A,
        Duration::from_secs(0),
    ));
    reader.apply(&stats::linux::parse_proc_net_dev(
        SNAP_B,
        Duration::from_secs(2),
    ));
    let eth0 = &reader.interfaces()[0];
    assert!((eth0.receive_speed() - 1000.0).abs() < 1e-9);
    assert!((eth0.transmit_speed() - 1500.0).abs() < 1e-9);
    assert_eq!(eth0.lifetime_bytes(), 8000);
}
