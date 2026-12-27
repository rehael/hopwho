//! The controls of the window, painted by hand: buttons, chips and their small glyphs.

use crate::theme::{self, Theme};
use eframe::egui::{
    self, Align2, Color32, CursorIcon, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui, pos2,
    vec2,
};

/// What a button shows before its label.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Glyph {
    None,
    /// Two sheets: copy.
    Copy,
    /// A tick: done.
    Tick,
    /// A half-filled disc: the other theme.
    Contrast,
    Cross,
    Pause,
    Play,
}

/// Width of a glyph with its gap to the label.
const GLYPH: f32 = 18.0;
const PAD: f32 = 10.0;

pub fn text_width(ui: &Ui, text: &str, font: egui::FontId) -> f32 {
    ui.painter()
        .layout_no_wrap(text.to_owned(), font, Color32::WHITE)
        .size()
        .x
}

/// The width a button with this content takes.
pub fn button_width(ui: &Ui, glyph: Glyph, label: &str) -> f32 {
    let glyph = if glyph == Glyph::None { 0.0 } else { GLYPH };
    let label = if label.is_empty() {
        // A glyph alone sits in a square, so the gap after it goes.
        -4.0
    } else {
        text_width(ui, label, theme::ui(theme::UI))
    };
    2.0 * PAD + glyph + label
}

/// A button in `rect`. `strong` is the one action of the bar; `on` marks a chosen chip.
pub fn button(
    ui: &Ui,
    theme: &Theme,
    rect: Rect,
    glyph: Glyph,
    label: &str,
    strong: bool,
    on: bool,
) -> Response {
    let id = ui
        .scope_id()
        .with(("button", label, rect.min.x as i32, rect.min.y as i32));
    let response = ui
        .interact(rect, id, Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let hot = response.hovered();
    let (fill, line, ink) = if strong {
        let fill = if hot {
            theme.accent.gamma_multiply(0.85)
        } else {
            theme.accent
        };
        (fill, fill, theme.background)
    } else if on {
        (theme.surface_high, theme.accent, theme.text)
    } else if hot {
        (theme.surface, theme.text_dim, theme.text)
    } else {
        (Color32::TRANSPARENT, theme.line, theme.text_soft)
    };
    let painter = ui.painter();
    painter.rect_filled(rect, 3.0, fill);
    painter.rect_stroke(rect, 3.0, Stroke::new(1.0, line), StrokeKind::Inside);
    let mut x = rect.left() + PAD;
    if glyph != Glyph::None {
        let at = pos2(x + 6.0, rect.center().y);
        self::glyph(painter, glyph, at, ink);
        x += GLYPH;
    }
    if !label.is_empty() {
        let font = if strong {
            theme::ui_bold(theme::UI)
        } else {
            theme::ui(theme::UI)
        };
        painter.text(
            pos2(x, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            font,
            ink,
        );
    }
    response
}

/// A glyph of about 12 points around `c`.
pub fn glyph(painter: &egui::Painter, glyph: Glyph, c: Pos2, color: Color32) {
    let stroke = Stroke::new(1.3, color);
    match glyph {
        Glyph::None => {}
        Glyph::Copy => {
            let sheet = vec2(7.5, 9.0);
            let back = Rect::from_min_size(c + vec2(-5.5, -6.0), sheet);
            let front = Rect::from_min_size(c + vec2(-2.0, -3.0), sheet);
            // Of the sheet behind, only what the front one leaves to see.
            let seen = vec![
                pos2(back.right(), front.top()),
                back.right_top(),
                back.left_top(),
                back.left_bottom(),
                pos2(front.left(), back.bottom()),
            ];
            painter.line(seen, stroke);
            painter.rect_stroke(front, 1.5, stroke, StrokeKind::Middle);
        }
        Glyph::Tick => {
            let points = vec![
                c + vec2(-5.0, 0.0),
                c + vec2(-1.5, 3.5),
                c + vec2(5.0, -4.0),
            ];
            painter.line(points, Stroke::new(1.6, color));
        }
        Glyph::Contrast => {
            painter.circle_stroke(c, 5.5, stroke);
            // The right half, filled: a fan of the arc.
            let mut points = vec![c + vec2(0.0, -5.5)];
            for i in 0..=12 {
                let angle = std::f32::consts::PI * (i as f32 / 12.0 - 0.5);
                points.push(c + 5.5 * vec2(angle.cos(), angle.sin()));
            }
            painter.add(egui::Shape::convex_polygon(points, color, Stroke::NONE));
        }
        Glyph::Cross => {
            painter.line_segment([c + vec2(-4.0, -4.0), c + vec2(4.0, 4.0)], stroke);
            painter.line_segment([c + vec2(-4.0, 4.0), c + vec2(4.0, -4.0)], stroke);
        }
        Glyph::Pause => {
            for x in [-3.0, 3.0] {
                let bar = Rect::from_center_size(c + vec2(x, 0.0), vec2(2.4, 9.0));
                painter.rect_filled(bar, 0.5, color);
            }
        }
        Glyph::Play => {
            let points = vec![
                c + vec2(-3.5, -5.0),
                c + vec2(5.0, 0.0),
                c + vec2(-3.5, 5.0),
            ];
            painter.add(egui::Shape::convex_polygon(points, color, Stroke::NONE));
        }
    }
}

/// A heading of a part of the window: small capitals over a hairline. Returns the rect, so
/// that the caller can put controls on its right end.
pub fn heading(ui: &mut Ui, theme: &Theme, title: &str, detail: &str) -> Rect {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::hover());
    let painter = ui.painter();
    let base = pos2(rect.left(), rect.bottom() - 9.0);
    let used = painter.text(
        base,
        Align2::LEFT_BOTTOM,
        title,
        theme::ui_bold(11.5),
        theme.text_dim,
    );
    if !detail.is_empty() {
        painter.text(
            pos2(used.right() + 10.0, base.y),
            Align2::LEFT_BOTTOM,
            detail,
            theme::data(11.5),
            theme.text_soft,
        );
    }
    painter.hline(
        rect.x_range(),
        rect.bottom() - 0.5,
        Stroke::new(1.0, theme.line),
    );
    rect
}
