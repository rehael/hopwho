//! The work behind the window. The report on the target, the route to it and the report on
//! a single hop are each gathered on a thread of their own; the window reads what is there
//! and is asked to repaint when more arrives.

use eframe::egui;
use hopwho_core::dns::{self, RecordType, Resolver};
use hopwho_core::report::Section;
use hopwho_core::trace::{Hop, Trace};
use hopwho_core::{Report, Target, gather};
use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;

/// A finished report with its rows laid out.
pub struct Found {
    pub report: Report,
    pub sections: Vec<Section>,
}

impl Found {
    fn of(target: &Target, resolver: &Resolver) -> Arc<Self> {
        let report = gather(target, resolver);
        let sections = report.sections();
        Arc::new(Self { report, sections })
    }
}

#[derive(Default)]
enum Route {
    #[default]
    None,
    /// The target's address is looked up.
    Resolving,
    Running(Trace, IpAddr),
    Failed(String),
}

#[derive(Default)]
struct State {
    /// Counts the lookups: what an older one still finds is dropped.
    run: u64,
    target: Option<Target>,
    resolver: Option<Resolver>,
    problem: Option<String>,
    report: Option<Arc<Found>>,
    route: Route,
    /// Reports on hops, by address; `None` while one is gathered.
    hops: HashMap<IpAddr, Option<Arc<Found>>>,
}

/// What the window shows of the lookup right now.
#[derive(Default)]
pub struct View {
    pub target: Option<Target>,
    /// Why the input is no target.
    pub problem: Option<String>,
    /// The report on the target; `None` while it is gathered.
    pub report: Option<Arc<Found>>,
    pub route: RouteView,
}

#[derive(Default)]
pub struct RouteView {
    pub to: Option<IpAddr>,
    pub hops: Vec<Hop>,
    pub reached: bool,
    pub paused: bool,
    /// The target's address is still looked up.
    pub resolving: bool,
    pub problem: Option<String>,
}

/// The report on one hop.
pub enum Detail {
    /// Nobody asked for it.
    None,
    Gathering,
    Found(Arc<Found>),
}

pub struct Lookup {
    state: Arc<Mutex<State>>,
    ctx: egui::Context,
}

fn lock(state: &Mutex<State>) -> MutexGuard<'_, State> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Lookup {
    pub fn new(ctx: egui::Context) -> Self {
        Self {
            state: Arc::default(),
            ctx,
        }
    }

    /// Starts over with `input`. The running trace stops.
    pub fn start(&self, input: &str, resolver: Resolver) {
        let mut state = lock(&self.state);
        let run = state.run + 1;
        *state = State {
            run,
            resolver: Some(resolver.clone()),
            ..State::default()
        };
        let target = match Target::parse(input) {
            Ok(target) => target,
            Err(problem) => {
                state.problem = Some(problem);
                return;
            }
        };
        state.target = Some(target.clone());
        state.route = Route::Resolving;
        drop(state);

        let (shared, ctx) = (self.state.clone(), self.ctx.clone());
        let (to, with) = (target.clone(), resolver.clone());
        thread::spawn(move || {
            let found = Found::of(&to, &with);
            let mut state = lock(&shared);
            if state.run == run {
                state.report = Some(found);
            }
            drop(state);
            ctx.request_repaint();
        });

        let (shared, ctx) = (self.state.clone(), self.ctx.clone());
        thread::spawn(move || {
            let address = match &target {
                Target::Ip(ip) => Some(*ip),
                Target::Host(host) => address(&resolver, host),
            };
            let route = match address {
                None => Route::Failed("The name has no address to trace.".into()),
                Some(ip) => {
                    let ctx = ctx.clone();
                    match Trace::start(ip, resolver, move || ctx.request_repaint()) {
                        Ok(trace) => Route::Running(trace, ip),
                        Err(problem) => Route::Failed(problem),
                    }
                }
            };
            let mut state = lock(&shared);
            // Dropped otherwise, which stops a trace that nobody watches.
            if state.run == run {
                state.route = route;
            }
            drop(state);
            ctx.request_repaint();
        });
    }

    pub fn view(&self) -> View {
        let state = lock(&self.state);
        let route = match &state.route {
            Route::None => RouteView::default(),
            Route::Resolving => RouteView {
                resolving: true,
                ..RouteView::default()
            },
            Route::Running(trace, to) => RouteView {
                to: Some(*to),
                hops: trace.hops(),
                reached: trace.reached(),
                paused: trace.paused(),
                ..RouteView::default()
            },
            Route::Failed(problem) => RouteView {
                problem: Some(problem.clone()),
                ..RouteView::default()
            },
        };
        View {
            target: state.target.clone(),
            problem: state.problem.clone(),
            report: state.report.clone(),
            route,
        }
    }

    /// Holds the trace or lets it go on.
    pub fn pause(&self, paused: bool) {
        if let Route::Running(trace, _) = &lock(&self.state).route {
            trace.pause(paused);
        }
    }

    pub fn detail(&self, ip: IpAddr) -> Detail {
        match lock(&self.state).hops.get(&ip) {
            None => Detail::None,
            Some(None) => Detail::Gathering,
            Some(Some(found)) => Detail::Found(found.clone()),
        }
    }

    /// Gathers the report on the hop `ip`, once.
    pub fn ask(&self, ip: IpAddr) {
        let mut state = lock(&self.state);
        if state.hops.contains_key(&ip) {
            return;
        }
        state.hops.insert(ip, None);
        let run = state.run;
        let resolver = state.resolver.clone().unwrap_or(Resolver::System);
        drop(state);
        let (shared, ctx) = (self.state.clone(), self.ctx.clone());
        thread::spawn(move || {
            let found = Found::of(&Target::Ip(ip), &resolver);
            let mut state = lock(&shared);
            if state.run == run {
                state.hops.insert(ip, Some(found));
            }
            drop(state);
            ctx.request_repaint();
        });
    }
}

/// The address the route is traced to: the first IPv4 address of the name, else the first
/// IPv6 one.
fn address(resolver: &Resolver, host: &str) -> Option<IpAddr> {
    [RecordType::A, RecordType::AAAA]
        .into_iter()
        .find_map(|kind| {
            dns::query(resolver, host, kind)
                .records()
                .into_iter()
                .filter(|record| record.kind == kind.to_string())
                .find_map(|record| record.value.parse().ok())
        })
}
