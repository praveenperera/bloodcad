//! A tongue with a hook that snaps into a window of a wall

use std::f64::consts::PI;
use std::sync::Arc;

use super::bend::{Bend, in_pieces};
use super::shape::{bar, boxed, held, shifted, slide_in};
use super::size::{JOINT_GAP, JOINT_WALL, angle_between, joined, size_between, size_from};
use super::spring::{Drawn, Made, Spring, SpringShape, bent};
use super::{Gives, Joint, JointError, JointForced, JointHalf};
use crate::affine::Affine;
use crate::path::Loop;
use crate::plane::Direction;
use crate::solid::Solid;
use crate::trig::tan;
use crate::vector::{V2, v2, v3};

/// The sizes of a tongue, and what its material takes
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SnapTongueSizes {
    /// From the face that the tongue stands on to the hook
    pub length: f64,
    /// How thick the tongue is in the direction in which it bends
    pub thickness: f64,
    /// How wide the tongue is
    pub width: f64,
    /// The thickness of the wall with the window
    pub wall: f64,
    /// How far the hook reaches into the window
    pub grip: f64,
    /// The share by which the material may stretch for a moment, from its data sheet. 0.02 is 2
    /// percent
    pub allowed_strain: f64,
}

/// A tongue on a lid or a bottom plate, whose hook snaps into a window in the wall beside it
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SnapTongueSpec {
    /// From the face that the tongue stands on to the hook
    pub length: f64,
    /// How thick the tongue is in the direction in which it bends
    pub thickness: f64,
    /// How wide the tongue is
    pub width: f64,
    /// The thickness of the wall with the window
    pub wall: f64,
    /// How far the hook reaches into the window
    pub grip: f64,
    /// The share by which the material may stretch for a moment, from its data sheet. 0.02 is 2
    /// percent
    pub allowed_strain: f64,
    /// How far the wall can lift until the hook stops it
    pub clearance: f64,
    /// The gap between tongue and wall, and on both sides of the hook
    pub gap: f64,
    /// How tall the hook is where it reaches out the farthest
    pub land: f64,
    /// The slope of the hook on the way in, in degrees against the tongue
    pub lead: f64,
}

impl SnapTongueSpec {
    /// A clearance of 0.2 mm, gaps of 0.3 mm, and a hook of 1 mm with a slope of 30 degrees
    pub fn new(sizes: SnapTongueSizes) -> Self {
        Self {
            length: sizes.length,
            thickness: sizes.thickness,
            width: sizes.width,
            wall: sizes.wall,
            grip: sizes.grip,
            allowed_strain: sizes.allowed_strain,
            clearance: 0.2,
            gap: 0.3,
            land: 1.0,
            lead: 30.0,
        }
    }
}

/// A tongue and its window, for a wall of your own
///
/// Both are drawn in place: the tongue stands on z = 0 with its middle at x = 0, and the wall goes
/// up from y = 0, its inner face, to y = `wall`
#[derive(Clone, Debug)]
pub struct SnapTongue {
    /// Add it to your lid or plate. It reaches 1 mm below z = 0, so that both overlap
    pub tongue: Solid,
    /// Cut it from your wall
    pub window: Solid,
    /// Both on a small plate and a piece of wall, to check or to print as a trial
    pub joint: Joint,
    /// How far the tip swings away from the wall. Leave that much room behind the tongue
    pub swing: f64,
}

/// A tongue that snaps into a window
///
/// The wall comes down over the tongue, or the tongue goes up into the wall. It bends until its hook
/// finds the window, and [`Joint::bend`] is how much its outer side stretches then, by the formula
/// for a straight beam as in [`snap_fit`](super::snap_fit). Press the hook from outside to open it.
/// The tongue prints upright, so its layers run across it, and it breaks more easily than a
/// [`snap_fit`](super::snap_fit) that prints on its side. The flat underside of the hook hangs over
/// by `grip` and `gap`, and the top of the window is a bridge
pub fn snap_tongue(spec: SnapTongueSpec) -> Result<SnapTongue, JointError> {
    let (t, c, gap) = (spec.thickness, spec.clearance, spec.gap);
    let (long, wall) = (spec.length, spec.wall);
    size_from("clearance", c, JOINT_GAP)?;
    size_from("gap", gap, JOINT_GAP)?;
    size_from("thickness", t, JOINT_WALL)?;
    size_from("width", spec.width, JOINT_WALL)?;
    size_from("wall", wall, JOINT_WALL)?;
    size_from("land", spec.land, JOINT_WALL / 2.0)?;
    angle_between("lead", spec.lead, 10.0, 60.0)?;
    // a hook that comes out of the window catches on things
    size_between("grip", spec.grip, 0.0, wall)?;
    joined(spec.grip)?;
    // a shorter tongue does not bend like a beam, and the wall needs a sill below the window
    size_from("length", long, (3.0 * t).max(JOINT_WALL + 2.0 * c))?;
    let hook = spec.grip + gap;
    let strain = 1.5 * t * hook / (long * long);
    let give = bent(hook, strain, spec.allowed_strain)?;

    let end = long + spec.land + hook / tan(spec.lead * PI / 180.0);
    let bend = Bend {
        long,
        to: long,
        down: hook,
        middle: t / 2.0,
    };
    // the beam lies along x with its hook toward +y, as in `snap_fit`, and then stands up beside the
    // wall
    let beam = [
        v2(-1.0, 0.0),
        v2(end, 0.0),
        v2(end, t),
        v2(long + spec.land, t + hook),
        v2(long, t + hook),
        v2(long, t),
        v2(-1.0, t),
    ];
    let half = spec.width / 2.0;
    let stood =
        |corners: &[V2]| -> Vec<V2> { corners.iter().map(|&p| upright(p, t + gap)).collect() };
    let solid = |corners: &[V2]| bar(Loop::polygon(corners)?, -half, half);
    let tongue = solid(&stood(&beam))?;
    let rest = in_pieces(&beam, long / 40.0);
    let aside: Vec<V2> = rest.iter().map(|&p| bend.at(p)).collect();
    let (rest, aside) = (stood(&rest), stood(&aside));
    // once the wall is lifted, the hook still has its gap above it
    let top = end + c + gap;
    let window = boxed(
        v3(spec.width + 2.0 * gap, wall + 2.0, top - (long - c)),
        v3(-half - gap, -1.0, long - c),
    )?;

    let (side, base) = (half + gap + wall, 2.0);
    let plate = boxed(
        v3(2.0 * side, wall + gap + t + 2.0, base),
        v3(-side, -gap - t - 2.0, -base),
    )?;
    let piece = boxed(v3(2.0 * side, wall, top + wall - c), v3(-side, 0.0, c))?.cut(&window)?;
    let up = Affine::shift(v3(0.0, 0.0, base));
    let place = shifted(0.0, 0.0, base + c);
    let still = Joint::of(
        plate.union(&tongue)?.moved(up)?,
        piece.moved(Affine::shift(v3(0.0, 0.0, -c)))?,
        place,
        c.min(gap),
    );
    let [x, y, z] = [Direction::X, Direction::Y, Direction::Z];
    let mut holds = held([z, z.reversed()], c + 0.05);
    holds.extend(held([y.reversed(), x, x.reversed()], gap + 0.05));
    let joint = Joint {
        bend: Some(give),
        way_in: vec![slide_in(place, z.reversed(), end + 1.0)],
        gives: Gives::Springs {
            forced: JointForced {
                first: Arc::new(plate.union(&solid(&aside)?)?.moved(up)?),
                second: Arc::clone(&still.second),
            },
            spring: Spring {
                half: JointHalf::First,
                // on the bed below its plate
                shape: SpringShape::Drawn(Drawn {
                    rest: rest.iter().map(|&p| p + v2(0.0, base)).collect(),
                    bent: aside.iter().map(|&p| p + v2(0.0, base)).collect(),
                    made: Made::Standing(half),
                    root: base,
                }),
            },
        },
        holds,
        ..still
    };
    Ok(SnapTongue {
        tongue,
        window,
        joint,
        swing: -bend.at(v2(end, 0.0)).y,
    })
}

/// Stands a beam along x up along z, with the side at `y` on the inside of the wall. The result is
/// seen from +x
fn upright(p: V2, y: f64) -> V2 {
    v2(p.y - y, p.x)
}
