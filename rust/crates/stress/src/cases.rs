//! Families of hard pairs of solids

use bloodcad_kernel::{
    Affine, Affine2, BoxPosition, Loop, ORIGIN, Profile, RectanglePosition, RingOptions,
    RoundOptions, Section, ShapeError, ShapeErrorKind, Solid, Tolerance, V3, block, cylinder,
    extrude, loft, sphere, torus, v2, v3,
};

use crate::dice::Dice;

/// A family of hard inputs
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    /// Random shapes at random angles
    Mixed,
    /// Blocks on a common grid that is turned, so shared faces agree only up to rounding
    TurnedGrid,
    /// Faces 1e-3 to 1e-13 mm apart
    NearlyFlush,
    /// Contact at a corner, along an edge, on a face, and between curved shapes
    Touching,
    /// Needles, sheets and wedges down to a micron or a thousandth of a degree
    Thin,
    /// Round shapes that share an axis, a radius or a center
    Curved,
    /// The same shape moved or turned by almost nothing
    Echo,
    /// Tiny and huge shapes, and shapes far from the origin
    Scale,
    /// Blocks that meet in one corner from all sides, against others that miss them by almost
    /// nothing
    Corner,
}

impl Family {
    /// All of them
    pub const ALL: [Self; 9] = [
        Self::Mixed,
        Self::TurnedGrid,
        Self::NearlyFlush,
        Self::Touching,
        Self::Thin,
        Self::Curved,
        Self::Echo,
        Self::Scale,
        Self::Corner,
    ];

    /// The word for it on the command line
    pub fn name(self) -> &'static str {
        match self {
            Self::Mixed => "mixed",
            Self::TurnedGrid => "turned-grid",
            Self::NearlyFlush => "nearly-flush",
            Self::Touching => "touching",
            Self::Thin => "thin",
            Self::Curved => "curved",
            Self::Echo => "echo",
            Self::Scale => "scale",
            Self::Corner => "corner",
        }
    }
}

/// Two solids for a Boolean
#[derive(Clone, Debug)]
pub struct Case {
    /// The first solid
    pub p: Solid,
    /// The second one, which is the tool of a cut
    pub q: Solid,
}

impl Case {
    fn moved(self, by: Affine) -> Result<Self, ShapeError> {
        Ok(Self {
            p: self.p.moved(by)?,
            q: self.q.moved(by)?,
        })
    }

    /// Straight solids have exact planes, and turned ones only nearly, so half of the cases are
    /// turned
    fn sometimes_moved(self, d: &mut Dice, by: Affine) -> Result<Self, ShapeError> {
        if d.one_in(2) {
            Ok(self)
        } else {
            self.moved(by)
        }
    }

    /// The case of a seed
    pub fn build(family: Family, seed: u64) -> Result<Self, ShapeError> {
        let mut d = Dice::new(seed);
        let around = d.place(20.0);
        match family {
            Family::Mixed => {
                let p = some_shape(&mut d)?;
                let q = some_shape(&mut d)?;
                let q = q.moved(d.place(4.0))?;
                Ok(Self { p, q })
            }
            Family::TurnedGrid => {
                let p = grid_shape(&mut d, 1 + seed % 3)?;
                let q = grid_shape(&mut d, 1)?;
                Self { p, q }.moved(around)
            }
            Family::NearlyFlush => {
                // blocks that would share faces, then a tiny offset per axis
                let gap = d.tiny_shift(-13.0, -3.0);
                let p = grid_shape(&mut d, 1 + seed % 2)?;
                let q = grid_shape(&mut d, 1)?.moved(Affine::shift(gap))?;
                Self { p, q }.sometimes_moved(&mut d, around)
            }
            Family::Touching => touching(&mut d)?.sometimes_moved(&mut d, around),
            Family::Thin => thin(&mut d),
            Family::Curved => curved(&mut d)?.sometimes_moved(&mut d, around),
            Family::Echo => {
                let p = some_shape(&mut d)?;
                let p = p.moved(d.turn())?;
                let nudge = if d.one_in(3) {
                    Affine::IDENTITY
                } else {
                    let turn = Affine::turn_z(d.sign() * d.tiny(-12.0, 0.0));
                    let reach = d.tiny(-13.0, -1.0);
                    turn.then(Affine::shift(d.shift(reach)))
                };
                let q = p.moved(nudge)?;
                Ok(Self { p, q })
            }
            Family::Scale => {
                let size = d.tiny(-1.0, 2.5);
                let reach = d.tiny(0.0, 4.0);
                let far = d.shift(reach);
                let grow = Affine::scale(size, size, size, ORIGIN).then(Affine::shift(far));
                let p = some_shape(&mut d)?;
                let q = some_shape(&mut d)?;
                let q = q.moved(d.place(4.0))?;
                Self { p, q }.moved(grow)
            }
            Family::Corner => {
                let p = cells(MANY_SIDED[d.row(MANY_SIDED.len())], ORIGIN)?;
                let miss = d.tiny_shift(-8.0, -5.5);
                let q = cells(1 + d.pick(255), miss)?;
                Self { p, q }.sometimes_moved(&mut d, around)
            }
        }
    }
}

/// A block around a point
pub(crate) fn block_at(size: V3, at: V3) -> Result<Solid, ShapeError> {
    block(size, BoxPosition::Center(at))
}

fn rings(tolerance: Tolerance) -> RingOptions {
    RingOptions {
        tolerance,
        ..RingOptions::default()
    }
}

fn rounds(tolerance: Tolerance) -> RoundOptions {
    RoundOptions {
        tolerance,
        ..RoundOptions::default()
    }
}

/// An edge profile with an inside corner and a hole
fn bracket(height: f64) -> Result<Solid, ShapeError> {
    let outline = Loop::polygon(&[
        v2(-3.0, -3.0),
        v2(3.0, -3.0),
        v2(3.0, -1.0),
        v2(0.0, -1.0),
        v2(0.0, 3.0),
        v2(-3.0, 3.0),
    ])?;
    let hole = Loop::circle(0.8)?.moved(Affine2::shift(-1.5, -1.5))?;
    extrude(
        &Profile::with_holes(outline, vec![hole])?,
        height,
        Tolerance::new(0.02, 20.0)?,
    )
}

fn rounded(width: f64, height: f64, radius: f64) -> Result<Profile, ShapeError> {
    Profile::new(Loop::rounded_rectangle(
        width,
        height,
        radius,
        RectanglePosition::default(),
    )?)
}

fn some_shape(d: &mut Dice) -> Result<Solid, ShapeError> {
    let t = Tolerance::new(0.05, d.between(8.0, 30.0))?;
    match d.pick(6) {
        0 => sphere(d.between(2.0, 5.0), rings(t)),
        1 => {
            let ring = d.between(3.5, 6.0);
            torus(ring, d.between(1.0, 3.0), rings(t))
        }
        2 => {
            let radius = d.between(1.0, 4.0);
            cylinder(radius, d.between(1.0, 9.0), rounds(t))
        }
        3 => bracket(d.between(1.0, 5.0)),
        4 => {
            let low = rounded(7.0, 5.0, d.between(0.5, 2.0))?;
            let high = rounded(4.0, 6.0, d.between(0.5, 1.8))?;
            loft(
                &[Section::at_height(low, -2.0), Section::at_height(high, 3.0)],
                t,
            )
        }
        _ => {
            let mut one = || d.between(1.0, 8.0);
            let (x, y, z) = (one(), one(), one());
            block_at(v3(x, y, z), ORIGIN)
        }
    }
}

/// The fillings of the eight cells around a point where they leave no way out of their corner
const MANY_SIDED: [u64; 8] = [118, 124, 185, 188, 217, 218, 229, 230];

/// The cells of 1 mm around a point whose bits are set. Bits 1, 2 and 4 of a cell's number pick its
/// side
fn cells(full: u64, by: V3) -> Result<Solid, ShapeError> {
    let side = |k: u64, bit: u32| (k >> bit & 1) as f64 - 0.5;
    joined((0..8).filter(|k| full >> k & 1 == 1).map(|k| {
        block_at(
            v3(1.0, 1.0, 1.0),
            v3(side(k, 0), side(k, 1), side(k, 2)) + by,
        )
    }))
}

/// All of them joined, one after the other
fn joined(
    mut solids: impl Iterator<Item = Result<Solid, ShapeError>>,
) -> Result<Solid, ShapeError> {
    let first = solids
        .next()
        .ok_or(ShapeError::from(ShapeErrorKind::Nothing))??;
    solids.try_fold(first, |all, next| all.union(&next?))
}

/// Blocks with whole coordinates, joined one after the other
fn grid_shape(d: &mut Dice, blocks: u64) -> Result<Solid, ShapeError> {
    joined((0..blocks).map(|_| {
        let mut three = |least: u64| {
            let mut one = || (least + d.pick(4)) as f64;
            let (x, y, z) = (one(), one(), one());
            v3(x, y, z)
        };
        let size = three(1);
        let low = three(0);
        block_at(
            size,
            v3(
                low.x + size.x / 2.0,
                low.y + size.y / 2.0,
                low.z + size.z / 2.0,
            ),
        )
    }))
}

fn touching(d: &mut Dice) -> Result<Case, ShapeError> {
    let t = Tolerance::new(0.05, 15.0)?;
    let a = block_at(v3(4.0, 4.0, 4.0), ORIGIN)?;
    let (p, q) = match d.pick(7) {
        // corner on corner
        0 => (a, block_at(v3(2.0, 2.0, 2.0), v3(3.0, 3.0, 3.0))?),
        // edge on edge, shifted along it
        1 => (
            a,
            block_at(v3(2.0, 2.0, 2.0), v3(3.0, 3.0, d.between(-2.5, 2.5)))?,
        ),
        // face on face
        2 => {
            let y = d.between(-3.0, 3.0);
            (
                a,
                block_at(v3(2.0, 3.0, 5.0), v3(3.0, y, d.between(-3.0, 3.0)))?,
            )
        }
        // an edge that rests on a face
        3 => {
            let at = v3(0.0, d.between(-2.0, 2.0), 2.0 + 1.5 * 2f64.sqrt());
            let turned = block_at(v3(3.0, 3.0, 3.0), ORIGIN)?.moved(Affine::turn_y(45.0))?;
            (a, turned.moved(Affine::shift(at))?)
        }
        // a ball that rests on a face
        4 => {
            let x = d.between(-1.0, 1.0);
            let at = v3(x, d.between(-1.0, 1.0), 4.0);
            (a, sphere(2.0, rings(t))?.moved(Affine::shift(at))?)
        }
        // two balls pole to pole
        5 => (
            sphere(2.0, rings(t))?,
            sphere(3.0, rings(t))?.moved(Affine::shift(v3(0.0, 0.0, 5.0)))?,
        ),
        // two parallel cylinders side by side
        _ => {
            let at = v3(3.0, 0.0, d.between(-1.0, 1.0));
            (
                cylinder(2.0, 4.0, rounds(t))?,
                cylinder(1.0, 6.0, rounds(t))?.moved(Affine::shift(at))?,
            )
        }
    };
    Ok(Case { p, q })
}

fn thin(d: &mut Dice) -> Result<Case, ShapeError> {
    let host = some_shape(d)?;
    let width = d.tiny(-3.0, -0.5);
    let tool = match d.pick(3) {
        0 => block_at(v3(width, width, 20.0), ORIGIN)?,
        1 => block_at(v3(20.0, 20.0, width), ORIGIN)?,
        _ => {
            // a wedge whose angle can fall to about a thousandth of a degree
            let rise = 10.0 * d.tiny(-4.0, -1.0);
            let side = Loop::polygon(&[v2(-5.0, 0.0), v2(5.0, -rise), v2(5.0, rise)])?;
            extrude(&Profile::new(side)?, 9.0, Tolerance::STANDARD)?
                .moved(Affine::shift(v3(0.0, 0.0, -4.5)))?
        }
    };
    let place = if d.one_in(3) {
        Affine::shift(d.shift(2.0))
    } else {
        d.place(2.0)
    };
    let tool = tool.moved(place)?;
    Ok(if d.one_in(2) {
        Case { p: host, q: tool }
    } else {
        Case { p: tool, q: host }
    })
}

fn curved(d: &mut Dice) -> Result<Case, ShapeError> {
    let t = Tolerance::new(0.02, 12.0)?;
    let r = d.between(1.5, 4.0);
    let up = |z: f64| Affine::shift(v3(0.0, 0.0, z));
    let bar = |height: f64| cylinder(r, height, rounds(t));
    let (p, q) = match d.pick(7) {
        // same axis and radius, one longer than the other
        0 => (bar(4.0)?, bar(6.0)?.moved(up(-1.0))?),
        // same axis and radius with the facets turned against each other
        1 => {
            let turn = Affine::turn_z(d.between(0.0, 90.0));
            (bar(4.0)?, bar(6.0)?.moved(turn)?.moved(up(1.0))?)
        }
        // equal pipes that cross at a right angle
        2 => (
            bar(12.0)?.moved(up(-6.0))?,
            bar(12.0)?.moved(up(-6.0))?.moved(Affine::turn_x(90.0))?,
        ),
        // a rod that just fills a ring
        3 => (torus(r + 1.0, 1.0, rings(t))?, bar(5.0)?.moved(up(-2.5))?),
        // balls with one center, turned
        4 => (sphere(r, rings(t))?, sphere(r, rings(t))?.moved(d.turn())?),
        // a ball in the mouth of a pipe with the same radius
        5 => (bar(5.0)?, sphere(r, rings(t))?.moved(up(5.0))?),
        // crossing rings
        _ => (
            torus(r + 1.0, 1.0, rings(t))?,
            torus(r + 1.0, 1.0, rings(t))?.moved(Affine::turn_x(90.0))?,
        ),
    };
    Ok(Case { p, q })
}
