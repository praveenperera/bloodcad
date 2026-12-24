//! Whether a picture shows what rays through the solids say, and marks the space that both share
//!
//! The rays go through all triangles one by one, and the common space comes from the kernel. Nothing
//! of the renderer is used but where it says that a point shows

use bloodcad_kernel::{Color, Solid, V3, v3};
use bloodcad_view::{Drawing, Pane, SheetError, View};

use super::Pictured;
use crate::dice::Dice;

/// Pixels of each view that are compared
const LOOKS: usize = 400;
/// How far from an edge a pixel is, so that no line of an edge covers it
const AWAY: f64 = 4.0;
/// The border of a view above and on the right, which its name takes
const BORDER: f64 = 40.0;
/// The border on the left and below, for the rulers with long numbers and the scale
const RULER: f64 = 130.0;
/// The yellow of a cut in full light, without its hatching
const CUT: [f64; 3] = [255.0, 222.0, 95.0];
/// The colors of problems and of places
const MARKS: [[u8; 3]; 2] = [[220, 15, 35], [170, 0, 160]];

/// What the judge says about the picture of a seed
#[derive(Clone, Debug, Default)]
pub struct PictureVerdict {
    /// What is wrong
    pub faults: Vec<String>,
    /// Whether the random numbers gave no solids
    pub is_unbuilt: bool,
    /// Whether it was refused for a reason that is true
    pub is_refused: bool,
    /// How many pixels were compared
    pub pixels: usize,
    /// How many of them show nothing
    pub empty: usize,
    /// How many of them show a cut through material
    pub cut: usize,
    /// How many were too close to an edge
    pub unclear: usize,
}

/// What a ray meets first
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Met {
    Nothing,
    Surface,
    Material,
    /// A face that lies in the plane of the cut, on which either answer is right
    Plane,
}

/// The corners of all triangles of a solid
struct Facets(Vec<[V3; 3]>);

impl Facets {
    fn of(s: &Solid) -> Self {
        let corners: Vec<V3> = s.corners().iter().map(|c| s.points()[*c]).collect();
        Self(corners.as_chunks().0.to_vec())
    }

    /// How far along each crossing with the line from `o` is
    fn crossings(&self, o: V3, way: V3) -> impl Iterator<Item = f64> + '_ {
        self.0.iter().filter_map(move |[a, b, c]| {
            let (u, v) = (*b - *a, *c - *a);
            let across = way.cross(v);
            let spread = u.dot(across);
            if spread == 0.0 {
                return None;
            }
            let from = o - *a;
            let first = from.dot(across) / spread;
            let turned = from.cross(u);
            let second = way.dot(turned) / spread;
            let is_in = first >= 0.0 && second >= 0.0 && first + second <= 1.0;
            is_in.then(|| v.dot(turned) / spread)
        })
    }
}

/// Where the points of a view are, taken from where four of them show
struct Seen {
    view: View,
    right: V3,
    up: V3,
    toward: V3,
    origin: [f64; 2],
    scale: f64,
}

impl Seen {
    fn through(pane: &Pane) -> Self {
        let origin = pane.pixel_of(v3(0.0, 0.0, 0.0));
        let scale = pane.scale();
        let units = [v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0)];
        let [x, y, z] = units.map(|unit| {
            let at = pane.pixel_of(unit);
            [(at[0] - origin[0]) / scale, (origin[1] - at[1]) / scale]
        });
        let (right, up) = (v3(x[0], y[0], z[0]), v3(x[1], y[1], z[1]));
        Self {
            view: pane.view(),
            right,
            up,
            toward: right.cross(up),
            origin,
            scale,
        }
    }

    fn met(&self, solids: &[Facets], [x, y]: [f64; 2]) -> Met {
        let o = self.right * ((x - self.origin[0]) / self.scale)
            + self.up * ((self.origin[1] - y) / self.scale);
        // how far along the ray the plane of a cut is
        let plane = match self.view {
            View::Cut(c) | View::Opened(c) => {
                (c.through() - o).dot(c.away()) / c.away().dot(self.toward)
            }
            _ => f64::INFINITY,
        };
        let near = 1.0 / self.scale;
        let mut met = Met::Nothing;
        for s in solids {
            let (kept, gone): (Vec<f64>, Vec<f64>) =
                s.crossings(o, self.toward).partition(|far| *far < plane);
            let is_in_plane = |far: &f64| f64::abs(far - plane) < near;
            if kept.iter().chain(&gone).any(is_in_plane) {
                return Met::Plane;
            }
            if gone.len() % 2 == 1 {
                return Met::Material;
            }
            if !kept.is_empty() {
                met = Met::Surface;
            }
        }
        met
    }

    /// What is at a pixel, or nothing to compare with if it is close to an edge
    fn clearly_met(&self, solids: &[Facets], [x, y]: [f64; 2]) -> Option<Met> {
        const SLANT: f64 = 0.75 * AWAY;
        const AROUND: [[f64; 2]; 10] = [
            [AWAY, 0.0],
            [-AWAY, 0.0],
            [0.0, AWAY],
            [0.0, -AWAY],
            [SLANT, SLANT],
            [SLANT, -SLANT],
            [-SLANT, SLANT],
            [-SLANT, -SLANT],
            [1.0, 1.0],
            [-1.0, -1.0],
        ];
        let here = self.met(solids, [x, y]);
        if here == Met::Plane {
            return None;
        }
        let is_same = |[dx, dy]: [f64; 2]| self.met(solids, [x + dx, y + dy]) == here;
        AROUND.into_iter().all(is_same).then_some(here)
    }
}

/// The part of a view that the solids take, from its lowest to its highest x and y
fn window(pane: &Pane, solids: &[&Solid]) -> Option<[[f64; 2]; 2]> {
    let (mut low, mut high) = ([f64::MAX; 2], [f64::MIN; 2]);
    for p in solids.iter().flat_map(|s| s.points().iter()) {
        let at = pane.pixel_of(*p);
        low = [low[0].min(at[0]), low[1].min(at[1])];
        high = [high[0].max(at[0]), high[1].max(at[1])];
    }
    // a close view shows only some of them
    let [left, top] = [pane.left() as f64, pane.top() as f64];
    let [right, bottom] = [left + pane.width() as f64, top + pane.height() as f64];
    let low = [low[0].max(left + RULER), low[1].max(top + BORDER)];
    let high = [high[0].min(right - BORDER), high[1].min(bottom - RULER)];
    (low[0] < high[0] && low[1] < high[1]).then_some([low, high])
}

/// Draws the picture of a seed and compares it with rays
pub fn picture_judge(family: Pictured, seed: u64) -> PictureVerdict {
    let mut v = PictureVerdict::default();
    let made = family
        .pair(seed)
        .and_then(|case| Ok((case, family.sheet(seed)?)));
    let Ok((case, sheet)) = made else {
        v.is_unbuilt = true;
        return v;
    };
    let solids = [&case.p, &case.q];
    match sheet.draw() {
        Ok(_) if family == Pictured::Broken => {}
        Ok(drawing) => {
            v.compare_overlap(&drawing, solids);
            v.compare_pixels(family, &drawing, solids, &mut Dice::new(seed + (2 << 32)));
        }
        Err(SheetError::CutMisses(cut)) => {
            v.is_refused = true;
            let goes_through = |s: &&Solid| {
                let past = |p: &V3| (*p - cut.through()).dot(cut.away());
                let is_beside = |side: f64| s.points().iter().any(|p| past(p) * side > 1e-3);
                is_beside(1.0) && is_beside(-1.0)
            };
            if solids.iter().any(goes_through) {
                v.faults.push("a cut through material is refused".into());
            }
        }
        Err(e) => v.faults.push(format!("refused: {e}")),
    }
    v
}

impl PictureVerdict {
    fn compare_pixels(
        &mut self,
        family: Pictured,
        drawing: &Drawing,
        solids: [&Solid; 2],
        d: &mut Dice,
    ) {
        let facets = solids.map(Facets::of);
        for pane in &drawing.panes {
            let seen = Seen::through(pane);
            let Some([low, high]) = window(pane, &solids) else {
                continue;
            };
            for _ in 0..LOOKS {
                let [x, y] = [0, 1].map(|k| d.between(low[k], high[k]).floor());
                let Some(met) = seen.clearly_met(&facets, [x + 0.5, y + 0.5]) else {
                    self.unclear += 1;
                    continue;
                };
                if let Some(fault) = self.fault_at(family, drawing, met, [x as usize, y as usize]) {
                    let view = pane.view();
                    self.faults
                        .push(format!("{fault} at {x}, {y} of the view {view:?}"));
                    break;
                }
            }
        }
    }

    fn fault_at(
        &mut self,
        family: Pictured,
        drawing: &Drawing,
        met: Met,
        [x, y]: [usize; 2],
    ) -> Option<&'static str> {
        const REACH: usize = AWAY as usize;
        let square = || {
            (y - REACH..=y + REACH).flat_map(|y| {
                (x - REACH..=x + REACH).filter_map(move |x| drawing.picture.pixel(x, y))
            })
        };
        // the whole square shows the same, but for hatching, outlines that cross, and marks
        let is_seen = |looks: fn(Color) -> bool| {
            let right = square().filter(|c| looks(*c)).count();
            8 * right >= square().count()
        };
        self.pixels += 1;
        let fault = match met {
            Met::Plane => None,
            Met::Nothing => {
                self.empty += 1;
                // a bed and marks of places lie beside the solids
                let is_bare = matches!(family, Pictured::Whole | Pictured::Cut);
                (is_bare && !is_seen(is_paper)).then_some("something shows beside the solids")
            }
            Met::Surface => (!is_seen(|c| !is_paper(c) && !is_cut(c) && !is_mark(c)))
                .then_some("a solid does not show"),
            Met::Material => {
                self.cut += 1;
                // what two solids share is red
                (!is_seen(|c| is_cut(c) || is_red(c)))
                    .then_some("a cut through material does not show")
            }
        };
        if fault.is_some() && square().any(is_mark) {
            self.unclear += 1;
            return None;
        }
        fault
    }

    /// Compares the marked overlap with the common solid that the kernel gives
    fn compare_overlap(&mut self, drawing: &Drawing, [p, q]: [&Solid; 2]) {
        let (a, b) = (p.bounds(), q.bounds());
        let window = a.high.low(b.high) - a.low.high(b.low);
        // rays of the search stand no farther apart
        let step = window.x.max(window.y).max(window.z) / 100.0;
        let fault = match (p.intersect(q), &drawing.overlaps[..]) {
            (Err(_), []) => None,
            // the kernel refuses common solids that are too thin to have a shape
            (Err(_), [o, ..]) => {
                (o.volume > 1e-3).then(|| format!("an overlap of {} mm³ is not there", o.volume))
            }
            (Ok(s), marked) => {
                // less than the radius of a ball that fits in
                let (volume, thick) = (s.volume(), s.volume() / s.area());
                match marked {
                    [] => (thick > f64::max(0.1, 2.0 * step))
                        .then(|| format!("an overlap of {volume} mm³ is missing")),
                    [o, ..] => {
                        let slack = volume * 4.0 * step / thick;
                        let off = (o.volume - volume).abs();
                        (thick > 4.0 * step && off > slack)
                            .then(|| format!("an overlap of {volume} mm³ is given as {}", o.volume))
                    }
                }
            }
        };
        self.faults.extend(fault);
    }
}

/// White, or the light gray of a grid
fn is_paper(c: Color) -> bool {
    c.red >= 225 && c.green >= 225 && c.blue >= 225
}

/// The yellow of a cut in any light
fn is_cut(c: Color) -> bool {
    let [red, green, blue] = [c.red, c.green, c.blue].map(f64::from);
    let light = red / CUT[0];
    red > 100.0 && f64::abs(green - light * CUT[1]) < 4.0 && f64::abs(blue - light * CUT[2]) < 4.0
}

fn is_red(c: Color) -> bool {
    i16::from(c.red) > i16::from(c.green) + 80 && !is_cut(c)
}

/// The colors of the lines and words that name a problem or a place
fn is_mark(c: Color) -> bool {
    MARKS.contains(&[c.red, c.green, c.blue])
}
