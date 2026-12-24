//! Two gears that run together

use super::ring_fit::RingFit;
use super::{GearError, GearGeometry, GearKind, Teeth, positive};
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
    /// Where the second gear goes while the first stays at the origin
    pub place: Placement,
    /// How the second gear turns for each degree that the first one turns around z
    pub follow: PartMove,
}

/// Puts the second gear against the first, tooth in space on the x axis. The second may be a ring
/// around the first
///
/// The play between the teeth is what both sizes take off with `flank_thinning`. The gears stay
/// apart unless a ring needs a `tip_cut`, or a `foot_relief` in the gear inside, or has only a few
/// more teeth than that gear. A check of the motion finds out
pub fn mesh_gears(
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
    let teeth = if is_ring { z2 - z1 } else { z2 + z1 };
    if teeth <= 0.0 {
        return Err(GearError::NoMesh);
    }
    let shift = if is_ring {
        b.shift - a.shift
    } else {
        b.shift + a.shift
    };
    let working = first.working_angle(shift, teeth)?;
    let distance = teeth * first.pitch / z1 * cos(first.angle) / cos(working);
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
    Ok(GearMesh {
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
