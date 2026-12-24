//! Prisms that twist, taper and change their size on the way up

use std::f64::consts::PI;

use super::error::SweepError;
use super::laws::Motion;
use super::outline::SweepOutline;
use super::rings::{RingEnds, Rings, check_walls};
use super::{Section, extrude, loft};
use crate::affine::Affine;
use crate::budget::step;
use crate::error::{ShapeError, ShapeErrorKind::TooFine};
use crate::ids::PointId;
use crate::profile::{FacetCounts, Profile, facets_apart, loops_meet};
use crate::solid::Solid;
use crate::tolerance::{MOST_POINTS, REACH, SPECK, Tolerance, is_off, whole_steps};
use crate::trig::tan;
use crate::vector::{ORIGIN, v3};

/// How the end size of a prism is reached
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScaleLaw {
    /// At an even rate
    #[default]
    Linear,
    /// Slowly at both ends, with straight walls there
    SCurve,
}

impl ScaleLaw {
    /// How far a value from 0 to 1 has come along the law
    fn at(self, t: f64) -> f64 {
        match self {
            Self::Linear => t,
            Self::SCurve => t * t * (3.0 - 2.0 * t),
        }
    }

    /// How fast points `reach` from the origin move and how sharply their way bends while the size
    /// changes, in mm for the whole way
    fn motion(self, reach: f64, end_scale: f64) -> Motion {
        let change = reach * (1.0 - end_scale).abs();
        match self {
            Self::Linear => Motion {
                rate: change,
                bend: 0.0,
            },
            Self::SCurve => Motion {
                rate: 1.5 * change,
                bend: 6.0 * change,
            },
        }
    }
}

/// What `extrude_shaped` does on the way up
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExtrudeOptions {
    /// Turn over the whole height in degrees, counterclockwise seen from the end
    pub twist: f64,
    /// Size of the end compared with the start
    pub end_scale: f64,
    /// How that size is reached
    pub law: ScaleLaw,
    /// Degrees by which every wall leans into the material. Negative values widen the shape
    pub taper: f64,
    /// Length on the other side of the sketch plane. Taper, twist and scale start from the lower end
    pub back: f64,
    /// How closely facets follow the surface
    pub tolerance: Tolerance,
}

impl Default for ExtrudeOptions {
    fn default() -> Self {
        Self {
            twist: 0.0,
            end_scale: 1.0,
            law: ScaleLaw::Linear,
            taper: 0.0,
            back: 0.0,
            tolerance: Tolerance::STANDARD,
        }
    }
}

impl ExtrudeOptions {
    /// Whether every height stays inside of the outline at the start
    pub(crate) fn stays_inside(&self) -> bool {
        self.twist == 0.0 && self.end_scale == 1.0 && self.taper >= 0.0
    }

    fn check(&self, height: f64) -> Result<(), SweepError> {
        let is_length = height.abs() > SPECK && height.abs() <= REACH;
        let is_size = self.end_scale > 0.0 && self.end_scale <= 1e3;
        if !is_length || !(0.0..=REACH).contains(&self.back) || !is_size {
            return Err(SweepError::BadSize);
        }
        let is_angle = self.twist.abs() <= 36_000.0 && self.taper.abs() < 89.0;
        if is_angle {
            Ok(())
        } else {
            Err(SweepError::BadAngle)
        }
    }
}

/// The profile at one height
struct Floor {
    place: Affine,
    /// How far its edges have moved into the material
    inset: f64,
}

/// The rings of a shaped prism, and the triangles of its two ends
struct ShapedRings {
    rings: Rings,
    first: Vec<[PointId; 3]>,
    last: Vec<[PointId; 3]>,
}

impl ShapedRings {
    fn new(p: &Profile, facets: &FacetCounts, floors: &[Floor]) -> Result<Self, ShapeError> {
        let mut flat = p.region_with(facets)?;
        let first = flat.triangles()?;
        let mut rings = Rings {
            outline: flat.outline(),
            places: Vec::with_capacity(floors.len()),
        };
        let mut is_tapered = false;
        check_walls(rings.outline.iter().sum(), floors.len() - 1)?;
        for f in floors {
            step(flat.point_count())?;
            // only a leaning wall has an inset
            is_tapered = f.inset != 0.0;
            if is_tapered {
                flat = p.inset(f.inset)?.region_with(facets)?;
            }
            rings.places.push(flat.placed(f.place));
        }
        // without an inset both ends are the same, and large ones take a while to triangulate
        let last = if is_tapered {
            flat.triangles()?
        } else {
            first.clone()
        };
        Ok(Self { rings, first, last })
    }
}

/// Prism from the x-y plane to `height` that may twist, taper and change its size
///
/// The twist and the scale are centered on the sketch origin. A taper needs a profile that
/// [`Profile::inset`] can shrink that far
pub fn extrude_shaped(
    profile: &Profile,
    height: f64,
    options: &ExtrudeOptions,
) -> Result<Solid, SweepError> {
    options.check(height)?;
    let &ExtrudeOptions {
        twist,
        end_scale,
        law,
        taper,
        back,
        tolerance,
    } = options;
    let whole = height.abs() + back;
    let up = height.signum();
    let lean = if taper == 0.0 {
        0.0
    } else {
        tan(taper * PI / 180.0)
    };
    let reach_of = |p: &Profile| -> Result<f64, ShapeError> {
        Ok(SweepOutline::still(&p.region(tolerance)?).reach)
    };
    let end = if lean == 0.0 {
        profile.clone()
    } else {
        profile.inset(whole * lean)?
    };
    let (reach, end_reach) = (reach_of(profile)?, reach_of(&end)?);
    let largest = end_scale.max(1.0);
    let radians = twist.abs() * PI / 180.0;
    let mut motion = law.motion(reach.max(end_reach), end_scale);
    motion.rate += (reach - end_reach).abs();
    let steps = tolerance.wall_steps(reach.max(end_reach * end_scale), radians, motion);
    if steps > MOST_POINTS {
        return Err(TooFine.into());
    }
    // a straight edge that turns by one step bulges by a quarter of its end's way
    let longest = if radians == 0.0 {
        REACH * 4.0
    } else {
        4.0 * tolerance.chord / (radians / steps as f64) / largest
    };
    let facets = profile.facets_split(tolerance.shrunk(largest), longest);
    let floors: Vec<Floor> = (0..=steps)
        .map(|k| {
            let t = k as f64 / steps as f64;
            let size = 1.0 + (end_scale - 1.0) * law.at(t);
            let lift = up * (whole * t - back);
            Floor {
                place: Affine::turn_z(twist * t)
                    .then(Affine::scale(size, size, 1.0, ORIGIN))
                    .then(Affine::shift(v3(0.0, 0.0, lift))),
                inset: whole * lean * t,
            }
        })
        .collect();
    let ShapedRings { rings, first, last } = facets_apart(
        || loops_meet(profile.loops()),
        |times| ShapedRings::new(profile, &profile.finer(&facets, times), &floors),
    )?;
    rings.solid(&RingEnds::Capped { first, last })
}

/// Prism from the x-y plane to `height` with a flat bevel of 45 degrees along all edges of both ends
///
/// The profile has to survive [`Profile::inset`] by the bevel. A bevel of 0 gives a plain prism. One
/// that is negative, too small to see or too large for the height fails with `TooLarge`
pub fn extrude_beveled(
    profile: &Profile,
    height: f64,
    bevel: f64,
    tolerance: Tolerance,
) -> Result<Solid, SweepError> {
    if is_off(bevel) && height > 0.0 {
        return Ok(extrude(profile, height, tolerance)?);
    }
    let has_room = bevel > SPECK && height > 2.0 * bevel + SPECK;
    if !has_room {
        return Err(SweepError::TooLarge);
    }
    let small = profile.inset(bevel)?;
    let sections = [
        Section::at_height(small.clone(), 0.0),
        Section::at_height(profile.clone(), bevel),
        Section::at_height(profile.clone(), height - bevel),
        Section::at_height(small, height),
    ];
    Ok(loft(&sections, tolerance)?)
}

impl Profile {
    /// Facet counts with every curve cut into pieces no longer than `most`
    fn facets_split(&self, tolerance: Tolerance, most: f64) -> FacetCounts {
        let mut counts = self.facets(tolerance);
        for (own, l) in counts.iter_mut().zip(self.loops()) {
            for (n, c) in own.iter_mut().zip(l.curves()) {
                *n = whole_steps((c.length() / most - 1e-9).ceil()).max(*n);
            }
        }
        counts
    }
}
