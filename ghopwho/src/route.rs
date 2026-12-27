//! The route to the target as a table that keeps counting, as WinMTR shows it. A click on a
//! hop asks for the report on that hop.

use crate::lookup::RouteView;
use crate::paint::{self, Glyph};
use crate::theme::{self, Theme};
use eframe::egui::{Align2, Color32, CursorIcon, Rect, Sense, Stroke, Ui, pos2, vec2};
use hopwho_core::trace::Hop;
use std::net::IpAddr;

const ROW: f32 = 24.0;
const HEAD: f32 = 22.0;
/// Widths of the fixed columns.
const NUMBER: f32 = 34.0;
const COUNT: f32 = 46.0;
const TIME: f32 = 58.0;
const BAR: f32 = 96.0;
const GAP: f32 = 14.0;

/// What the user did in the table.
pub enum Action {
    None,
    /// A hop with this address was clicked.
    Pick(IpAddr),
    Pause(bool),
}

/// Left edges and widths of the columns for a table of some width. A narrow table drops
/// what matters least: first the bars, then best and worst, the count and the network.
struct Columns {
    host: (f32, f32),
    network: Option<(f32, f32)>,
    /// Right edges of loss, sent, best, average, worst and last.
    numbers: [Option<f32>; 6],
    bar: Option<(f32, f32)>,
}

impl Columns {
    fn new(left: f32, width: f32) -> Self {
        let (bar, spread, sent, network) = (
            width >= 900.0,
            width >= 780.0,
            width >= 660.0,
            width >= 580.0,
        );
        let shown = [true, sent, spread, true, spread, true];
        let widths = [COUNT, COUNT, TIME, TIME, TIME, TIME];
        let numbers: f32 = shown
            .iter()
            .zip(widths)
            .filter_map(|(shown, width)| shown.then_some(width))
            .sum();
        let fixed =
            NUMBER + numbers + if bar { BAR + GAP } else { 0.0 } + if network { GAP } else { 0.0 };
        let free = (width - fixed).max(160.0);
        let host = if network { free * 0.58 } else { free };
        let host_at = left + NUMBER;
        let network_at = host_at + host + GAP;
        let mut edge = if network {
            network_at + free - host
        } else {
            host_at + host
        };
        let mut edges = [None; 6];
        for ((slot, shown), width) in edges.iter_mut().zip(shown).zip(widths) {
            if shown {
                edge += width;
                *slot = Some(edge);
            }
        }
        Self {
            host: (host_at, host),
            network: network.then_some((network_at, free - host)),
            numbers: edges,
            bar: bar.then_some((edge + GAP, BAR)),
        }
    }
}

pub fn show(ui: &mut Ui, theme: &Theme, route: &RouteView, picked: Option<IpAddr>) -> Action {
    let mut action = Action::None;
    let detail = match (&route.to, route.resolving) {
        (Some(to), _) => format!("to {to}"),
        (None, true) => "finding the address…".to_owned(),
        (None, false) => String::new(),
    };
    let heading = paint::heading(ui, theme, "ROUTE", &detail);
    if route.to.is_some() {
        let (glyph, label) = if route.paused {
            (Glyph::Play, "Resume")
        } else {
            (Glyph::Pause, "Pause")
        };
        let width = paint::button_width(ui, glyph, label);
        let rect = Rect::from_min_size(
            pos2(heading.right() - width, heading.top() + 1.0),
            vec2(width, 22.0),
        );
        if paint::button(ui, theme, rect, glyph, label, false, false).clicked() {
            action = Action::Pause(!route.paused);
        }
        let state = if route.paused {
            "paused"
        } else if route.reached {
            "the target answers"
        } else {
            "tracing…"
        };
        ui.painter().text(
            pos2(rect.left() - 12.0, heading.bottom() - 9.0),
            Align2::RIGHT_BOTTOM,
            state,
            theme::ui(11.5),
            if route.reached {
                theme.good
            } else {
                theme.text_dim
            },
        );
    }
    if let Some(problem) = &route.problem {
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::hover());
        ui.painter().text(
            rect.left_center(),
            Align2::LEFT_CENTER,
            problem,
            theme::ui(theme::UI),
            theme.warn,
        );
        return action;
    }
    if route.to.is_none() {
        return action;
    }

    let width = ui.available_width();
    let columns = Columns::new(ui.cursor().left(), width);
    let (head, _) = ui.allocate_exact_size(vec2(width, HEAD), Sense::hover());
    let label = |x: f32, align: Align2, text: &str| {
        ui.painter().text(
            pos2(x, head.center().y + 1.0),
            align,
            text,
            theme::ui(11.0),
            theme.text_dim,
        );
    };
    label(head.left() + NUMBER - 12.0, Align2::RIGHT_CENTER, "#");
    label(columns.host.0, Align2::LEFT_CENTER, "host");
    if let Some((at, _)) = columns.network {
        label(at, Align2::LEFT_CENTER, "network");
    }
    let names = ["loss", "sent", "best", "avg", "worst", "last"];
    for (edge, name) in columns.numbers.iter().zip(names) {
        if let Some(edge) = edge {
            label(*edge, Align2::RIGHT_CENTER, name);
        }
    }

    // The bars compare the hops with each other: the slowest average fills the column.
    let slowest = route
        .hops
        .iter()
        .filter_map(Hop::average)
        .fold(1.0_f32, f32::max);
    for hop in &route.hops {
        if let Some(ip) = row(ui, theme, &columns, hop, slowest, picked) {
            action = Action::Pick(ip);
        }
    }
    action
}

/// Paints one hop; returns its address when it was clicked.
fn row(
    ui: &mut Ui,
    theme: &Theme,
    columns: &Columns,
    hop: &Hop,
    slowest: f32,
    picked: Option<IpAddr>,
) -> Option<IpAddr> {
    let sense = if hop.addr.is_some() {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), sense);
    if !ui.is_rect_visible(rect) {
        return None;
    }
    let chosen = hop.addr.is_some() && hop.addr == picked;
    let painter = ui.painter();
    if chosen {
        painter.rect_filled(rect, 0.0, theme.surface_high);
        let mark = Rect::from_min_size(rect.min, vec2(2.0, rect.height()));
        painter.rect_filled(mark, 0.0, theme.accent);
    } else if response.hovered() && hop.addr.is_some() {
        painter.rect_filled(rect, 0.0, theme.surface);
    }
    let y = rect.center().y;
    let silent = hop.addr.is_none();
    let ink = if silent { theme.text_faint } else { theme.text };
    painter.text(
        pos2(rect.left() + NUMBER - 12.0, y),
        Align2::RIGHT_CENTER,
        hop.ttl,
        theme::data(theme::DATA),
        theme.text_dim,
    );

    // Host: the name, then the address in a softer tone; the address alone when it has none.
    let cell = |(x, width): (f32, f32)| {
        painter.with_clip_rect(Rect::from_min_size(pos2(x, rect.top()), vec2(width, ROW)))
    };
    let host = cell(columns.host);
    let named = hop.name.as_deref().is_some_and(|name| !name.is_empty());
    let first = match hop.addr {
        Some(addr) if !named => addr.to_string(),
        _ => hop.host().to_owned(),
    };
    let used = host.text(
        pos2(columns.host.0, y),
        Align2::LEFT_CENTER,
        first,
        theme::data(theme::DATA),
        ink,
    );
    if let (true, Some(addr)) = (named, hop.addr) {
        host.text(
            pos2(used.right() + 8.0, y),
            Align2::LEFT_CENTER,
            addr,
            theme::data(11.5),
            theme.text_dim,
        );
    }
    if let Some(network) = columns.network {
        cell(network).text(
            pos2(network.0, y),
            Align2::LEFT_CENTER,
            hop.network(),
            theme::ui(12.5),
            theme.text_soft,
        );
    }

    let loss = hop.loss();
    let loss_ink = match loss {
        _ if silent => theme.text_faint,
        l if l >= 50.0 => theme.bad,
        l if l > 0.0 => theme.warn,
        _ => theme.text_dim,
    };
    let answered = hop.received > 0;
    let ms = |v: Option<f32>| v.map_or("–".to_owned(), |v| format!("{v:.1}"));
    let numbers = [
        (format!("{loss:.0}%"), loss_ink),
        (hop.sent.to_string(), theme.text_dim),
        (ms(answered.then_some(hop.best)), theme.text_soft),
        (ms(hop.average()), ink),
        (ms(answered.then_some(hop.worst)), theme.text_soft),
        (ms(hop.last), theme.text_soft),
    ];
    for (edge, (text, color)) in columns.numbers.iter().zip(numbers) {
        let Some(edge) = edge else { continue };
        painter.text(
            pos2(*edge, y),
            Align2::RIGHT_CENTER,
            text,
            theme::data(theme::DATA),
            if silent { theme.text_faint } else { color },
        );
    }

    // The bar: best to worst as a soft band, the average as a mark on it.
    if let Some((bar_at, bar_width)) = columns.bar {
        let track = Rect::from_min_size(pos2(bar_at, y - 1.0), vec2(bar_width, 2.0));
        painter.rect_filled(track, 1.0, theme.line);
        if let Some(average) = hop.average() {
            let x = |ms: f32| bar_at + bar_width * (ms / slowest).clamp(0.0, 1.0);
            let color = bar_color(theme, loss);
            let band = Rect::from_min_max(pos2(x(hop.best), y - 3.0), pos2(x(hop.worst), y + 3.0));
            painter.rect_filled(band, 1.5, color.gamma_multiply(0.35));
            painter.rect_filled(
                Rect::from_center_size(pos2(x(average), y), vec2(3.0, 11.0)),
                1.0,
                color,
            );
        }
    }
    painter.hline(
        rect.x_range(),
        rect.bottom() - 0.5,
        Stroke::new(1.0, theme.line.gamma_multiply(0.5)),
    );
    let response = response.on_hover_cursor(if hop.addr.is_some() {
        CursorIcon::PointingHand
    } else {
        CursorIcon::Default
    });
    response.clicked().then_some(hop.addr).flatten()
}

fn bar_color(theme: &Theme, loss: f32) -> Color32 {
    if loss >= 50.0 {
        theme.bad
    } else if loss > 0.0 {
        theme.warn
    } else {
        theme.accent
    }
}
