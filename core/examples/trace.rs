//! Traces the route to an address for a few seconds and prints the table: a check of the
//! trace engine without the window. `cargo run --example trace -- 1.1.1.1 [seconds]`

use hopwho_core::dns::Resolver;
use hopwho_core::trace::Trace;
use std::time::Duration;

fn main() {
    let mut args = std::env::args().skip(1);
    let target = args
        .next()
        .and_then(|a| a.parse().ok())
        .expect("an IP address");
    let seconds = args.next().and_then(|a| a.parse().ok()).unwrap_or(6);
    let trace = Trace::start(target, Resolver::System, || {}).expect("the trace starts");
    std::thread::sleep(Duration::from_secs(seconds));
    print!("{}", hopwho_core::trace::text(&trace.hops()));
    println!("target reached: {}", trace.reached());
}
