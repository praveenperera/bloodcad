//! Vases, pipes and handles whose sides run on smooth curves from outline to outline

use feruscad_kernel::{
    Affine, CornerCut, Direction, Drawing, ExtrudeOptions, FreeSurface, GuidedLoftOptions,
    LoftCourse, LoftEnd, LoftOptions, Loop, ORIGIN, Profile, RectanglePosition, ScaleLaw, Section,
    Solid, SweepChange, SweepOptions, SweepStop, Tolerance, TurnOptions, V3, Wire, extrude_shaped,
    loft_shaped, sweep_between, v3,
};

use super::family::short;
use super::{Opening, WallCase, WallCaseError, WallWork};
use crate::dice::Dice;

/// The radius and the height of a vase, and its radii at the foot, the neck and the rim
pub(super) struct VaseSizes {
    pub r: f64,
    pub height: f64,
    pub foot: f64,
    pub neck: f64,
    pub rim: f64,
}

impl VaseSizes {
    /// The radii from the foot to the rim at these shares of the height
    fn rings(&self, shares: [f64; 4]) -> [(f64, f64); 4] {
        let sizes = [self.foot, self.r, self.neck, self.rim];
        std::array::from_fn(|i| (sizes[i], self.height * shares[i]))
    }

    /// A prism with soft corners that turns and changes its size
    pub fn twisted(&self, d: &mut Dice) -> Result<(Solid, String), WallCaseError> {
        let sides = 3 + d.pick(6) as usize;
        let sharp: Drawing = Profile::new(Loop::polysides(self.r, sides, 0.0)?)?.into();
        let round = CornerCut::Round(self.r * d.between(0.08, 0.3));
        let outline = sharp.cut_corners(round, |_| true).unwrap_or(sharp);
        let options = ExtrudeOptions {
            twist: d.between(-120.0, 120.0),
            end_scale: d.between(0.7, 1.4),
            law: ScaleLaw::SCurve,
            ..ExtrudeOptions::default()
        };
        let part = extrude_shaped(&outline.profiles()[0], self.height, &options)?;
        Ok((part, format!("twisted {sides} sides")))
    }

    /// A free surface, whose rim can flare
    pub fn free(&self, d: &mut Dice) -> Result<Solid, WallCaseError> {
        let flat = d.between(0.75, 1.0);
        let rings: Vec<Wire> = self
            .rings([0.0, 0.35, 0.8, 1.0])
            .iter()
            .map(|&(size, z)| oval_ring(size, flat, v3(0.0, 0.0, z)))
            .collect::<Result<_, _>>()?;
        let options = GuidedLoftOptions {
            bulge: self.r,
            ..GuidedLoftOptions::default()
        };
        Ok(FreeSurface::loft(&rings, &options)?.filled(Tolerance::STANDARD)?)
    }

    /// Lofted through rectangles with round corners
    pub fn lofted(&self, d: &mut Dice) -> Result<Solid, WallCaseError> {
        let mut sections = Vec::with_capacity(4);
        for (size, z) in self.rings([0.0, 0.35, 0.75, 1.0]) {
            let corner = size * d.between(0.3, 0.9);
            let depth = size * d.between(0.8, 1.0);
            let outline = Loop::rounded_rectangle(
                2.0 * size,
                2.0 * depth,
                corner.min(0.99 * depth),
                RectanglePosition::default(),
            )?;
            sections.push(Section::at_height(Profile::new(outline)?, z));
        }
        Ok(loft_shaped(&sections, &smooth_loft(self.r))?)
    }
}

fn smooth_loft(bulge: f64) -> LoftOptions {
    LoftOptions {
        course: LoftCourse::Smooth { bulge },
        ..LoftOptions::default()
    }
}

/// A level ellipse, `flat` times as deep as it is wide
fn oval_ring(size: f64, flat: f64, at: V3) -> Result<Wire, WallCaseError> {
    let options = TurnOptions {
        at,
        ..TurnOptions::default()
    };
    Ok(Wire::ellipse(size, flat * size, options)?)
}

/// A straight pipe from a round end to an oval one, open at both
pub(super) fn pipe(d: &mut Dice, wall: f64) -> Result<WallCase, WallCaseError> {
    let r = d.between(8.0, 30.0);
    let length = d.between(20.0, 100.0);
    let (rx, ry) = (r * d.between(0.35, 1.0), r * d.between(1.0, 2.2));
    let kind = d.pick(4);
    let round = Profile::new(Loop::circle(r)?)?;
    let oval = Profile::new(if kind == 3 {
        Loop::rounded_rectangle(2.0 * rx, 2.0 * ry, 0.98 * rx, RectanglePosition::default())?
    } else {
        Loop::ellipse(rx, ry)?
    })?;
    let (name, change) = match kind {
        0 => ("loft", None),
        1 => ("straight", Some(SweepChange::Straight)),
        2 => ("eased", Some(SweepChange::Eased)),
        _ => ("slot", Some(SweepChange::Eased)),
    };
    let part = if let Some(change) = change {
        let stops = [(round, 0.0), (oval, 1.0)].map(|(profile, at)| SweepStop { profile, at });
        let options = SweepOptions {
            up: Direction::Y,
            ..SweepOptions::default()
        };
        let way = Wire::line(ORIGIN, v3(0.0, 0.0, length))?;
        sweep_between(&stops, &way, change, &options)?
    } else {
        let sections = [(round, 0.0), (oval, length)].map(|(p, z)| Section::at_height(p, z));
        loft_shaped(&sections, &LoftOptions::default())?
    };
    let work = if d.one_in(2) {
        WallWork::Around
    } else {
        WallWork::Inside
    };
    Ok(WallCase {
        part,
        open: vec![
            Opening {
                at: ORIGIN,
                out: v3(0.0, 0.0, -1.0),
            },
            Opening {
                at: v3(0.0, 0.0, length),
                out: v3(0.0, 0.0, 1.0),
            },
        ],
        work,
        wall,
        cell: None,
        label: format!(
            "{name} r={} to {}x{} l={}",
            short(r),
            short(rx),
            short(ry),
            short(length)
        ),
    })
}

/// A grip lofted through ovals, with round ends or with one flat end
pub(super) fn handle(d: &mut Dice, wall: f64) -> Result<WallCase, WallCaseError> {
    let length = d.between(50.0, 130.0);
    let r = d.between(8.0, 18.0);
    let flat = d.between(0.6, 1.0);
    let bow = d.between(-8.0, 8.0);
    let sizes = [
        r * d.between(0.6, 1.0),
        r * d.between(0.9, 1.3),
        r * d.between(0.6, 1.1),
    ];
    let kind = d.pick(3);
    let spin = Affine::turn_z(d.between(0.0, 90.0));
    let (part, name) = if kind == 2 {
        // flat ends with a round along the edge
        let mut sections = Vec::with_capacity(3);
        for (size, share) in sizes.into_iter().zip([0.0, 1.0, 2.0]) {
            let oval = Profile::new(Loop::ellipse(size, flat * size)?)?;
            sections.push(Section::at_height(oval, length * share / 2.0));
        }
        let bar = loft_shaped(&sections, &smooth_loft(r))?;
        let edges = bar.edges_at(&[v3(sizes[0], 0.0, 0.0), v3(sizes[2], 0.0, length)])?;
        let soft = bar.fillet(&edges, r * d.between(0.1, 0.25), Tolerance::STANDARD)?;
        (soft, "soft ends")
    } else {
        let rings = [
            oval_ring(sizes[0], flat, v3(0.0, 0.0, length * 0.12))?,
            oval_ring(sizes[1], flat, v3(bow, 0.0, length * 0.5))?,
            oval_ring(sizes[2], flat, v3(0.0, 0.0, length * 0.88))?,
        ];
        let (start, name) = if kind == 0 {
            (LoftEnd::Round(ORIGIN), "domes")
        } else {
            (LoftEnd::Free, "one dome")
        };
        let options = GuidedLoftOptions {
            start,
            end: LoftEnd::Round(v3(0.0, 0.0, length)),
            bulge: r,
            ..GuidedLoftOptions::default()
        };
        let grip = FreeSurface::loft(&rings, &options)?.filled(Tolerance::STANDARD)?;
        (grip, name)
    };
    let foot = v3(0.0, 0.0, part.bounds().low.z);
    let (open, work) = if kind == 1 && d.one_in(2) {
        let open = Opening {
            at: spin.point(foot),
            out: v3(0.0, 0.0, -1.0),
        };
        let work = if d.one_in(3) {
            WallWork::Around
        } else {
            WallWork::Inside
        };
        (vec![open], work)
    } else {
        let work = match d.pick(4) {
            0 | 1 => WallWork::Inside,
            2 => WallWork::Grown,
            _ => WallWork::Shrunk,
        };
        (Vec::new(), work)
    };
    Ok(WallCase {
        part: part.moved(spin)?,
        open,
        work,
        wall,
        cell: None,
        label: format!(
            "{name} r={} l={} bow={} flat={flat:.2}",
            short(r),
            short(length),
            short(bow)
        ),
    })
}
