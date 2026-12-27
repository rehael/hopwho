//! The window icon, drawn in code: three hops on a rising line, the last one the target.

use crate::theme::Theme;
use eframe::egui::{Color32, IconData};

const SIZE: usize = 64;
/// Centres and radii of the dots, in pixels.
const DOTS: [(f32, f32, f32); 3] = [(15.0, 47.0, 5.5), (31.0, 33.0, 5.5), (47.0, 19.0, 8.5)];
const CORNER: f32 = 13.0;

/// The icon keeps the colours of the dark preset: the taskbar does not follow the theme.
pub fn data() -> IconData {
    let theme = Theme::dark();
    let mut rgba = Vec::with_capacity(SIZE * SIZE * 4);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let mut color = mix([0; 4], theme.band, tile(px, py));
            color = mix(color, theme.text_faint, line(px, py));
            for (i, (cx, cy, r)) in DOTS.into_iter().enumerate() {
                let ink = if i == 2 {
                    theme.accent
                } else {
                    theme.text_soft
                };
                let cover = (r + 0.5 - (px - cx).hypot(py - cy)).clamp(0.0, 1.0);
                color = mix(color, ink, cover);
            }
            rgba.extend_from_slice(&color);
        }
    }
    IconData {
        rgba,
        width: SIZE as u32,
        height: SIZE as u32,
    }
}

/// How much of the pixel the rounded tile covers.
fn tile(x: f32, y: f32) -> f32 {
    let half = SIZE as f32 / 2.0;
    let (dx, dy) = (
        (x - half).abs() - (half - CORNER),
        (y - half).abs() - (half - CORNER),
    );
    let outside = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - CORNER;
    (0.5 - outside).clamp(0.0, 1.0)
}

/// How much of the pixel the line through the dots covers.
fn line(x: f32, y: f32) -> f32 {
    let ((ax, ay, _), (bx, by, _)) = (DOTS[0], DOTS[2]);
    let (dx, dy) = (bx - ax, by - ay);
    let t = (((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    let distance = (x - ax - t * dx).hypot(y - ay - t * dy);
    (1.5 - distance).clamp(0.0, 1.0)
}

/// `over` on top of `under` with the given cover, as straight (not premultiplied) RGBA.
fn mix(under: [u8; 4], over: Color32, cover: f32) -> [u8; 4] {
    let over = [over.r(), over.g(), over.b(), 255];
    let alpha = f32::from(under[3]) / 255.0;
    let out = cover + alpha * (1.0 - cover);
    if out <= 0.0 {
        return [0; 4];
    }
    let mut mixed = [0; 4];
    for i in 0..3 {
        let value = f32::from(over[i]) * cover + f32::from(under[i]) * alpha * (1.0 - cover);
        mixed[i] = (value / out).round() as u8;
    }
    mixed[3] = (out * 255.0).round() as u8;
    mixed
}
