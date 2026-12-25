//! Textures over all of a turned face, from end to end

use std::f64::consts::TAU;

use feruscad_kernel::trig::atan2;
use feruscad_kernel::{
    Affine, Curve, DetailError, DetailErrorKind, Direction, Loop, Path, Profile, RoundOptions,
    ShapeError, Skin, Solid, Texture, TextureEnd, TextureOptions, TextureSpan, Tolerance, V2, V3,
    cylinder, revolve, v2, v3,
};

use super::super::{SkinVerdict, above, spot};
use super::{LaidTexture, Probes, Relief, Site, Turning, Unlaid, Waves, checked, refused};
use crate::dice::Dice;

/// How a curve around the axis ends, with the material on its left
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SideEnds {
    /// It is a ring
    Closed,
    /// It starts and ends on the axis
    Tips,
    /// It starts and ends in the flat ends of a part
    Flat,
}

/// A smooth curve around an axis
struct Side {
    curves: Vec<Curve>,
    ends: SideEnds,
}

/// A hollow from the lid down with a side of straight pieces
struct Hollow {
    solid: Solid,
    /// The least wall that it leaves, which may be thinner than a relief
    wall: f64,
    /// The deepest relief that leaves some of the lid, which is less where the side leans in over it
    rim: f64,
}

/// A path along one cubic curve or straight on
fn pieces(
    from: V2,
    draw: impl FnOnce(&mut Path) -> Result<(), ShapeError>,
) -> Result<Vec<Curve>, ShapeError> {
    let mut path = Path::start(from)?;
    draw(&mut path)?;
    Ok(path.curves().to_vec())
}

impl Side {
    fn new(turning: Turning, d: &mut Dice) -> Result<Self, ShapeError> {
        let (curves, ends) = match turning {
            Turning::Ring => {
                let (ring, tube) = (d.between(14.0, 25.0), d.between(4.0, 9.0));
                let points: Vec<V2> = (0..6)
                    .map(|k| {
                        let far = tube * d.between(0.85, 1.15);
                        spot(ring, far, TAU * f64::from(k) / 6.0)
                    })
                    .collect();
                let curves = Loop::through(&points)?.curves().to_vec();
                (curves, SideEnds::Closed)
            }
            Turning::Pod => {
                let (r, z) = (d.between(8.0, 25.0), d.between(-5.0, 5.0));
                let (low, high) = (d.between(-30.0, -10.0), d.between(10.0, 30.0));
                let (a, b) = (d.between(0.4, 0.8), d.between(0.4, 0.8));
                let curves = pieces(v2(0.0, low), |p| {
                    p.cubic_to(v2(a * r, low), v2(r, z + b * (low - z)), v2(r, z))?
                        .cubic_to(v2(r, z + b * (high - z)), v2(b * r, high), v2(0.0, high))?;
                    Ok(())
                })?;
                (curves, SideEnds::Tips)
            }
            Turning::Flush => {
                // upright at both ends, since a texture ends square to the side
                let (low, high) = (d.between(12.0, 22.0), d.between(12.0, 22.0));
                let first = v2(low, d.between(8.0, 16.0));
                let second = v2(high, d.between(18.0, 26.0));
                let curves = pieces(v2(low, 0.0), |p| {
                    p.cubic_to(first, second, v2(high, 34.0))?
                        .line_to(v2(high, 48.0))?;
                    Ok(())
                })?;
                (curves, SideEnds::Flat)
            }
            Turning::Vase | Turning::Bowl | Turning::Funnel => {
                let points: Vec<V2> = (1..5)
                    .map(|k| v2(d.between(12.0, 22.0), 12.0 * f64::from(k)))
                    .collect();
                let curves = pieces(v2(d.between(12.0, 22.0), 0.0), |p| {
                    p.through(&points)?;
                    Ok(())
                })?;
                (curves, SideEnds::Flat)
            }
        };
        Ok(Self { curves, ends })
    }

    fn first_point(&self) -> V2 {
        self.curves[0].from_point()
    }

    fn last_point(&self) -> V2 {
        self.curves[self.curves.len() - 1].to_point()
    }

    /// The largest bend along the curve or around the axis, towards the material or away from it, in
    /// 1 / mm
    fn sharpest(&self, inward: bool) -> f64 {
        const STEPS: u32 = 2000;
        let sign = if inward { 1.0 } else { -1.0 };
        let mut most = 0.0_f64;
        for c in &self.curves {
            for k in 0..STEPS {
                let share = |k: u32| f64::from(k) / f64::from(STEPS);
                let (from, to) = (share(k), share(k + 1));
                let (a, b) = (c.heading(from), c.heading(to));
                let (p, q) = (c.at(from), c.at(to));
                most = most.max(sign * atan2(a.cross(b), a.dot(b)) / (q - p).len());
                if p.x > 0.05 {
                    most = most.max(sign * a.y / p.x);
                }
            }
        }
        most
    }

    fn part(&self) -> Result<Solid, ShapeError> {
        let edge = if self.ends == SideEnds::Closed {
            Loop::from_curves(&self.curves)?
        } else {
            let (from, to) = (self.first_point(), self.last_point());
            let mut side = Path::from_curves(&self.curves)?;
            if self.ends == SideEnds::Flat {
                side.line_to(v2(0.0, to.y))?;
            }
            side.line_to(v2(0.0, from.y))?;
            side.close()?
        };
        revolve(&Profile::new(edge)?, 360.0, Tolerance::STANDARD)
    }

    fn hollow(&self, is_pointed: bool, d: &mut Dice) -> Result<Hollow, ShapeError> {
        let mut outer: Vec<V2> = self
            .curves
            .iter()
            .flat_map(|c| (0..50).map(|k| c.at(f64::from(k) / 50.0)))
            .collect();
        outer.push(self.last_point());
        let end = outer[outer.len() - 1];
        let before = outer[outer.len() - 2];
        let top = end.y;
        let mut inner: Vec<V2> = [6.0, 20.0, 34.0, top]
            .into_iter()
            .map(|z| {
                let near = outer.iter().rev().find(|p| (p.y - z).abs() < 1.0);
                v2(near.map_or(0.0, |p| p.x) - d.between(0.4, 6.0), z)
            })
            .collect();
        if is_pointed {
            let low = v2(d.between(1.0, 8.0), d.between(3.0, 30.0));
            inner = vec![low, v2(end.x - d.between(0.2, 3.0), top)];
        }
        let mut wall = f64::INFINITY;
        for pair in inner.windows(2) {
            let (a, along) = (pair[0], pair[1] - pair[0]);
            for &p in &outer {
                let share = ((p - a).dot(along) / along.dot(along)).clamp(0.0, 1.0);
                wall = wall.min((p - (a + along * share)).len());
            }
        }
        let last = inner[inner.len() - 1];
        let rim = (end.x - last.x) * (end - before).y / (end - before).len();
        let mut points = vec![v2(0.0, inner[0].y)];
        points.extend(inner);
        points.extend([v2(last.x, top + 1.0), v2(0.0, top + 1.0)]);
        let edge = Profile::new(Loop::polygon(&points)?)?;
        Ok(Hollow {
            solid: revolve(&edge, 360.0, Tolerance::STANDARD)?,
            wall,
            rim,
        })
    }

    /// A part with a narrow groove around it, close below its upper end
    fn grooved(&self, part: &Solid, d: &mut Dice) -> Result<Solid, ShapeError> {
        let (low, wide) = (d.between(36.0, 45.0), d.between(0.3, 2.0));
        let mut least = f64::INFINITY;
        for c in &self.curves {
            for k in 0..=50 {
                let p = c.at(f64::from(k) / 50.0);
                if p.y > low - 1.0 && p.y < low + wide + 1.0 {
                    least = least.min(p.x);
                }
            }
        }
        let ring = cylinder(60.0, wide, above(low))?;
        let core = cylinder(least - d.between(0.5, 2.0), 60.0, RoundOptions::default())?;
        part.cut(&ring.cut(&core)?)
    }
}

/// The highest point of a part along a direction
fn highest(s: &Solid, up: V3) -> f64 {
    s.points()
        .iter()
        .map(|p| p.dot(up))
        .fold(f64::NEG_INFINITY, f64::max)
}

/// A texture over all of a turned face
pub(super) struct WholeTexture {
    turning: Turning,
    side: Side,
    laid: LaidTexture,
    on: Skin,
    waves: Waves,
    copies: usize,
    /// The least wall behind the face
    wall: f64,
    /// From the axis of the sketch to the part
    place: Affine,
    /// How far along the curve the texture starts
    start: f64,
    dice: Dice,
    what: String,
}

impl WholeTexture {
    pub(super) fn new(turning: Turning, seed: u64) -> Result<Self, Unlaid> {
        let mut d = Dice::new(seed);
        let side = Side::new(turning, &mut d).map_err(Unlaid::no_case)?;
        let full = side.part().map_err(Unlaid::no_case)?;
        let is_hollow = matches!(turning, Turning::Bowl | Turning::Funnel);
        let (flat, wall) = if is_hollow {
            let hollow = side
                .hollow(turning == Turning::Funnel, &mut d)
                .map_err(Unlaid::no_case)?;
            // a hollow that comes out at the side leaves no bowl
            let left = full.cut(&hollow.solid).map_err(Unlaid::no_case)?;
            if hollow.wall < 0.2 {
                return Err(Unlaid::NoCase);
            }
            (left, hollow.wall.min(hollow.rim))
        } else if turning == Turning::Flush && d.one_in(2) {
            // the texture ends at a groove, and the face goes on behind it
            let grooved = side.grooved(&full, &mut d).map_err(Unlaid::no_case)?;
            (grooved, f64::INFINITY)
        } else {
            (full, f64::INFINITY)
        };
        let m = d.turn();
        let part = flat.moved(m).map_err(Unlaid::no_case)?;
        let waves = Waves::new(&mut d);
        let map = waves.map().map_err(Unlaid::no_case)?;
        let is_up = d.one_in(2) && !is_hollow;
        let relief = d.between(0.2, 1.5);
        let copies = 1 + d.row(6);
        let cell = d.between(0.3, 0.9);
        let chord = d.between(0.005, 0.05);
        let tolerance = Tolerance::new(chord, 8.0).map_err(Unlaid::no_case)?;
        let first = side.curves[0].trimmed(0.0, 0.4).map_err(Unlaid::no_case)?;
        let place = first.to_point();
        let on = Direction::new(m.vector(v3(0.0, 0.0, 1.0)))
            .map_err(DetailError::from)
            .and_then(|up| part.whole_skin_at(m.point(v3(place.x, 0.0, place.y)), up))
            .map_err(Unlaid::NoSkin)?;
        // a raised texture ends before the part does
        let gap = if turning == Turning::Vase && is_up {
            relief + 0.5
        } else {
            0.0
        };
        let is_open = (turning == Turning::Vase || is_hollow) && !is_up;
        let end = if is_open {
            TextureEnd::Open
        } else {
            TextureEnd::Inside
        };
        let options = TextureOptions {
            relief,
            cell,
            low: end,
            high: end,
            most_triangles: 1_000_000,
            ..TextureOptions::new(TextureSpan::Around(copies), on.length - 2.0 * gap)
        };
        let way = if is_up {
            Relief::Raised
        } else {
            Relief::Engraved
        };
        let start = if side.ends == SideEnds::Closed {
            let length = side.curves.iter().fold(0.0, |sum, c| sum + c.length());
            first.length() - 0.5 * length
        } else {
            gap
        };
        Ok(Self {
            what: format!(
                "{way:?} {options:?}, chord {chord}, from ({}, {}), wall {wall}",
                place.x, place.y
            ),
            turning,
            side,
            on: on.skin.clone(),
            laid: LaidTexture {
                part,
                map,
                on: Site::Face(Box::new(on.skin.clone())),
                relief: way,
                options,
                tolerance,
                chord,
            },
            waves,
            copies,
            wall,
            place: m,
            start,
            dice: d,
        })
    }

    pub(super) fn into_laid(self) -> LaidTexture {
        self.laid
    }

    fn is_hollow(&self) -> bool {
        matches!(self.turning, Turning::Bowl | Turning::Funnel)
    }

    /// Whether a refusal is right, as the surface folds under the relief or the wall is too thin
    fn is_rightly_refused(&self, e: &DetailError) -> bool {
        let relief = self.laid.options.relief;
        match e.kind {
            // the surface folds where it bends as sharply as the relief is deep
            DetailErrorKind::TooDeep => {
                relief * self.side.sharpest(self.laid.relief == Relief::Engraved) > 0.85
            }
            DetailErrorKind::OffFace => self.wall < relief + 0.05,
            _ => false,
        }
    }

    /// What the texture takes, summed up over the curve and around the axis, and the area below it
    fn taken(&self, t: &Texture) -> (f64, f64) {
        const STEPS: u32 = 300;
        const COLUMNS: u32 = 24;
        let height = self.laid.options.height;
        let (mut sum, mut area, mut way) = (0.0, 0.0, 0.0);
        for c in &self.side.curves {
            for k in 0..STEPS {
                let share = |k: u32| f64::from(k) / f64::from(STEPS);
                let (a, b) = (share(k), share(k + 1));
                let gap = (c.at(b) - c.at(a)).len();
                let (here, lead) = (c.at(0.5 * (a + b)), c.heading(0.5 * (a + b)));
                let (from, to) = (c.heading(a), c.heading(b));
                let turn = atan2(from.cross(to), from.dot(to));
                let v = (way + 0.5 * gap - self.start) / height;
                way += gap;
                if self.side.ends != SideEnds::Closed && !(0.0..=1.0).contains(&v) {
                    continue;
                }
                area += TAU * here.x * gap;
                for i in 0..COLUMNS {
                    let x = (f64::from(i) + 0.5) / f64::from(COLUMNS);
                    let h = self.laid.height(t, self.waves.at(x, v));
                    // (r + h way.y) (gap + h turn), summed up over the height
                    sum += TAU / f64::from(COLUMNS)
                        * (here.x * gap * h
                            + (lead.y * gap + here.x * turn) * h * h / 2.0
                            + lead.y * turn * h * h * h / 3.0);
                }
            }
        }
        (sum, area)
    }

    /// Compares what the texture takes with an integral over the exact curve
    pub(super) fn judge(mut self) -> SkinVerdict {
        let t = match self.laid.made() {
            Ok(t) => t,
            Err(e) if self.is_rightly_refused(&e) => {
                return SkinVerdict {
                    refused: Some(e),
                    ..SkinVerdict::default()
                };
            }
            Err(e) => return refused(e, &self.what),
        };
        let what = &self.what;
        let TextureOptions {
            relief,
            height,
            low,
            ..
        } = self.laid.options;
        let chord = self.laid.chord;
        let (sum, area) = self.taken(&t);
        // at an open or a flush end the part ends flat, and not square to its side
        let leans = low == TextureEnd::Open || self.turning == Turning::Flush;
        let rims = if leans {
            2.0 * TAU * 22.0 * relief * relief
        } else {
            0.0
        };
        let slack = area * (2.0 * chord + 0.012 + 0.03 * relief) + rims;
        let part = &self.laid.part;
        let mut v = checked(part, &t, sum, slack, what);
        if self.is_hollow() {
            // the rim gets thinner, but not lower
            let up = self.place.vector(v3(0.0, 0.0, 1.0));
            let lost = highest(part, up) - highest(&t.solid, up);
            if lost > 0.001 {
                v.faults.push(format!("{what} lowers the rim by {lost}"));
            }
        }
        // close to the axis the map blends into one height, and behind a thin wall lies the hollow
        let reach = 0.08 * relief + 2.0 * chord;
        if self.turning != Turning::Pod && self.wall > relief + reach {
            let probes = Probes {
                size: v2(self.on.turn_length().unwrap_or(0.0), height),
                reach,
                // the end of a part can lean below the floor
                edge: if leans { 3.0 * relief / height } else { 0.02 },
            };
            let copies = self.copies as f64;
            let over = |x: f64, y: f64| self.laid.height(&t, self.waves.at(copies * x, y));
            let faults = probes.look(&t, &self.on, &mut self.dice, what, over);
            v.faults.extend(faults);
        }
        v
    }
}
