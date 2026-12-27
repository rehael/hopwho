//! A continuous route trace: every hop on the way to the target is pinged once a second, and
//! the loss and the round-trip times add up, as in WinMTR.

mod probe;
mod table;

pub use table::{markdown, text};

use crate::asn::{self, Origin};
use crate::dns::{self, Resolver};
use std::net::IpAddr;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

/// The longest route that is traced.
pub const MAX_HOPS: u8 = 30;
const INTERVAL: Duration = Duration::from_secs(1);
const TIMEOUT: Duration = Duration::from_secs(1);
/// How often a held trace looks whether it may go on.
const PAUSE: Duration = Duration::from_millis(100);

/// One step of the route.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hop {
    /// Distance from this machine, from 1.
    pub ttl: u8,
    /// Who answered last at this distance; `None` while nobody has.
    pub addr: Option<IpAddr>,
    /// Reverse name of `addr`: `None` while it is looked up, empty when it has none.
    pub name: Option<String>,
    /// The network that announces `addr`.
    pub origin: Option<Origin>,
    /// Probes that are answered or timed out.
    pub sent: u32,
    pub received: u32,
    /// Round-trip times in milliseconds; `last` is `None` after a lost probe.
    pub last: Option<f32>,
    pub best: f32,
    pub worst: f32,
    total: f64,
}

impl Hop {
    /// Share of lost probes, in percent.
    pub fn loss(&self) -> f32 {
        if self.sent == 0 {
            return 0.0;
        }
        100.0 * (self.sent - self.received) as f32 / self.sent as f32
    }

    pub fn average(&self) -> Option<f32> {
        (self.received > 0).then(|| (self.total / f64::from(self.received)) as f32)
    }
}

/// What a probe came back with.
// Only the Windows prober exists so far; elsewhere every probe counts as lost.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) enum Reply {
    /// A router on the way said the probe ran out of hops.
    Hop(IpAddr),
    /// The target itself answered.
    Target(IpAddr),
    Lost,
}

struct Shared {
    hops: Mutex<Vec<Hop>>,
    /// The distance of the target once it has answered; probes beyond it stop.
    end: AtomicU8,
    stop: AtomicBool,
    paused: AtomicBool,
    resolver: Resolver,
    changed: Box<dyn Fn() + Send + Sync>,
}

/// A running trace. It stops when this is dropped.
pub struct Trace {
    shared: Arc<Shared>,
}

impl Trace {
    /// Starts tracing the route to `target`. `changed` is called from the probe threads
    /// whenever there is something new to show.
    pub fn start(
        target: IpAddr,
        resolver: Resolver,
        changed: impl Fn() + Send + Sync + 'static,
    ) -> Result<Self, String> {
        probe::supported(target)?;
        let hops = (1..=MAX_HOPS)
            .map(|ttl| Hop {
                ttl,
                ..Hop::default()
            })
            .collect();
        let shared = Arc::new(Shared {
            hops: Mutex::new(hops),
            end: AtomicU8::new(MAX_HOPS),
            stop: AtomicBool::new(false),
            paused: AtomicBool::new(false),
            resolver,
            changed: Box::new(changed),
        });
        for ttl in 1..=MAX_HOPS {
            let shared = shared.clone();
            thread::spawn(move || run(&shared, target, ttl));
        }
        Ok(Self { shared })
    }

    /// The route so far: up to the target, or one step past the last hop that answered.
    pub fn hops(&self) -> Vec<Hop> {
        let hops = self
            .shared
            .hops
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let end = usize::from(self.shared.end.load(Ordering::Relaxed));
        let answered = hops
            .iter()
            .rposition(|h| h.addr.is_some())
            .map_or(0, |i| i + 1);
        hops[..end.min(answered + 1).min(hops.len())].to_vec()
    }

    /// Holds the probes back, or lets them go on; the figures stay.
    pub fn pause(&self, paused: bool) {
        self.shared.paused.store(paused, Ordering::Relaxed);
    }

    pub fn paused(&self) -> bool {
        self.shared.paused.load(Ordering::Relaxed)
    }

    /// Whether the target has answered.
    pub fn reached(&self) -> bool {
        let hops = self
            .shared
            .hops
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let end = usize::from(self.shared.end.load(Ordering::Relaxed));
        end < usize::from(MAX_HOPS) || hops.last().is_some_and(|h| h.received > 0)
    }
}

impl Drop for Trace {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
    }
}

/// Probes one distance until the trace stops or the target turns out to be nearer.
fn run(shared: &Arc<Shared>, target: IpAddr, ttl: u8) {
    let Ok(mut prober) = probe::Prober::new(target) else {
        return;
    };
    let live = || !shared.stop.load(Ordering::Relaxed) && ttl <= shared.end.load(Ordering::Relaxed);
    while live() {
        if shared.paused.load(Ordering::Relaxed) {
            thread::sleep(PAUSE);
            continue;
        }
        let started = Instant::now();
        let reply = prober.send(ttl, TIMEOUT);
        let elapsed = started.elapsed();
        if !live() {
            return;
        }
        if let Reply::Target(_) = reply {
            shared.end.fetch_min(ttl, Ordering::Relaxed);
        }
        let new = record(shared, ttl, &reply, elapsed);
        (shared.changed)();
        if let Some(addr) = new {
            let shared = shared.clone();
            thread::spawn(move || describe(&shared, ttl, addr));
        }
        thread::sleep(INTERVAL.saturating_sub(elapsed));
    }
}

/// Adds one probe to the hop. Returns the address when it is new at this distance.
fn record(shared: &Shared, ttl: u8, reply: &Reply, elapsed: Duration) -> Option<IpAddr> {
    let mut hops = shared.hops.lock().unwrap_or_else(PoisonError::into_inner);
    let hop = &mut hops[usize::from(ttl) - 1];
    hop.sent += 1;
    let (Reply::Hop(addr) | Reply::Target(addr)) = reply else {
        hop.last = None;
        return None;
    };
    let ms = elapsed.as_secs_f32() * 1000.0;
    hop.best = if hop.received == 0 {
        ms
    } else {
        hop.best.min(ms)
    };
    hop.worst = hop.worst.max(ms);
    hop.total += f64::from(ms);
    hop.received += 1;
    hop.last = Some(ms);
    if hop.addr == Some(*addr) {
        return None;
    }
    // Another router took over at this distance: its name is looked up anew.
    hop.addr = Some(*addr);
    hop.name = None;
    hop.origin = None;
    Some(*addr)
}

/// Looks up the reverse name and the origin network of a hop.
fn describe(shared: &Shared, ttl: u8, addr: IpAddr) {
    let public = crate::special::range(addr).is_none();
    let name = dns::reverse(&shared.resolver, addr).into_iter().next();
    let origin = public
        .then(|| asn::origin(&shared.resolver, addr))
        .flatten();
    let mut hops = shared.hops.lock().unwrap_or_else(PoisonError::into_inner);
    let hop = &mut hops[usize::from(ttl) - 1];
    if hop.addr == Some(addr) {
        hop.name = Some(name.unwrap_or_default());
        hop.origin = origin;
    }
    drop(hops);
    (shared.changed)();
}
