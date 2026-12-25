//! Outlines as DXF and SVG files

use std::f64::consts::{FRAC_1_SQRT_2, PI, TAU};
use std::fmt::Write as _;

use feruscad_kernel::trig::{sin_cos, tan};
use feruscad_kernel::{V2, v2};

use super::Contents;
use super::damage::Damage;
use super::outline::{Outline, cap};
use crate::dice::Dice;

/// Outlines stand this far apart in mm, so none meets another one
const CELL: f64 = 50.0;

/// Codes and values of a DXF file
#[derive(Default)]
struct Groups(String);

impl Groups {
    fn add(&mut self, code: u32, value: impl std::fmt::Display) -> &mut Self {
        writeln!(self.0, "{code:3}\n{value}").expect("a text takes everything");
        self
    }

    fn point(&mut self, x: u32, p: V2) -> &mut Self {
        self.add(x, p.x).add(x + 10, p.y)
    }

    /// Codes and the axis of an entity that is seen from below
    fn start(&mut self, kind: &str, layer: &str, is_flipped: bool) -> &mut Self {
        self.add(0, kind).add(8, layer);
        if is_flipped {
            self.add(210, 0).add(220, 0).add(230, -1);
        }
        self
    }
}

/// Outlines as entities with their area. Lengths in the file are in units of `unit` mm
pub(super) fn dxf(d: &mut Dice, damage: &mut Damage) -> (Vec<u8>, Contents) {
    let units = [
        (None, 1.0),
        (Some(0), 1.0),
        (Some(1), 25.4),
        (Some(4), 1.0),
        (Some(5), 10.0),
        (Some(6), 1000.0),
    ];
    let (code, unit) = units[d.row(units.len())];
    let mut g = Groups::default();
    if d.one_in(3) {
        g.add(999, "made for a test");
    }
    g.add(0, "SECTION")
        .add(2, "HEADER")
        .add(9, "$ACADVER")
        .add(1, "AC1021");
    if let Some(code) = code {
        g.add(9, "$INSUNITS").add(70, code);
    }
    g.add(0, "ENDSEC").add(0, "SECTION").add(2, "ENTITIES");
    let mut area = 0.0;
    for i in 0..1 + d.row(5) {
        let at = v2(CELL * i as f64, d.between(-20.0, 20.0));
        area += draw_dxf(d, &mut g, at, unit);
        if d.one_in(6) {
            g.start("TEXT", "words", false)
                .point(10, at)
                .add(40, 2)
                .add(1, "O 1");
        }
    }
    g.add(0, "ENDSEC").add(0, "EOF");
    let mut text = g.0;
    if d.one_in(3) {
        text = text.replace('\n', "\r\n");
    }
    let pieces = [
        "0\nLINE\n",
        "10\n5\n",
        "42\n1\n",
        "70\n1\n",
        "0\nVERTEX\n",
        "0\nSEQEND\n",
        "0\nSECTION\n2\nENTITIES\n",
        "0\nENDSEC\n",
        "230\n-1\n",
    ];
    (
        damage.text(text, &pieces).into_bytes(),
        Contents::Area(area),
    )
}

/// Writes one outline around a place, and gives its area
fn draw_dxf(d: &mut Dice, g: &mut Groups, at: V2, unit: f64) -> f64 {
    let layer = ["0", "cut", "Layer 2"][d.row(3)];
    let outline = Outline::some(d);
    // seen from below, x runs the other way, and a turn to the left goes to the right
    let is_flipped = d.one_in(4);
    let place = |p: V2| {
        let p = p + at;
        v2(if is_flipped { -p.x } else { p.x }, p.y) * (1.0 / unit)
    };
    let bend = |b: f64| if is_flipped { -b } else { b };
    let area = outline.area();
    match outline {
        Outline::Circle(r) => match d.pick(4) {
            0 => {
                g.start("CIRCLE", layer, is_flipped)
                    .point(10, place(v2(0.0, 0.0)))
                    .add(40, r / unit);
            }
            1 => circle_as_spline(g, layer, at, r, unit),
            2 => {
                // a piece of it with its chord
                let (from, turn) = (d.between(0.0, 360.0), d.between(40.0, 320.0));
                let on = |degrees: f64| {
                    let (s, c) = sin_cos(degrees * PI / 180.0);
                    (v2(c, s) * r + at) * (1.0 / unit)
                };
                g.start("ARC", layer, false)
                    .point(10, at * (1.0 / unit))
                    .add(40, r / unit)
                    .add(50, from)
                    .add(51, (from + turn) % 360.0);
                let (a, b) = (on(from), on(from + turn));
                g.start("LINE", layer, false).point(10, a).point(11, b);
                return cap(r, turn * PI / 180.0);
            }
            _ => {
                // two or more bends of a polyline
                let n = 2 + d.row(4);
                let turn = TAU / n as f64;
                g.start("LWPOLYLINE", layer, is_flipped)
                    .add(90, n)
                    .add(70, 1);
                for i in 0..n {
                    let (s, c) = sin_cos(turn * i as f64);
                    g.point(10, place(v2(c, s) * r))
                        .add(42, bend(tan(turn / 4.0)));
                }
            }
        },
        Outline::Ellipse(r) => {
            let (s, c) = sin_cos(d.between(0.0, TAU));
            g.start("ELLIPSE", layer, false)
                .point(10, at * (1.0 / unit))
                .point(11, v2(c, s) * (r.x / unit))
                .add(40, r.y / r.x);
            if d.one_in(2) {
                g.add(41, 0).add(42, TAU);
            }
        }
        Outline::Rectangle { size, round } => {
            let (half, r) = (size * 0.5, round.x.min(round.y));
            let quarter = bend(tan(PI / 8.0));
            g.start("LWPOLYLINE", layer, is_flipped).add(70, 129);
            for (x, y) in [(1.0, -1.0), (1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0)] {
                let corner = v2(half.x * x, half.y * y);
                if r == 0.0 {
                    g.point(10, place(corner));
                    continue;
                }
                // up the right side, so the corner is left along y first where x and y agree
                let (along, across) = (v2(0.0, -r * y), v2(-r * x, 0.0));
                let (first, last) = if x == y {
                    (along, across)
                } else {
                    (across, along)
                };
                g.point(10, place(corner + first)).add(42, quarter);
                g.point(10, place(corner + last));
            }
            return size.x * size.y - (4.0 - PI) * r * r;
        }
        Outline::Polygon(p) => polygon(d, g, layer, &p, at, unit),
        Outline::Blob(all) => {
            for curve in chained(&all) {
                g.start("SPLINE", layer, false)
                    .add(70, 8)
                    .add(71, 3)
                    .add(72, 8)
                    .add(73, 4);
                for knot in [0, 0, 0, 0, 1, 1, 1, 1] {
                    g.add(40, knot);
                }
                for p in curve {
                    g.point(10, (p + at) * (1.0 / unit));
                }
            }
        }
    }
    area
}

/// Curves with their starts, which are the ends of the ones before
fn chained(all: &[[V2; 3]]) -> impl Iterator<Item = [V2; 4]> {
    let before = all.iter().cycle().skip(all.len() - 1);
    before
        .zip(all)
        .map(|(from, &[a, b, to])| [from[2], a, b, to])
}

fn polygon(d: &mut Dice, g: &mut Groups, layer: &str, p: &[V2], at: V2, unit: f64) {
    let place = |p: V2| (p + at) * (1.0 / unit);
    if d.one_in(2) {
        g.start("POLYLINE", layer, false).add(66, 1).add(70, 1);
        for &p in p {
            g.start("VERTEX", layer, false).point(10, place(p));
        }
        g.add(0, "SEQEND");
        return;
    }
    // sides in any order and direction
    let mut sides: Vec<usize> = (0..p.len()).collect();
    while !sides.is_empty() {
        let i = sides.swap_remove(d.row(sides.len()));
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        let (a, b) = if d.one_in(2) { (a, b) } else { (b, a) };
        g.start("LINE", layer, false)
            .point(10, place(a))
            .point(11, place(b));
    }
}

/// A circle as a curve with weights, which is exact
fn circle_as_spline(g: &mut Groups, layer: &str, at: V2, r: f64, unit: f64) {
    g.start("SPLINE", layer, false)
        .add(70, 12)
        .add(71, 2)
        .add(72, 12)
        .add(73, 9);
    for knot in [0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 4] {
        g.add(40, knot);
    }
    let corners = [
        (1, 0),
        (1, 1),
        (0, 1),
        (-1, 1),
        (-1, 0),
        (-1, -1),
        (0, -1),
        (1, -1),
        (1, 0),
    ];
    for (i, (x, y)) in corners.into_iter().enumerate() {
        let p = v2(f64::from(x), f64::from(y)) * r + at;
        g.point(10, p * (1.0 / unit));
        g.add(41, if i % 2 == 0 { 1.0 } else { FRAC_1_SQRT_2 });
    }
}

/// Outlines as shapes and paths with their area
pub(super) fn svg(d: &mut Dice, damage: &mut Damage) -> (Vec<u8>, Contents) {
    let mut text = String::new();
    if d.one_in(2) {
        text += "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!-- made for a test -->\n";
    }
    // millimeters in a unit of the drawing
    let scale = match d.pick(4) {
        0 => {
            text += r#"<svg xmlns="http://www.w3.org/2000/svg">"#;
            1.0
        }
        1 => {
            text += r#"<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="50mm" viewBox="0 0 400 200">"#;
            0.25
        }
        2 => {
            text += r#"<svg xmlns="http://www.w3.org/2000/svg" width="2in" height="2in" viewBox="-10 -10 100 100">"#;
            0.508
        }
        _ => {
            text += r#"<svg xmlns="http://www.w3.org/2000/svg" width="10cm" height="10cm">"#;
            25.4 / 96.0
        }
    };
    text += "\n";
    let mut area = 0.0;
    for i in 0..1 + d.row(5) {
        area += draw_svg(d, &mut text, v2(CELL * i as f64, 0.0), i);
        if d.one_in(8) {
            text += [
                "<text x=\"3\">A &amp; b</text>\n",
                "<title>of a drawing</title>\n",
                "<use href=\"#s0\"/>\n",
            ][d.row(3)];
        }
    }
    text += "</svg>\n";
    let pieces = [
        "<g>",
        "</g>",
        "<g transform=\"scale(2)\">",
        "<!--",
        "&amp;",
        "&x;",
        "M 1 1 ",
        "A 5 5 0 1 1 9 9 ",
        "z ",
        "T 7 7 ",
        "/>",
        "<path d=\"M0 0h9v9z\"/>",
        "display=\"none\" ",
        "em",
    ];
    let bytes = damage.text(text, &pieces).into_bytes();
    (bytes, Contents::Area(area * scale * scale))
}

/// Puts an outline into its cell by transforms of any kind, and gives its area there
fn draw_svg(d: &mut Dice, text: &mut String, at: V2, i: usize) -> f64 {
    let V2 { x, y } = at;
    let mut grown = 1.0;
    let transform = match d.pick(6) {
        0 => format!("translate({x} {y})"),
        1 => format!("translate({x},{y}) rotate({})", d.between(0.0, 360.0)),
        2 => {
            let k = d.between(0.3, 1.1);
            grown = k * k;
            format!("matrix({k} 0 0 {} {x} {y})", -k)
        }
        3 => format!("translate({x})skewX({})", d.between(-20.0, 20.0)),
        4 => {
            let (a, b) = (d.between(0.5, 1.1), d.between(0.5, 1.1));
            grown = a * b;
            format!("translate({x}) scale({a}, {b})")
        }
        _ => format!(
            "rotate({} {x} {y}) translate({x} {y})",
            d.between(0.0, 360.0)
        ),
    };
    let depth = d.row(3);
    let outline = Outline::some(d);
    let (shape, area) = shape_of(d, &outline);
    // the transform stands on a group or on the shape, and other groups change nothing
    let on_shape = depth == 0;
    let own = format!(" transform=\"{transform}\"");
    for k in 0..depth {
        *text += "<g";
        if k == 0 {
            *text += &own;
        }
        *text += ">\n";
    }
    let more = [
        " fill=\"none\" stroke=\"red\"",
        " style=\"fill:#fff; fill-rule: evenodd\"",
        " fill-rule=\"evenodd\"",
    ][d.row(3)];
    let own = if on_shape { own.as_str() } else { "" };
    writeln!(text, "<{shape} id=\"s{i}\"{own}{more}/>").expect("a text takes everything");
    *text += &"</g>".repeat(depth);
    area * grown
}

/// The element of an outline without its end, and its area
fn shape_of(d: &mut Dice, outline: &Outline) -> (String, f64) {
    let area = outline.area();
    let words = match outline {
        Outline::Circle(r) if d.one_in(2) => format!("circle cx=\"0\" cy=\"0\" r=\"{r}\""),
        Outline::Circle(r) => {
            // both ways around with relative and absolute ends
            let back = 2.0 * r;
            format!("path d=\"M{r} 0A{r} {r} 0 1 0-{r} 0a{r},{r} 0 00{back} 0Z\"")
        }
        Outline::Ellipse(r) if d.one_in(2) => format!("ellipse rx=\"{}\" ry=\"{}\"", r.x, r.y),
        Outline::Ellipse(r) => {
            // a quarter and the rest
            let V2 { x, y } = *r;
            format!("path d=\"M {x},0 A {x} {y} 0 0 1 0,{y} A {x} {y} 0 1 1 {x},0 z\"")
        }
        Outline::Rectangle { size, round } => {
            let (w, h, a, b) = (size.x, size.y, round.x, round.y);
            if a > 0.0 {
                format!(
                    "rect x=\"{}\" y=\"{}\" width=\"{w}\" height=\"{h}\" rx=\"{a}\" ry=\"{b}\"",
                    -w / 2.0,
                    -h / 2.0
                )
            } else {
                // a hole in the middle, half as wide and high
                let (x, y) = (w / 4.0, h / 4.0);
                let d = format!("m0 0h{w}v{h}H0zM{x} {y}v{}h{}V{y}z", h / 2.0, w / 2.0);
                return (format!("path d=\"{d}\""), 0.75 * area);
            }
        }
        Outline::Polygon(p) if d.one_in(2) => {
            let points: String = p.iter().map(|p| format!("{},{} ", p.x, p.y)).collect();
            format!("polygon points=\"{points}\"")
        }
        Outline::Polygon(p) => {
            let mut path = format!("M{} {}", p[0].x, p[0].y);
            for pair in p.array_windows::<2>() {
                let [a, b] = *pair;
                if d.one_in(2) {
                    write!(path, "L{} {}", b.x, b.y)
                } else {
                    write!(path, "l{} {}", b.x - a.x, b.y - a.y)
                }
                .expect("a text takes everything");
            }
            format!("path d=\"{path}Z\"")
        }
        Outline::Blob(all) => blob_path(d, all),
    };
    (words, area)
}

fn blob_path(d: &mut Dice, all: &[[V2; 3]]) -> String {
    let last = all[all.len() - 1][2];
    let mut path = format!("M{},{}", last.x, last.y);
    for (i, [from, a, b, to]) in chained(all).enumerate() {
        // the first control point of the next curve mirrors the second one of this, so a short form
        // says the same
        if i > 0 && d.one_in(2) {
            write!(path, "S{} {} {} {}", b.x, b.y, to.x, to.y)
        } else if d.one_in(2) {
            let [a, b, to] = [a, b, to].map(|p| p - from);
            write!(path, "c{} {} {} {} {} {}", a.x, a.y, b.x, b.y, to.x, to.y)
        } else {
            write!(path, "C{} {} {} {} {} {}", a.x, a.y, b.x, b.y, to.x, to.y)
        }
        .expect("a text takes everything");
    }
    format!("path d=\"{path}Z\"")
}
