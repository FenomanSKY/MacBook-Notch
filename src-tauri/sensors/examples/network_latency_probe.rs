use glass_sensors::NetworkMonitor;
use std::time::{Duration, Instant};
fn main() {
    let mut m = NetworkMonitor::new();
    for _ in 0..14 {
        let t = Instant::now();
        let s = m.sample().unwrap();
        println!(
            "{:.2} ms {:?} {} {}",
            t.elapsed().as_secs_f64() * 1000.0,
            s.kind,
            s.down_bps,
            s.up_bps
        );
        std::thread::sleep(Duration::from_secs(1));
    }
}
