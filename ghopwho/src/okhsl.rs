//! OKHSL: hue, saturation and lightness on top of the Oklab colour space, after Björn
//! Ottosson's "Okhsv and Okhsl" (2021). Equal steps in lightness look equal, and saturation 1
//! is the edge of the sRGB gamut for every hue. The light theme is the dark one with the
//! lightness turned around here.

use std::f32::consts::PI;

/// Hue, saturation and lightness, each from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Okhsl {
    pub h: f32,
    pub s: f32,
    pub l: f32,
}

#[derive(Clone, Copy)]
struct Lab {
    l: f32,
    a: f32,
    b: f32,
}

/// Lightness and chroma of the most colourful sRGB colour of a hue.
#[derive(Clone, Copy)]
struct Cusp {
    l: f32,
    c: f32,
}

pub fn from_srgb(rgb: [u8; 3]) -> Okhsl {
    let [r, g, b] = rgb.map(|v| decode(f32::from(v) / 255.0));
    let lab = to_lab([r, g, b]);
    let c = lab.a.hypot(lab.b);
    if c < 1e-6 {
        return Okhsl {
            h: 0.0,
            s: 0.0,
            l: toe(lab.l),
        };
    }
    let (a, b) = (lab.a / c, lab.b / c);
    let h = 0.5 + 0.5 * (-lab.b).atan2(-lab.a) / PI;
    let (c0, mid, max) = chromas(lab.l, a, b);
    let s = if c < mid {
        let k1 = 0.8 * c0;
        let k2 = 1.0 - k1 / mid;
        0.8 * c / (k1 + k2 * c)
    } else {
        let k1 = 0.2 * mid * mid * 1.25 * 1.25 / c0;
        let k2 = 1.0 - k1 / (max - mid);
        0.8 + 0.2 * (c - mid) / (k1 + k2 * (c - mid))
    };
    Okhsl {
        h,
        s: s.clamp(0.0, 1.0),
        l: toe(lab.l),
    }
}

pub fn to_srgb(color: Okhsl) -> [u8; 3] {
    let l = color.l.clamp(0.0, 1.0);
    if l >= 1.0 {
        return [255; 3];
    }
    if l <= 0.0 {
        return [0; 3];
    }
    let (a, b) = ((2.0 * PI * color.h).cos(), (2.0 * PI * color.h).sin());
    let lightness = toe_inv(l);
    let (c0, mid, max) = chromas(lightness, a, b);
    let s = color.s.clamp(0.0, 1.0);
    let c = if s < 0.8 {
        let t = 1.25 * s;
        let k1 = 0.8 * c0;
        let k2 = 1.0 - k1 / mid;
        t * k1 / (1.0 - k2 * t)
    } else {
        let t = (s - 0.8) / 0.2;
        let k1 = 0.2 * mid * mid * 1.25 * 1.25 / c0;
        let k2 = 1.0 - k1 / (max - mid);
        mid + t * k1 / (1.0 - k2 * t)
    };
    from_lab(Lab {
        l: lightness,
        a: c * a,
        b: c * b,
    })
    .map(|v| (encode(v.clamp(0.0, 1.0)) * 255.0).round() as u8)
}

/// Contrast of two colours as WCAG 2 counts it, from 1 to 21.
#[cfg(test)]
pub fn contrast(one: [u8; 3], other: [u8; 3]) -> f32 {
    let luminance = |rgb: [u8; 3]| {
        let [r, g, b] = rgb.map(|v| decode(f32::from(v) / 255.0));
        0.2126 * r + 0.7152 * g + 0.0722 * b
    };
    let (a, b) = (luminance(one), luminance(other));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

fn decode(v: f32) -> f32 {
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

fn encode(v: f32) -> f32 {
    if v <= 0.003_130_8 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}

fn to_lab([r, g, b]: [f32; 3]) -> Lab {
    let l = (0.412_221_47 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    Lab {
        l: 0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        a: 1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        b: 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    }
}

/// The cone responses before the cube, for lightness 1 and the direction `a`, `b`.
const fn cones(a: f32, b: f32) -> [f32; 3] {
    [
        0.396_337_78 * a + 0.215_803_76 * b,
        -0.105_561_346 * a - 0.063_854_17 * b,
        -0.089_484_18 * a - 1.291_485_5 * b,
    ]
}

/// The rows of the matrix from cone responses to linear sRGB.
const TO_RGB: [[f32; 3]; 3] = [
    [4.076_741_7, -3.307_711_6, 0.230_969_94],
    [-1.268_438, 2.609_757_4, -0.341_319_38],
    [-0.004_196_086_3, -0.703_418_6, 1.707_614_7],
];

fn dot(row: [f32; 3], v: [f32; 3]) -> f32 {
    row[0] * v[0] + row[1] * v[1] + row[2] * v[2]
}

fn from_lab(lab: Lab) -> [f32; 3] {
    let k = cones(lab.a, lab.b);
    let lms = [lab.l + k[0], lab.l + k[1], lab.l + k[2]].map(|v| v * v * v);
    TO_RGB.map(|row| dot(row, lms))
}

/// The perceptual lightness of Oklab lightness, with the toe of CIELAB.
fn toe(x: f32) -> f32 {
    const K1: f32 = 0.206;
    const K2: f32 = 0.03;
    const K3: f32 = (1.0 + K1) / (1.0 + K2);
    let v = K3 * x - K1;
    0.5 * (v + (v * v + 4.0 * K2 * K3 * x).sqrt())
}

fn toe_inv(x: f32) -> f32 {
    const K1: f32 = 0.206;
    const K2: f32 = 0.03;
    const K3: f32 = (1.0 + K1) / (1.0 + K2);
    (x * x + K1 * x) / (K3 * (x + K2))
}

/// The Oklab hue angles of the sRGB primaries, in radians.
const RED_HUE: f32 = 0.510_23;
const GREEN_HUE: f32 = 2.487_01;
const BLUE_HUE: f32 = -1.674_61;

/// The highest saturation (chroma over lightness) of a hue inside sRGB: a polynomial guess,
/// refined by Halley's method.
fn max_saturation(a: f32, b: f32) -> f32 {
    // Between the hues of two primaries the third channel is the first to reach zero. The
    // hue angle decides, not Ottosson's two half-planes: in single precision those leave a
    // sliver at pure blue that belongs to neither, and there the estimate is far off.
    let hue = b.atan2(a);
    let (k, w) = if !(BLUE_HUE..GREEN_HUE).contains(&hue) {
        // From green over cyan to blue, red goes first.
        (
            [
                1.190_862_8,
                1.765_767_3,
                0.596_626_4,
                0.755_152,
                0.567_712_4,
            ],
            TO_RGB[0],
        )
    } else if hue < RED_HUE {
        // From blue over magenta to red: green.
        (
            [
                0.739_565_13,
                -0.459_544_03,
                0.082_854_27,
                0.125_410_7,
                0.145_032_04,
            ],
            TO_RGB[1],
        )
    } else {
        (
            [
                1.357_336_5,
                -0.009_157_99,
                -1.151_302_1,
                -0.505_596_04,
                0.006_921_67,
            ],
            TO_RGB[2],
        )
    };
    let mut s = k[0] + k[1] * a + k[2] * b + k[3] * a * a + k[4] * a * b;
    let k = cones(a, b);
    // One step is exact enough for most hues, but not near blue, where the edge of the gamut
    // turns sharply.
    for _ in 0..3 {
        let roots = k.map(|k| 1.0 + s * k);
        let f = dot(w, roots.map(|v| v * v * v));
        let f1 = dot(w, [0, 1, 2].map(|i| 3.0 * k[i] * roots[i] * roots[i]));
        let f2 = dot(w, [0, 1, 2].map(|i| 6.0 * k[i] * k[i] * roots[i]));
        s -= f * f1 / (f1 * f1 - 0.5 * f * f2);
    }
    s
}

fn cusp(a: f32, b: f32) -> Cusp {
    let s = max_saturation(a, b);
    let [r, g, bl] = from_lab(Lab {
        l: 1.0,
        a: s * a,
        b: s * b,
    });
    let l = (1.0 / r.max(g).max(bl)).cbrt();
    Cusp { l, c: l * s }
}

/// The largest chroma inside sRGB at lightness `l` for the hue direction `a`, `b`: where the
/// horizontal line at `l` leaves the gamut triangle, refined by one step of Halley's method
/// on the upper half, where the edge is curved.
fn max_chroma(a: f32, b: f32, l: f32, cusp: Cusp) -> f32 {
    if l <= cusp.l {
        return cusp.c * l / cusp.l;
    }
    let mut t = cusp.c * (l - 1.0) / (cusp.l - 1.0);
    let k = cones(a, b);
    let roots = k.map(|k| l + t * k);
    let lms = roots.map(|v| v * v * v);
    let d1 = [0, 1, 2].map(|i| 3.0 * k[i] * roots[i] * roots[i]);
    let d2 = [0, 1, 2].map(|i| 6.0 * k[i] * k[i] * roots[i]);
    let step = TO_RGB
        .map(|row| {
            let (v, v1, v2) = (dot(row, lms) - 1.0, dot(row, d1), dot(row, d2));
            let u = v1 / (v1 * v1 - 0.5 * v * v2);
            if u >= 0.0 { -v * u } else { f32::MAX }
        })
        .into_iter()
        .fold(f32::MAX, f32::min);
    if step < f32::MAX {
        t += step;
    }
    t
}

/// The chroma of saturation 0 (the scale near grey), 0.8 and 1 at lightness `l`.
fn chromas(l: f32, a: f32, b: f32) -> (f32, f32, f32) {
    let cusp = cusp(a, b);
    let max = max_chroma(a, b, l, cusp);
    let (s_max, t_max) = (cusp.c / cusp.l, cusp.c / (1.0 - cusp.l));
    let k = max / (l * s_max).min((1.0 - l) * t_max);
    // A smooth, hue-dependent shape that stays inside the gamut.
    let s_mid = 0.115_169_93
        + 1.0
            / (7.447_789_7
                + 4.159_012_4 * b
                + a * (-2.195_573_6
                    + 1.751_984 * b
                    + a * (-2.137_049_4 - 10.023_01 * b
                        + a * (-4.248_945_7 + 5.387_708 * b + 4.698_91 * a))));
    let t_mid = 0.112_396_42
        + 1.0
            / (1.613_203_2 - 0.681_243_8 * b
                + a * (0.403_706_12
                    + 0.901_481_2 * b
                    + a * (-0.270_879_43
                        + 0.612_239_9 * b
                        + a * (0.002_992_15 - 0.453_995_68 * b - 0.146_618_72 * a))));
    let (ca, cb) = (l * s_mid, (1.0 - l) * t_mid);
    let mid = 0.9 * k * (1.0 / (1.0 / ca.powi(4) + 1.0 / cb.powi(4))).sqrt().sqrt();
    let (ca, cb) = (l * 0.4, (1.0 - l) * 0.8);
    let c0 = (1.0 / (1.0 / (ca * ca) + 1.0 / (cb * cb))).sqrt();
    (c0, mid, max)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn greys_have_no_saturation() {
        for v in [0u8, 26, 128, 233, 255] {
            let c = from_srgb([v; 3]);
            assert!(c.s < 0.01, "{v}: {c:?}");
            assert_eq!(to_srgb(c), [v; 3]);
        }
        assert!((from_srgb([255; 3]).l - 1.0).abs() < 1e-3);
        // Middle grey of sRGB is at about half of the perceptual lightness.
        assert!((from_srgb([119; 3]).l - 0.5).abs() < 0.01);
    }

    #[test]
    fn primaries_are_at_the_edge_of_the_gamut() {
        // Hues in degrees are the known Oklab hues of the sRGB primaries.
        for (rgb, hue) in [
            ([255, 0, 0], 29.2),
            ([0, 255, 0], 142.5),
            ([0, 0, 255], 264.1),
        ] {
            let c = from_srgb(rgb);
            assert!((c.s - 1.0).abs() < 0.01, "{rgb:?}: {c:?}");
            assert!((c.h * 360.0 - hue).abs() < 0.5, "{rgb:?}: {c:?}");
        }
    }

    #[test]
    fn colours_survive_the_round_trip() {
        let mut worst = 0;
        for r in (0..=255).step_by(15) {
            for g in (0..=255).step_by(15) {
                for b in (0..=255).step_by(15) {
                    let rgb = [r as u8, g as u8, b as u8];
                    let back = to_srgb(from_srgb(rgb));
                    for i in 0..3 {
                        worst = worst.max((i32::from(rgb[i]) - i32::from(back[i])).abs());
                    }
                }
            }
        }
        assert!(worst <= 1, "off by {worst}");
    }

    #[test]
    fn contrast_of_black_and_white() {
        assert!((contrast([0; 3], [255; 3]) - 21.0).abs() < 0.01);
        assert!((contrast([90; 3], [90; 3]) - 1.0).abs() < 0.01);
    }
}
