//! Textures on the walls along free surfaces, compared with a net of places on these

use std::f64::consts::{E, PI, TAU};

use bloodcad_kernel::trig::{cos, pow, sin, sin_cos_degrees};
use bloodcad_kernel::{
    ControlOptions, DetailError, DetailErrorKind, FreeSkin, FreeSurface, FreeformError, LineEnds,
    SurfaceOptions, Texture, TextureEnd, TextureOptions, TextureSpan, Tolerance, V2, V3, WallSide,
    v2, v3,
};

use super::super::SkinVerdict;
use super::{LaidTexture, Relief, Site, Unlaid, Waves, checked, lift, refused};
use crate::dice::Dice;

/// The free surface under a texture
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FreeWall {
    /// The wall of a ring of rings
    Shade,
    /// One that is open on all sides
    Sheet,
    /// A pipe along a bend, which twists and gets wider or narrower
    Pipe,
    /// A sheet pulled by uneven control points
    ///
    /// It takes an even map with cells as coarse as it likes, so nothing but the surface tells how
    /// fine the net has to be
    Pulled,
}

/// Places on a line from 0 to `all` with random steps, some many times longer than others
fn uneven(count: usize, all: f64, d: &mut Dice) -> Vec<f64> {
    let mut places = vec![0.0];
    for i in 1..count {
        places.push(places[i - 1] + pow(E, d.between(-2.5, 0.0)));
    }
    let last = places[count - 1];
    places.iter().map(|p| p * all / last).collect()
}

const RINGS: SurfaceOptions = SurfaceOptions {
    rows: LineEnds::Ring,
    columns: LineEnds::Open,
};

fn shade(d: &mut Dice) -> Result<FreeSurface, FreeformError> {
    let (radius, tall) = (d.between(10.0, 22.0), d.between(15.0, 40.0));
    let waves = (1 + d.row(5)) as f64;
    let (swell, high) = (d.between(-0.25, 0.35) * radius, d.between(0.0, 1.5));
    let (lean, turn) = (d.between(-6.0, 6.0), d.between(-60.0, 60.0));
    FreeSurface::along(7, 48, RINGS, |u, v| {
        let (s, c) = sin_cos_degrees(360.0 * u);
        let (wave, _) = sin_cos_degrees(360.0 * waves * u + turn * v);
        let r = radius + swell * sin(PI * v) + high * wave;
        v3(r * c + lean * v * v, r * s, tall * v)
    })
}

fn sheet(d: &mut Dice) -> Result<FreeSurface, FreeformError> {
    let (wide, tall) = (d.between(15.0, 40.0), d.between(15.0, 40.0));
    let (a, b) = (d.between(0.3, 3.0), d.between(0.3, 3.0));
    let (p, q) = (d.between(0.0, TAU), d.between(0.0, TAU));
    let bend = d.between(-0.3, 0.3);
    FreeSurface::along(12, 12, SurfaceOptions::default(), |u, v| {
        let (x, y) = (wide * (u - 0.5), tall * (v - 0.5));
        v3(
            x + bend * y * (1.0 - v),
            y + 0.5 * bend * x,
            a * sin(4.0 * u + p) + b * cos(4.0 * v + q),
        )
    })
}

fn pipe(d: &mut Dice) -> Result<FreeSurface, FreeformError> {
    let (radius, turn) = (d.between(12.0, 25.0), d.between(60.0, 150.0));
    let aside = d.between(-9.0, 9.0);
    let (wide, tall) = (d.between(3.0, 5.5), d.between(3.0, 5.5));
    let (twist, grown) = (d.between(-90.0, 90.0), d.between(0.8, 1.3));
    FreeSurface::along(16, 24, RINGS, |u, v| {
        let (up, over) = sin_cos_degrees(turn * v);
        let (s, c) = sin_cos_degrees(360.0 * u);
        let (ts, tc) = sin_cos_degrees(twist * v);
        let size = 1.0 + (grown - 1.0) * v;
        let (x, y) = (size * wide * c, size * tall * s);
        // the pipe runs around the y axis, and out of its bend is away from that
        let (out, side) = (x * tc - y * ts, x * ts + y * tc);
        let far = radius + out;
        v3(radius - far * over, aside * v - side, far * up)
    })
}

fn pulled(d: &mut Dice) -> Result<FreeSurface, FreeformError> {
    let (degree_along, degree_up) = (2 + d.row(6), 1 + d.row(4));
    let (columns, rows) = (degree_along + 1 + d.row(6), degree_up + 1 + d.row(4));
    let wide = d.between(10.0, 40.0);
    let xs = uneven(columns, wide, d);
    let tall = d.between(10.0, 40.0);
    let ys = uneven(rows, tall, d);
    let (high, is_weighted) = (d.between(0.1, 1.5), d.one_in(2));
    // where only a few points leave a flat sheet, all of its bends can lie between the corners of a
    // coarse net
    let calm = 1 + 3 * d.pick(2);
    let (mut controls, mut weights) = (Vec::new(), Vec::new());
    for &y in &ys {
        let (mut line, mut pull) = (Vec::new(), Vec::new());
        for &x in &xs {
            let z = if d.one_in(calm) {
                d.between(-high, high)
            } else {
                0.0
            };
            line.push(v3(x, y, z));
            pull.push(if is_weighted {
                d.between(0.5, 2.0)
            } else {
                1.0
            });
        }
        controls.push(line);
        weights.push(pull);
    }
    let options = ControlOptions {
        degree_along,
        degree_up,
        weights: Some(weights),
        ..ControlOptions::default()
    };
    FreeSurface::from_controls(&controls, &options)
}

impl FreeWall {
    /// All of them
    pub const ALL: [Self; 4] = [Self::Shade, Self::Sheet, Self::Pipe, Self::Pulled];

    fn surface(self, d: &mut Dice) -> Result<FreeSurface, FreeformError> {
        match self {
            Self::Shade => shade(d),
            Self::Sheet => sheet(d),
            Self::Pipe => pipe(d),
            Self::Pulled => pulled(d),
        }
    }

    fn is_ring(self) -> bool {
        matches!(self, Self::Shade | Self::Pipe)
    }
}

/// Which way a line runs through a surface
#[derive(Clone, Copy)]
enum Along {
    Row,
    Column,
}

/// The lengths along a row or a column at a height, summed up over chords from its start
struct Line {
    shares: Vec<f64>,
    lengths: Vec<f64>,
}

fn blend(from: &[f64], to: &[f64], x: f64) -> f64 {
    let i = from[1..from.len() - 1].partition_point(|&f| f < x) + 1;
    to[i - 1] + (to[i] - to[i - 1]) * (x - from[i - 1]) / (from[i] - from[i - 1])
}

impl Line {
    fn new(s: &FreeSurface, height: f64, share: f64, along: Along) -> Result<Self, FreeformError> {
        const STEPS: u32 = 1500;
        let mut line = Self {
            shares: Vec::new(),
            lengths: Vec::new(),
        };
        let (mut last, mut sum) = (None, 0.0);
        for i in 0..=STEPS {
            let t = f64::from(i) / f64::from(STEPS);
            let p = match along {
                Along::Row => s.spot(t, share)?,
                Along::Column => s.spot(share, t)?,
            };
            let here = p.at + p.front.vector() * height;
            if let Some(last) = last.replace(here) {
                sum += here.distance_to(last);
            }
            line.shares.push(t);
            line.lengths.push(sum);
        }
        Ok(line)
    }

    fn length(&self) -> f64 {
        self.lengths[self.lengths.len() - 1]
    }

    fn length_at(&self, share: f64) -> f64 {
        blend(&self.shares, &self.lengths, share)
    }

    /// The share at a length. Past the ends it goes around once more
    fn share_at(&self, length: f64) -> f64 {
        let all = self.length();
        let x = if length < -1e-9 {
            length + all
        } else if length > all + 1e-9 {
            length - all
        } else {
            length
        };
        blend(&self.lengths, &self.shares, x).clamp(0.0, 1.0)
    }
}

/// How many cells the net of places has each way
const CELLS: usize = 200;

/// Places on the face of a part, on a net that covers a map, with their directions out of the part
struct Netting {
    at: Vec<V3>,
    out: Vec<V3>,
}

impl Netting {
    fn row(i: usize, j: usize) -> usize {
        j * (CELLS + 1) + i
    }

    fn corner(&self, i: usize, j: usize, height: f64) -> V3 {
        let k = Self::row(i, j);
        self.at[k] + self.out[k] * height
    }

    /// The area of a cell at a height
    fn area(&self, i: usize, j: usize, height: f64) -> f64 {
        let [a, b, c, e] = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)]
            .map(|(i, j)| self.corner(i, j, height));
        (c - a).cross(e - b).dot(self.out[Self::row(i, j)]) / 2.0
    }

    fn cells() -> impl Iterator<Item = (usize, usize)> {
        (0..CELLS).flat_map(|j| (0..CELLS).map(move |i| (i, j)))
    }

    /// The largest turn between two neighbors for each mm between them
    fn sharpest(&self) -> f64 {
        Self::cells().fold(0.0_f64, |most, (i, j)| {
            let k = Self::row(i, j);
            [k + 1, k + CELLS + 1, k + CELLS + 2]
                .into_iter()
                .fold(most, |most, m| {
                    let gap = self.at[m].distance_to(self.at[k]);
                    if gap > 1e-6 {
                        most.max(self.out[m].distance_to(self.out[k]) / gap)
                    } else {
                        most
                    }
                })
        })
    }

    /// The least share of a cell that is left at a height. Near a fold it goes to 0, whichever way
    /// the surface bends
    fn least_left(&self, height: f64) -> f64 {
        Self::cells().fold(1.0_f64, |least, (i, j)| {
            let here = self.area(i, j, 0.0);
            if here > 1e-9 {
                least.min(self.area(i, j, height) / here)
            } else {
                least
            }
        })
    }
}

/// A texture on the wall along a free surface
pub(super) struct FreeTexture {
    kind: FreeWall,
    surface: FreeSurface,
    laid: LaidTexture,
    waves: Waves,
    size: V2,
    copies: usize,
    is_around: bool,
    row: Line,
    column: Line,
    /// Lengths up to the place
    place: V2,
    /// How far the face lies in front of the surface, which is the front or the back of the wall
    face: f64,
    dice: Dice,
    what: String,
}

impl FreeTexture {
    /// A texture that stays on the surface
    pub(super) fn new(kind: FreeWall, seed: u64) -> Result<Self, Unlaid> {
        let mut d = Dice::new(seed);
        let surface = kind.surface(&mut d).map_err(Unlaid::no_case)?;
        let wall = d.between(1.0, 3.0);
        let chord = d.between(0.008, 0.04);
        let tolerance = Tolerance::new(chord, 8.0).map_err(Unlaid::no_case)?;
        // a wall that folds has nothing to do with a texture
        let part = surface
            .with_thickness(wall, WallSide::Back, tolerance)
            .map_err(Unlaid::no_case)?;
        let mut waves = Waves::new(&mut d);
        if kind == FreeWall::Pulled {
            waves = Waves {
                across: 0.0,
                up: 0.0,
                both: 0.0,
                ..waves
            };
        }
        let map = waves.map().map_err(Unlaid::no_case)?;
        let relief = if d.one_in(2) {
            Relief::Raised
        } else {
            Relief::Engraved
        };
        let face = if d.one_in(2) { -wall } else { 0.0 };
        let deep = d.between(0.2, 0.7) * wall;
        let is_around = kind.is_ring() && d.one_in(2);
        let copies = if is_around { 1 + d.row(5) } else { 1 };
        let (u, v) = (d.between(0.35, 0.65), d.between(0.35, 0.65));
        let row = Line::new(&surface, face, v, Along::Row).map_err(Unlaid::no_case)?;
        let column = Line::new(&surface, face, u, Along::Column).map_err(Unlaid::no_case)?;
        let place = v2(row.length_at(u), column.length_at(v));
        let mut within = |x: f64, all: f64| d.between(0.5, 1.8) * x.min(all - x);
        let wide = if is_around {
            row.length()
        } else {
            within(place.x, row.length())
        };
        let size = v2(wide, within(place.y, column.length()));
        let fade = if d.one_in(2) {
            0.0
        } else {
            d.between(0.05, 0.4) * size.x.min(size.y)
        };
        let cell = if kind == FreeWall::Pulled {
            d.between(0.5, 20.0)
        } else {
            d.between(0.3, 0.8)
        };
        let span = if is_around {
            TextureSpan::Around(copies)
        } else {
            TextureSpan::Width(size.x)
        };
        let options = TextureOptions {
            relief: deep,
            cell,
            fade,
            most_triangles: 1_000_000,
            ..TextureOptions::new(span, size.y)
        };
        let on: FreeSkin = surface.skin_at(u, v, face).map_err(Unlaid::no_case)?;
        let what = format!(
            "{relief:?} {options:?}, chord {chord}, on a wall of {wall} at ({u}, {v}), face at {face}"
        );
        Ok(Self {
            kind,
            surface,
            laid: LaidTexture {
                part,
                map,
                on: Site::Free(Box::new(on)),
                relief,
                options,
                tolerance,
                chord,
            },
            waves,
            size,
            copies,
            is_around,
            row,
            column,
            place,
            face,
            dice: d,
            what,
        })
    }

    /// A texture that may also reach past the surface, with ends of any kind
    pub(super) fn anywhere(kind: FreeWall, seed: u64) -> Result<LaidTexture, Unlaid> {
        let Self {
            mut laid,
            dice: mut d,
            ..
        } = Self::new(kind, seed)?;
        laid.options.height *= d.between(0.8, 1.6);
        let mut end = || {
            if d.one_in(3) {
                TextureEnd::Open
            } else {
                TextureEnd::Inside
            }
        };
        laid.options.low = end();
        laid.options.high = end();
        Ok(laid)
    }

    /// The places of the face below a piece of the map, which is given by the shares of its middle
    /// and by how many times smaller than the map it is
    fn netting(&self, middle: V2, finer: f64) -> Result<Netting, FreeformError> {
        // behind the surface the map runs against the rows
        let side = if self.face < 0.0 { -1.0 } else { 1.0 };
        let mut net = Netting {
            at: Vec::new(),
            out: Vec::new(),
        };
        let share = |middle: f64, i: usize| middle - 0.5 + (i as f64 / CELLS as f64 - 0.5) / finer;
        for j in 0..=CELLS {
            let up = self
                .column
                .share_at(self.place.y + self.size.y * share(middle.y, j));
            for i in 0..=CELLS {
                let x = self.place.x + side * self.size.x * share(middle.x, i);
                let p = self.surface.spot(self.row.share_at(x), up)?;
                net.at.push(p.at + p.front.vector() * self.face);
                net.out.push(p.front.vector() * side);
            }
        }
        Ok(net)
    }

    /// The places around the one of an error, much closer together
    fn closer(&self, net: &Netting, e: &DetailError) -> Option<Netting> {
        let from = |k: &usize| {
            e.spot()
                .map_or(f64::INFINITY, |p| net.at[*k].distance_to(p))
        };
        let nearest = (0..net.at.len()).min_by(|a, b| from(a).total_cmp(&from(b)))?;
        let share = |i: usize| (i as f64 / CELLS as f64).clamp(0.02, 0.98);
        let middle = v2(share(nearest % (CELLS + 1)), share(nearest / (CELLS + 1)));
        self.netting(middle, 25.0).ok()
    }

    /// The height over the face that the texture has at a place of its map
    fn height(&self, t: &Texture, x: f64, y: f64) -> f64 {
        let across = if self.is_around {
            f64::INFINITY
        } else {
            x.min(1.0 - x) * self.size.x
        };
        let near = (y.min(1.0 - y) * self.size.y).min(across);
        let fade = self.laid.options.fade;
        let share = if fade > 0.0 {
            (near / fade).min(1.0)
        } else {
            1.0
        };
        let x = if self.is_around {
            self.copies as f64 * x
        } else {
            x
        };
        let value = self.waves.at(x, y);
        let value = match self.laid.relief {
            Relief::Raised => value * share,
            Relief::Engraved => 1.0 - (1.0 - value) * share,
        };
        self.laid.height(t, value) + lift(&self.laid, t, near)
    }

    /// Compares what the texture takes with a sum over the net
    pub(super) fn judge(mut self) -> SkinVerdict {
        let what = &self.what;
        let net = match self.netting(v2(0.5, 0.5), 1.0) {
            Ok(net) => net,
            Err(e) => {
                return SkinVerdict {
                    faults: vec![format!("{what} has no spot: {e}")],
                    ..SkinVerdict::default()
                };
            }
        };
        let (relief, sharpest) = (self.laid.options.relief, net.sharpest());
        let t = match self.laid.made() {
            Ok(t) => t,
            Err(e) => {
                let height = match self.laid.relief {
                    Relief::Raised => relief,
                    Relief::Engraved => -relief,
                };
                // the surface folds where it bends as sharply as the relief is deep
                let folds =
                    |net: &Netting| relief * net.sharpest() > 0.85 || net.least_left(height) < 0.05;
                // a fold can also hide between the places of the net
                let is_fold = folds(&net) || self.closer(&net, &e).is_some_and(|n| folds(&n));
                if e.kind == DetailErrorKind::TooDeep && is_fold {
                    return SkinVerdict {
                        refused: Some(e),
                        ..SkinVerdict::default()
                    };
                }
                return refused(e, &format!("{what}, sharpest {sharpest}"));
            }
        };
        let middle = |i: usize| (i as f64 + 0.5) / CELLS as f64;
        let (sum, area) = Netting::cells().fold((0.0, 0.0), |(sum, area), (i, j)| {
            let h = self.height(&t, middle(i), middle(j));
            let low = net.area(i, j, 0.0);
            let all = low + 4.0 * net.area(i, j, 0.5 * h) + net.area(i, j, h);
            (sum + h * all / 6.0, area + low)
        });
        let is_pulled = self.kind == FreeWall::Pulled;
        let (fade, chord) = (self.laid.options.fade, self.laid.chord);
        // a fade shorter than a cell takes the whole cell
        let coarse = if is_pulled && fade > 0.0 {
            (self.size.x + self.size.y) * fade.max(t.cell.x).max(t.cell.y) * relief
        } else {
            0.0
        };
        // the cells of a map get as long as its longest row, so a wave can lose a little more
        let slack =
            area.abs() * (2.0 * chord + 0.012 + 0.03 * relief) * (1.0 + relief * sharpest) + coarse;
        let mut v = checked(&self.laid.part, &t, sum, slack, what);
        if is_pulled {
            let mut d = self.dice.clone();
            v.faults.extend(self.heights(&t, &net, &mut d));
            self.dice = d;
        }
        v
    }

    /// Looks at random places of an even map, which all have the same height
    fn heights(&self, t: &Texture, net: &Netting, d: &mut Dice) -> Vec<String> {
        let h = self.laid.height(t, self.waves.at(0.0, 0.0));
        let (fade, relief) = (self.laid.options.fade, self.laid.options.relief);
        // the fade and the walls at the edge have other heights
        let rim = if fade > 0.0 {
            1.5 * t.cell.x.max(t.cell.y)
        } else {
            0.0
        };
        let edge = relief + fade + rim;
        let mut faults = Vec::new();
        for _ in 0..60 {
            let (i, j) = (1 + d.row(CELLS - 1), 1 + d.row(CELLS - 1));
            let near = |i: usize, size: f64| i.min(CELLS - i) as f64 * size / CELLS as f64;
            if near(i, self.size.x).min(near(j, self.size.y)) < edge {
                continue;
            }
            let at = net.corner(i, j, h);
            let miss = t.solid.distance_to(at);
            if miss > self.laid.chord + 0.002 {
                faults.push(format!(
                    "{} is {miss} mm off at {at:?}, cells of {:?}",
                    self.what, t.cell
                ));
            }
        }
        faults
    }
}
