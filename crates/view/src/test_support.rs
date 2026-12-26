//! Triangles that a test puts together, and questions about a finished sheet

use std::f64::consts::{PI, TAU};

use feruscad_kernel::trig::sin_cos;
use feruscad_kernel::{Color, V3, v3};

use crate::{Drawing, Mesh, MeshError, Part, Sheet, View};

pub(crate) fn at(x: f64, y: f64, z: f64) -> V3 {
    v3(x, y, z)
}

pub(crate) fn is_near(a: f64, b: f64, slack: f64) -> bool {
    (a - b).abs() <= slack
}

#[derive(Clone, Default)]
pub(crate) struct Heap {
    pub points: Vec<V3>,
    pub corners: Vec<[u32; 3]>,
}

impl Heap {
    pub fn mesh(&self) -> Result<Mesh, MeshError> {
        Mesh::new(&self.points, &self.corners)
    }

    pub fn part(&self, name: &str) -> Part {
        Part::new(name, self.mesh().unwrap()).unwrap()
    }

    /// Adds a prism over a ring between an outline and a hole, or a full one without a hole
    ///
    /// Both have the same number of corners, counterclockwise from above
    pub fn prism(&mut self, outline: &[[f64; 2]], hole: &[[f64; 2]], low: f64, high: f64) {
        let (n, base) = (outline.len() as u32, self.points.len() as u32);
        for ring in [outline, hole] {
            for z in [low, high] {
                self.points.extend(ring.iter().map(|[x, y]| at(*x, *y, z)));
            }
        }
        let mut add = |t: [u32; 3]| self.corners.push(t.map(|c| base + c));
        for k in 0..n {
            let j = (k + 1) % n;
            add([k, j, n + j]);
            add([k, n + j, n + k]);
            if !hole.is_empty() {
                add([2 * n + j, 2 * n + k, 3 * n + k]);
                add([2 * n + j, 3 * n + k, 3 * n + j]);
                add([n + k, n + j, 3 * n + j]);
                add([n + k, 3 * n + j, 3 * n + k]);
                add([j, k, 2 * n + k]);
                add([j, 2 * n + k, 2 * n + j]);
            } else if k > 0 && k < n - 1 {
                add([n, n + k, n + k + 1]);
                add([0, k + 1, k]);
            }
        }
    }

    pub fn block(&mut self, low: V3, high: V3) {
        self.prism(
            &corners_of(low.x, low.y, high.x, high.y),
            &[],
            low.z,
            high.z,
        );
    }

    /// Turns the triangles from this one on around, so that they face the other way
    pub fn turn_from(&mut self, first: usize) {
        self.corners[first..].iter_mut().for_each(|t| t.swap(0, 1));
    }

    /// The same shape with a hollow block in it
    pub fn with_cavity(mut self, low: V3, high: V3) -> Self {
        let first = self.corners.len();
        self.block(low, high);
        self.turn_from(first);
        self
    }
}

pub(crate) fn corners_of(x0: f64, y0: f64, x1: f64, y1: f64) -> [[f64; 2]; 4] {
    [[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
}

pub(crate) fn block(low: V3, high: V3) -> Heap {
    let mut h = Heap::default();
    h.block(low, high);
    h
}

/// A box of 50 x 40 x 30 around the origin with walls of 2 and a sealed cavity
pub(crate) fn hollow() -> Heap {
    block(at(-25.0, -20.0, -15.0), at(25.0, 20.0, 15.0))
        .with_cavity(at(-23.0, -18.0, -13.0), at(23.0, 18.0, 13.0))
}

pub(crate) fn circle(radius: f64, sides: usize) -> Vec<[f64; 2]> {
    (0..sides)
        .map(|k| {
            let (s, c) = sin_cos(k as f64 * TAU / sides as f64);
            [radius * c, radius * s]
        })
        .collect()
}

pub(crate) fn ball(radius: f64, sides: usize) -> Heap {
    let mut h = Heap::default();
    let rows = sides / 2;
    for r in 0..=rows {
        for k in 0..sides {
            let (s, c) = sin_cos(r as f64 * PI / rows as f64);
            let (t, u) = sin_cos(k as f64 * TAU / sides as f64);
            // the poles are one place each, so they must come out equal
            let flat = if r == 0 || r == rows { 0.0 } else { radius * s };
            h.points.push(at(flat * u, flat * t, -radius * c));
        }
    }
    let sides = sides as u32;
    for r in 0..rows as u32 {
        for k in 0..sides {
            let (a, b) = (r * sides + k, r * sides + (k + 1) % sides);
            h.corners.push([a, b, b + sides]);
            h.corners.push([a, b + sides, a + sides]);
        }
    }
    h
}

/// Draws one part from these sides
pub(crate) fn drawn(h: &Heap, views: &[View]) -> Drawing {
    let sheet = Sheet::new("test", vec![h.part("part")]);
    sheet.with_views(views.to_vec()).draw().unwrap()
}

pub(crate) fn is_paper(c: Color) -> bool {
    // white or a pale ruler line
    c.red >= 225 && c.green >= 225 && c.blue >= 225
}

pub(crate) fn is_red(c: Color) -> bool {
    let [red, green, blue] = [c.red, c.green, c.blue].map(i32::from);
    red > 150 && red > green + 80 && red > blue + 60
}

/// The yellow of a cut face, alone or under its hatching
pub(crate) fn is_yellow(c: Color) -> bool {
    let [red, green, blue] = [c.red, c.green, c.blue].map(i32::from);
    red > blue + 60 && green > blue + 30
}

impl Drawing {
    /// The color of the sheet where a point of the part shows
    pub(crate) fn color_at(&self, pane: usize, p: V3) -> Color {
        let [x, y] = self.panes[pane].pixel_of(p).map(|x| x.floor() as usize);
        self.picture.pixel(x, y).unwrap()
    }

    /// Number of pixels in a rectangle around two points of the part that are not paper
    pub(crate) fn covered(&self, pane: usize, one: V3, two: V3) -> usize {
        let [[x0, y0], [x1, y1]] = [one, two].map(|p| self.panes[pane].pixel_of(p));
        let span = |a: f64, b: f64| (a.min(b) - 4.0) as usize..(a.max(b) + 4.0) as usize;
        span(y0, y1)
            .flat_map(|y| span(x0, x1).map(move |x| (x, y)))
            .filter(|&(x, y)| !is_paper(self.picture.pixel(x, y).unwrap()))
            .count()
    }

    /// How many dark lines a walk between two places of the part crosses
    pub(crate) fn lines_between(&self, from: V3, to: V3) -> usize {
        let [[x0, y0], [x1, y1]] = [from, to].map(|p| self.panes[0].pixel_of(p));
        let steps = (x1 - x0).abs().max((y1 - y0).abs()).ceil();
        let (mut lines, mut inside) = (0, false);
        for i in 0..=steps as usize {
            let t = i as f64 / steps;
            let [x, y] = [x0 + (x1 - x0) * t, y0 + (y1 - y0) * t].map(|x| x as usize);
            let dark = self.picture.pixel(x, y).unwrap().red < 90;
            lines += usize::from(dark && !inside);
            inside = dark;
        }
        lines
    }
}
