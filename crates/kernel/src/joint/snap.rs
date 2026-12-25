//! Joints whose halves snap into each other: a hook on a beam, and a bead around a plug

use std::f64::consts::PI;
use std::sync::Arc;

use super::bend::{Bend, in_pieces};
use super::shape::{flipped, held, raised, slide_in, turn};
use super::size::{
    JOINT_FACET, JOINT_GAP, JOINT_SLANT, JOINT_WALL, angle_between, joined, lathe, size_between,
    size_from,
};
use super::spring::{Drawn, Made, Spring, SpringShape, bent};
use super::{Gives, Joint, JointError, JointForced, JointHalf, JointHold, Moves};
use crate::path::{Loop, Path};
use crate::placement::Placement;
use crate::plane::{Axis, Direction};
use crate::profile::Profile;
use crate::tolerance::Tolerance;
use crate::trig::tan;
use crate::vector::{V2, v2};

/// The sizes of a hook on a beam, and what its material takes
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SnapFitSizes {
    /// From the base of the beam to the hook
    pub length: f64,
    /// How thick the beam is in the direction in which it bends
    pub thickness: f64,
    /// How wide beam and ledge are, which is their height on the bed
    pub width: f64,
    /// How far the hook grips behind the ledge
    pub grip: f64,
    /// The share by which the material may stretch for a moment, from its data sheet. 0.02 is 2
    /// percent
    pub allowed_strain: f64,
}

/// A beam with a hook that bends out of the way and snaps behind a ledge
///
/// The beam lies along x and its hook points to +y. Both halves print on their side, so the layers
/// run along the beam and not across it, where it would break
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SnapFitSpec {
    /// From the base of the beam to the hook
    pub length: f64,
    /// How thick the beam is in the direction in which it bends
    pub thickness: f64,
    /// How wide beam and ledge are, which is their height on the bed
    pub width: f64,
    /// How far the hook grips behind the ledge
    pub grip: f64,
    /// The share by which the material may stretch for a moment, from its data sheet. 0.02 is 2
    /// percent
    pub allowed_strain: f64,
    /// The gap between the hook and the parts around it
    pub clearance: f64,
    /// The slope of the hook on the way in, in degrees against the beam
    pub lead: f64,
    /// The thickness of the ledge, the walls behind it and the block that holds the beam
    pub wall: f64,
}

impl SnapFitSpec {
    /// A gap of 0.2 mm, a slope of 30 degrees and walls of 2 mm
    pub fn new(sizes: SnapFitSizes) -> Self {
        Self {
            length: sizes.length,
            thickness: sizes.thickness,
            width: sizes.width,
            grip: sizes.grip,
            allowed_strain: sizes.allowed_strain,
            clearance: 0.2,
            lead: 30.0,
            wall: 2.0,
        }
    }
}

/// A cantilever snap fit
///
/// The second half goes over the beam against x. The beam bends until its hook passes the ledge, and
/// [`Joint::bend`] is how much its outer side stretches then. The back wall stops the beam soon
/// after that. Press the beam from the open side to take the halves apart. Nothing holds them along
/// the width, so use two of them, or a guide
///
/// The strain is that of a straight beam of one thickness with the usual formula, 1.5 times
/// thickness times deflection over the length squared
pub fn snap_fit(spec: SnapFitSpec) -> Result<Joint, JointError> {
    let (t, c, long, wall) = (spec.thickness, spec.clearance, spec.length, spec.wall);
    size_from("clearance", c, JOINT_GAP)?;
    size_from("thickness", t, JOINT_WALL)?;
    size_from("width", spec.width, JOINT_WALL)?;
    size_from("wall", wall, JOINT_WALL)?;
    angle_between("lead", spec.lead, 10.0, 60.0)?;
    size_from("grip", spec.grip, 0.0)?;
    joined(spec.grip)?;
    let root = t / 2.0;
    size_from("length", long, (wall + 2.0 * c + root).max(3.0 * t))?;
    // the hook has to pass with the gap to spare
    let hook = spec.grip + c;
    let strain = 1.5 * t * hook / (long * long);
    let give = bent(hook, strain, spec.allowed_strain)?;

    // the hook ends in half the thickness, so that it finds its way in
    let land = JOINT_WALL / 2.0;
    let ramp = (hook + t / 2.0) / tan(spec.lead * PI / 180.0);
    let end = long + land + ramp;
    let bend = Bend {
        long,
        to: long,
        down: hook,
        middle: t / 2.0,
    };
    // the tip swings farther than the hook, and the back wall is just behind it
    let room = c - bend.at(v2(end, 0.0)).y;

    let corner = root * (1.0 - 0.5f64.sqrt());
    let mut p = Path::start(v2(-wall, -room - wall))?;
    p.line_to(v2(0.0, -room - wall))?
        .line_to(v2(0.0, -root))?
        .arc_through(v2(corner, -corner), v2(root, 0.0))?;
    for q in [
        v2(end, 0.0),
        v2(end, t / 2.0),
        v2(long + land, t + hook),
        v2(long, t + hook),
        v2(long, t),
        v2(root, t),
    ] {
        p.line_to(q)?;
    }
    p.arc_through(v2(corner, t + corner), v2(0.0, t + root))?
        .line_to(v2(0.0, t + hook + c + wall))?
        .line_to(v2(-wall, t + hook + c + wall))?;
    let outline = p.close()?;
    // the beam in its most bent state, in pieces short enough to follow the curve
    let region = Profile::new(outline.clone())?.region(Tolerance::STANDARD)?;
    let rest = in_pieces(&region.loops()[0], long / 40.0);
    let aside: Vec<V2> = rest.iter().map(|&q| bend.at(q)).collect();

    let (mouth, back, far) = (long - c - wall, long - c, end + c);
    let ledge = Loop::polygon(&[
        v2(mouth, t + c),
        v2(back, t + c),
        v2(back, t + hook + c),
        v2(far, t + hook + c),
        v2(far, -room),
        v2(mouth, -room),
        v2(mouth, -room - wall),
        v2(far + wall, -room - wall),
        v2(far + wall, t + hook + c + wall),
        v2(mouth, t + hook + c + wall),
    ])?;
    let place = Placement::STILL;
    let still = Joint::of(
        raised(outline, spec.width)?,
        raised(ledge, spec.width)?,
        place,
        c,
    );
    Ok(Joint {
        way_in: vec![slide_in(place, Direction::X.reversed(), end - mouth + 1.0)],
        gives: Gives::Springs {
            forced: JointForced {
                first: Arc::new(raised(Loop::polygon(&aside)?, spec.width)?),
                second: Arc::clone(&still.second),
            },
            spring: Spring {
                half: JointHalf::First,
                shape: SpringShape::Drawn(Drawn {
                    rest,
                    bent: aside,
                    made: Made::Raised(spec.width),
                    root,
                }),
            },
        },
        bend: Some(give),
        holds: vec![
            JointHold {
                along: Direction::X,
                play: c + 0.05,
            },
            JointHold {
                along: Direction::X.reversed(),
                play: 2.0 * c + 0.05,
            },
        ],
        ..still
    })
}

/// The sizes of a round snap, and what its material takes
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SnapRingSizes {
    /// Diameter of the plug without its bead
    pub diameter: f64,
    /// How far the bead grips behind the rim of the socket, all around
    pub grip: f64,
    /// How long the plug is above its flange
    pub height: f64,
    /// The share by which the material may stretch for a moment, from its data sheet. 0.02 is 2
    /// percent
    pub allowed_strain: f64,
}

/// A round plug whose bead snaps into a groove in a round socket
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SnapRingSpec {
    /// Diameter of the plug without its bead
    pub diameter: f64,
    /// How far the bead grips behind the rim of the socket, all around
    pub grip: f64,
    /// How long the plug is above its flange
    pub height: f64,
    /// The share by which the material may stretch for a moment, from its data sheet. 0.02 is 2
    /// percent
    pub allowed_strain: f64,
    /// The least gap between both
    pub clearance: f64,
    /// The wall of the socket, and the thickness of the flange and of the floor
    pub wall: f64,
}

impl SnapRingSpec {
    /// A gap of 0.2 mm and walls of 1.6 mm
    pub fn new(sizes: SnapRingSizes) -> Self {
        Self {
            diameter: sizes.diameter,
            grip: sizes.grip,
            height: sizes.height,
            allowed_strain: sizes.allowed_strain,
            clearance: 0.2,
            wall: 1.6,
        }
    }
}

/// An annular snap fit, such as a cap on a pen
///
/// The bead stretches the rim of the socket as it goes in, and [`Joint::bend`] is by how much. The
/// plug is taken as stiff. Then the socket turns freely. Plug and socket both print upright, the
/// socket with its opening up
pub fn snap_ring(spec: SnapRingSpec) -> Result<Joint, JointError> {
    let (c, wall, r) = (spec.clearance, spec.wall, spec.diameter / 2.0);
    size_from("clearance", c, JOINT_GAP)?;
    size_from("wall", wall, JOINT_WALL)?;
    size_from("diameter", spec.diameter, 4.0 * JOINT_WALL)?;
    joined(spec.grip)?;
    let bead = spec.grip + c;
    size_between("grip", spec.grip, 0.0, r / 2.0)?;
    let strain = bead / (r + c);
    let give = bent(bead, strain, spec.allowed_strain)?;
    // the bead starts this far from the flange, which leaves a rim of the socket in front of the
    // groove
    let (lip, land) = (JOINT_WALL + c, JOINT_WALL / 2.0);
    let top = lip + 2.0 * bead + land;
    // the floor keeps the socket round nearby. A bead closer than this would have to stretch the
    // floor too
    let soft = 1.5 * ((r + c) * wall).sqrt();
    size_from("height", spec.height, top + soft)?;

    let edge = r + bead + 2.0 * c + wall;
    let plug = lathe(&[
        v2(0.0, 0.0),
        v2(edge, 0.0),
        v2(edge, wall),
        v2(r, wall),
        v2(r, wall + lip),
        v2(r + bead, wall + lip + bead),
        v2(r + bead, wall + lip + bead + land),
        v2(r, wall + top),
        v2(r, wall + spec.height - land),
        v2(r - land, wall + spec.height),
        v2(0.0, wall + spec.height),
    ])?;

    // the socket stands on its floor, and its rim is `c` over the flange once it is turned over
    let high = spec.height + wall;
    // a slope of 45 degrees that keeps the gap is shifted by this much along the axis
    let slack = c * (JOINT_SLANT - 1.0);
    let (low, up) = (c + high - top - slack, c + high - lip + slack);
    let hole = c + JOINT_FACET;
    let socket = [
        v2(0.0, 0.0),
        v2(edge, 0.0),
        v2(edge, low),
        v2(edge, high),
        v2(r + hole, high),
        v2(r + hole, up),
        v2(r + bead + hole, up - bead),
        v2(r + bead + hole, low + bead),
        v2(r + hole, low),
        v2(r + hole, wall),
        v2(0.0, wall),
    ];
    // the rim gives way as a whole, and the floor stays as it is
    let wide = socket.map(|p| if p.y >= low { v2(p.x + bead, p.y) } else { p });
    let place = flipped(wall + c + high);
    let still = Joint::of(plug, lathe(&socket)?, place, c);
    let z = Direction::Z;
    Ok(Joint {
        way_in: vec![slide_in(place, z.reversed(), wall + spec.height)],
        gives: Gives::Springs {
            forced: JointForced {
                first: Arc::clone(&still.first),
                second: Arc::new(lathe(&wide)?),
            },
            spring: Spring {
                half: JointHalf::Second,
                shape: SpringShape::Drawn(Drawn {
                    rest: socket.to_vec(),
                    bent: wide.to_vec(),
                    made: Made::Turned,
                    root: low,
                }),
            },
        },
        bend: Some(give),
        moves: Moves::Free {
            travel: turn(place, Axis::default(), 0.0, 360.0),
            repeats: Some(8.0),
        },
        holds: held([z, z.reversed()], 2.0 * c + 0.1),
        ..still
    })
}
