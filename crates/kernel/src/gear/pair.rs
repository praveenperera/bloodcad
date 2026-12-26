//! Two gears that run together

use super::ring_fit::{RingFit, SLIP, thousandths};
use super::room::Room;
use super::{GearError, GearGeometry, GearKind, GearSpec, Teeth, positive};
use crate::affine::Affine;
use crate::motion::PartMove;
use crate::placement::Placement;
use crate::plane::{Axis, Direction};
use crate::trig::{cos, sin};
use crate::vector::v3;

/// How two gears run together
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GearMesh {
    /// The distance between the axes in mm
    pub center_distance: f64,
    /// The pressure angle in radians at which the teeth press on each other, in a cut across the
    /// axes
    pub working_angle: f64,
    /// The average number of teeth that touch, which should be at least 1.2
    pub contact: f64,
    /// How many modules shorter the teeth of the ring have to be, so that they do not run into the
    /// feet of the gear inside. Add it to [`GearSpec::tip_cut`](super::GearSpec::tip_cut) of the
    /// ring. It costs no contact. It is 0 if the teeth fit as they are or already end where the
    /// flanks of that gear do, or without a ring
    pub tip_cut: f64,
    /// What helps instead if the teeth of the ring have to keep their height: how many modules
    /// deeper the feet of the gear inside have to be. Add it to
    /// [`GearSpec::foot_relief`](super::GearSpec::foot_relief) of the first gear. It is 0 if the
    /// teeth fit as they are, or without a ring, and `None` if no foot makes enough room. With a
    /// wide gap it can be above 0 beside a `tip_cut` of 0, because short teeth still pass the foot
    /// a little closer than the flanks
    pub foot_relief: Option<f64>,
    /// The least way in mm between both gears over a whole turn, square to the teeth. It is the
    /// play between the flanks unless the corner of a tip passes a foot closer than that. It counts
    /// for smooth teeth, and facets can take the chord of their tolerance off on each side. With a
    /// `tip_cut` it counts for the ring with teeth that are so much shorter. It is a formula, and
    /// the [`check`](super::GearDrive::check) of a drive is the proof
    pub gap: f64,
    /// Where the second gear goes while the first stays at the origin
    pub place: Placement,
    /// How the second gear turns for each degree that the first one turns around z
    pub follow: PartMove,
}

/// The most thousandths of a module that all teeth get shorter in the search for a height that
/// works. They stand one module above the pitch circle
const MOST_CUT: usize = 1000;
const STRIDE: usize = 50;

/// How many more teeth than asked for the search tries for a ring
const MOST_MORE_TEETH: usize = 100;

/// Puts the second gear against the first, tooth in space on the x axis. The second may be a ring
/// around the first
///
/// The play between the teeth is what both sizes take off with `flank_thinning`. The gears stay
/// apart over a whole turn, unless a ring needs a `tip_cut`, or a `foot_relief` in the gear inside.
/// Gears whose tips run into each other are refused with the size that works
pub fn mesh_gears(
    first: &GearGeometry,
    second: &GearGeometry,
    thickness: f64,
) -> Result<GearMesh, GearError> {
    let mesh = place_gears(first, second, thickness)?;
    if !collides(mesh.gap, first) {
        return Ok(mesh);
    }
    Err(match second.kind {
        GearKind::External => GearError::TeethTooTall {
            tip_cut: tip_cut_that_works(first, second),
        },
        GearKind::Internal => GearError::RingTooSmall {
            teeth: ring_that_works(first, second),
        },
    })
}

/// Whether a gap between two gears means that they run into each other. Gears without play touch each
/// other all the time, so the points that [`Room`] looks at may miss by [`SLIP`]
pub(super) fn collides(gap: f64, gear: &GearGeometry) -> bool {
    gap < -SLIP * gear.spec.module
}

/// Whether two gears stay apart at this distance, the ring with shorter teeth if it needs them
fn stays_apart(first: &GearGeometry, second: &GearGeometry) -> Result<bool, GearError> {
    let distance = Center::of(first, second)?.distance;
    let gap = if second.kind == GearKind::Internal {
        let tip_cut = RingFit {
            gear: *first,
            ring: second,
            distance,
        }
        .tip_cut();
        gap_with_cut(first, second, tip_cut, distance)?
    } else {
        gap_with_cut(first, second, 0.0, distance)?
    };
    Ok(!collides(gap, first))
}

/// The least gap between two gears if the teeth of the second get shorter by this many modules
fn gap_with_cut(
    first: &GearGeometry,
    second: &GearGeometry,
    tip_cut: f64,
    distance: f64,
) -> Result<f64, GearError> {
    let shorter = second.with_tip_cut(tip_cut)?;
    Ok(Room {
        gear: first,
        other: &shorter,
        distance,
    }
    .least())
}

/// How many modules shorter the teeth of both gears have to be to pass the feet of the other, if
/// any height works
fn tip_cut_that_works(first: &GearGeometry, second: &GearGeometry) -> Option<f64> {
    let works = |k: usize| {
        let cut = thousandths(k);
        let apart = first
            .with_tip_cut(cut)
            .and_then(|a| stays_apart(&a, &second.with_tip_cut(cut)?));
        apart == Ok(true)
    };
    let most = (STRIDE..=MOST_CUT).step_by(STRIDE).find(|&k| works(k))?;
    (most - STRIDE + 1..=most)
        .find(|&k| works(k))
        .map(thousandths)
}

/// The least number of teeth of a ring that the gear runs in, if there is one close by
fn ring_that_works(first: &GearGeometry, ring: &GearGeometry) -> Option<usize> {
    let asked = ring.spec.teeth;
    (asked + 1..=asked.saturating_add(MOST_MORE_TEETH)).find(|&teeth| {
        let apart = GearGeometry::new(GearSpec { teeth, ..ring.spec }, ring.kind)
            .and_then(|ring| stays_apart(first, &ring));
        apart == Ok(true)
    })
}

/// Where the axes of two gears lie
#[derive(Clone, Copy)]
struct Center {
    working_angle: f64,
    distance: f64,
}

impl Center {
    /// The place where the teeth of both have room for each other on their rolling circles
    fn of(first: &GearGeometry, second: &GearGeometry) -> Result<Self, GearError> {
        let (a, b) = (first.spec, second.spec);
        let (z1, z2) = (a.count(), b.count());
        let is_ring = second.kind == GearKind::Internal;
        let teeth = if is_ring { z2 - z1 } else { z2 + z1 };
        if teeth <= 0.0 {
            return Err(GearError::NoMesh);
        }
        let shift = if is_ring {
            b.shift - a.shift
        } else {
            b.shift + a.shift
        };
        let working_angle = first.working_angle(shift, teeth)?;
        let distance = teeth * first.pitch / z1 * cos(first.angle) / cos(working_angle);
        Ok(Self {
            working_angle,
            distance,
        })
    }
}

impl GearGeometry {
    /// The gear with teeth that are shorter by this many modules
    fn with_tip_cut(&self, tip_cut: f64) -> Result<Self, GearError> {
        if tip_cut == 0.0 {
            return Ok(*self);
        }
        let spec = GearSpec {
            tip_cut: self.spec.tip_cut + tip_cut,
            ..self.spec
        };
        Self::new(spec, self.kind)
    }
}

/// Finds the place of the second gear, also for gears that collide
pub(super) fn place_gears(
    first: &GearGeometry,
    second: &GearGeometry,
    thickness: f64,
) -> Result<GearMesh, GearError> {
    positive(thickness, GearError::BadThickness)?;
    let (a, b) = (first.spec, second.spec);
    if first.kind == GearKind::Internal {
        return Err(GearError::NoMesh);
    }
    let is_ring = second.kind == GearKind::Internal;
    let is_alike = matches!(
        (a.lean, b.lean),
        (Teeth::Straight, Teeth::Straight)
            | (Teeth::Helical { .. }, Teeth::Helical { .. })
            | (Teeth::Herringbone { .. }, Teeth::Herringbone { .. })
    );
    let hand = if is_ring { 1.0 } else { -1.0 };
    if !is_alike
        || !first.has_teeth_like(b.module, b.pressure_angle, b.plane)
        || first.helix != hand * second.helix
    {
        return Err(GearError::Mismatch);
    }
    let (z1, z2) = (a.count(), b.count());
    let Center {
        working_angle: working,
        distance,
    } = Center::of(first, second)?;
    let line = first.contact_length(second, distance * sin(working));
    let (tip_cut, foot_relief, map, x) = if is_ring {
        let fit = RingFit {
            gear: *first,
            ring: second,
            distance,
        };
        let map = Affine::shift(v3(-distance, 0.0, 0.0));
        (fit.tip_cut(), fit.foot_relief(), map, -distance)
    } else {
        // an even gear has teeth on both sides, so it needs half a tooth to show a space
        let turn = if b.teeth.is_multiple_of(2) {
            180.0 / z2
        } else {
            0.0
        };
        let map = Affine::turn_z(turn).then(Affine::shift(v3(distance, 0.0, 0.0)));
        (0.0, Some(0.0), map, distance)
    };
    let gap = gap_with_cut(first, second, tip_cut, distance)?;
    Ok(GearMesh {
        gap,
        center_distance: distance,
        working_angle: working,
        contact: line / first.base_pitch() + first.overlap(thickness),
        tip_cut,
        foot_relief,
        place: Placement::of_rigid(map),
        follow: PartMove::Turn {
            around: Axis {
                through: v3(x, 0.0, 0.0),
                direction: Direction::Z,
            },
            ratio: hand * z1 / z2,
        },
    })
}
