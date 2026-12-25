//! Joints from dice

use feruscad_kernel::{
    BallJointSizes, BallJointSpec, BayonetSizes, BayonetSpec, BearingSpec, BoltLatchSizes,
    BoltLatchSpec, BoxHingeSizes, BoxHingeSpec, DovetailSizes, DovetailSpec, FlatHingeRange,
    FlatHingeSizes, FlatHingeSpec, Hand, HingePin, HingeSizes, HingeSpec, InsertSizes, InsertSpec,
    JointError, NutShape, NutSizes, NutSpec, NutWay, Pocket, ScrewLidSizes, ScrewLidSpec,
    SnapFitSizes, SnapFitSpec, SnapLatchSizes, SnapLatchSpec, SnapRingSizes, SnapRingSpec,
    SnapTongueSizes, SnapTongueSpec, SpringMaterial, ball_joint, bayonet, bearing_seat, bolt_latch,
    box_hinge, dovetail, flat_hinge, insert_pocket, nut_pocket, pin_hinge, print_in_place_hinge,
    screw_lid, snap_fit, snap_latch, snap_ring, snap_tongue, split_bearing_seat,
};

use super::{JointKind, Made};
use crate::dice::Dice;

/// Half the angle between the bed and a slope that prints without support, as its tangent
const EIGHTH: f64 = 0.414_213_562_373_095_05;

/// The level roof over a hole of this length and radius
fn roof(radius: f64, length: f64) -> f64 {
    2.0 * EIGHTH * radius * length
}

impl JointKind {
    /// The joint of a seed, or why it cannot be
    pub(super) fn make(self, seed: u64) -> Result<Made, JointError> {
        let d = &mut Dice::new(seed);
        match self {
            Self::Hinges => hinge(d),
            Self::Flaps => flap(d),
            Self::Lids => lid(d),
            Self::Hooks => hook(d),
            Self::Slides => slides(d),
            Self::Balls => ball(d),
            Self::Lugs => lugs(d),
            Self::Jars => jar(d),
            Self::Pockets => pocket(d),
            Self::Latches => latch(d),
        }
    }
}

fn hinge(d: &mut Dice) -> Result<Made, JointError> {
    let is_whole = d.one_in(3);
    let is_glued = d.one_in(4);
    let pin = d.between(0.9, 12.0);
    let length = d.between(4.0, 120.0);
    let wall = d.between(0.75, 4.0);
    let thickness = d.between(0.75, 5.0);
    let knuckles = 3 + 2 * d.row(4);
    let is_even = d.one_in(20);
    let clearance = d.between(0.04, 0.5);
    let more = d.between(-1.0, 20.0);
    let sizes = HingeSizes {
        length,
        pin,
        leaf: 1.0824 * (pin / 2.0 + clearance + wall) + clearance + 0.8 + more,
        thickness,
    };
    let spec = HingeSpec {
        wall,
        knuckles: knuckles + usize::from(is_even),
        clearance,
        ..HingeSpec::new(sizes)
    };
    let held = pin_of(d, pin);
    if is_whole {
        return Ok(print_in_place_hinge(spec)?.into());
    }
    let held = (!is_glued).then_some(held);
    let made = pin_hinge(spec, held)?;
    Ok(Made::around(made, held, bore_roof(pin, clearance, length)))
}

/// The hole of a pin is wider behind the step that holds its prongs
fn bore_roof(pin: f64, clearance: f64, length: f64) -> f64 {
    roof(pin / 2.0 + clearance + 0.61, length)
}

fn pin_of(d: &mut Dice, pin: f64) -> HingePin {
    let kind = d.pick(4);
    let allowed_strain = d.between(0.005, 0.08);
    let by = d.between(0.01, 0.3);
    let hole = pin * d.between(0.68, 0.99);
    match kind {
        0 => HingePin::Snaps { allowed_strain },
        1 => HingePin::Filament,
        2 => HingePin::Pressed { by },
        _ => HingePin::Screw { hole },
    }
}

fn flap(d: &mut Dice) -> Result<Made, JointError> {
    let pin = d.between(4.0, 40.0);
    let neck = pin * d.between(0.15, 0.6);
    let width = d.between(1.0, 1.2) * d.between(neck, pin);
    let thickness = d.between(1.5, 20.0);
    let grip = d.between(0.5, 3.0);
    let wall = d.between(0.75, 4.0);
    let clearance = d.between(0.19, 0.4);
    let reach = pin / 2.0 + wall + clearance * 2.0 + d.between(0.0, 30.0);
    let from = d.between(-150.0, 60.0);
    let to = from + d.between(-2.0, 100.0);
    let at = from + (to - from) * d.between(-0.02, 1.02);
    let sizes = FlatHingeSizes {
        pin,
        neck,
        width,
        reach,
        thickness,
    };
    let spec = FlatHingeSpec {
        grip,
        wall,
        clearance,
        ..FlatHingeSpec::new(sizes, FlatHingeRange { from, to, at })
    };
    Ok(flat_hinge(spec)?.into())
}

fn lid(d: &mut Dice) -> Result<Made, JointError> {
    let pin = d.between(0.9, 10.0);
    let length = d.between(6.0, 160.0);
    let height = d.between(4.0, 90.0);
    let lid = d.between(0.75, 4.0);
    let wall = d.between(1.2, 4.0);
    let knuckles = 3 + 2 * d.row(3);
    let clearance = d.between(0.04, 0.5);
    let held = pin_of(d, pin);
    let sizes = BoxHingeSizes {
        length,
        height,
        lid,
        pin,
    };
    let spec = BoxHingeSpec {
        wall,
        knuckles,
        clearance,
        ..BoxHingeSpec::new(sizes, held)
    };
    let made = box_hinge(spec)?;
    Ok(Made::around(
        made,
        Some(held),
        bore_roof(pin, clearance, length),
    ))
}

fn hook(d: &mut Dice) -> Result<Made, JointError> {
    let kind = d.pick(3);
    let length = d.between(4.0, 60.0);
    let thickness = d.between(0.75, 0.75 + length / 12.0);
    let width = d.between(0.75, 20.0);
    let wall = d.between(0.75, 4.0);
    let grip = d.between(0.25, 0.4 + thickness);
    let allowed_strain = d.between(0.005, 0.09);
    let clearance = d.between(0.04, 0.4);
    let lead = d.between(9.5, 60.5);
    let gap = d.between(0.04, 0.5);
    let land = d.between(0.38, 2.0);
    match kind {
        0 => {
            let sizes = SnapFitSizes {
                length,
                thickness,
                width,
                grip,
                allowed_strain,
            };
            let spec = SnapFitSpec {
                clearance,
                lead,
                wall,
                ..SnapFitSpec::new(sizes)
            };
            Ok(snap_fit(spec)?.into())
        }
        1 => {
            let sizes = SnapTongueSizes {
                length,
                thickness,
                width,
                wall,
                grip,
                allowed_strain,
            };
            let spec = SnapTongueSpec {
                clearance,
                gap,
                land,
                lead,
                ..SnapTongueSpec::new(sizes)
            };
            let s = snap_tongue(spec)?;
            Ok(Made {
                joint: s.joint,
                more: vec![s.tongue, s.window],
                numbers: vec![s.swing],
                // under the hook, and over the window
                roofs: (grip + gap) * width + wall * (width + 2.0 * gap),
                is_extra_bought: false,
            })
        }
        _ => {
            let sizes = SnapRingSizes {
                diameter: length,
                height: width + 6.0,
                grip,
                allowed_strain: 2.0 * allowed_strain,
            };
            let spec = SnapRingSpec {
                clearance,
                wall,
                ..SnapRingSpec::new(sizes)
            };
            Ok(snap_ring(spec)?.into())
        }
    }
}

fn slides(d: &mut Dice) -> Result<Made, JointError> {
    let is_tail = d.one_in(2);
    let length = d.between(1.5, 100.0);
    let neck = d.between(0.75, 20.0);
    let height = d.between(0.75, 10.0);
    let wall = d.between(0.75, 5.0);
    let clearance = d.between(0.04, 0.5);
    let apart = d.between(0.0, 3.0);
    if is_tail {
        let sizes = DovetailSizes {
            length,
            neck,
            height,
        };
        let spec = DovetailSpec {
            wall,
            clearance,
            ..DovetailSpec::new(sizes)
        };
        return Ok(dovetail(spec)?.into());
    }
    let sizes = BoltLatchSizes {
        travel: length / 3.0,
        width: neck,
        height: 2.0 * height,
    };
    let spec = BoltLatchSpec {
        apart,
        wall,
        clearance: clearance + 0.15,
        ..BoltLatchSpec::new(sizes)
    };
    Ok(bolt_latch(spec)?.into())
}

fn ball(d: &mut Dice) -> Result<Made, JointError> {
    let ball = d.between(3.8, 40.0);
    let stem = ball * d.between(0.2, 0.7);
    let grip = d.between(0.25, 0.3 + ball / 40.0);
    let wall = d.between(0.75, 3.0);
    let clearance = d.between(0.04, 0.4);
    let fingers = 2 + d.row(10);
    let reach = ball / 2.0 + wall + d.between(0.5, 20.0);
    let allowed_strain = d.between(0.01, 0.2);
    let sizes = BallJointSizes {
        ball,
        stem,
        grip,
        reach,
        allowed_strain,
    };
    let spec = BallJointSpec {
        wall,
        fingers,
        clearance,
        ..BallJointSpec::new(sizes)
    };
    Ok(ball_joint(spec)?.into())
}

fn lugs(d: &mut Dice) -> Result<Made, JointError> {
    let diameter = d.between(4.5, 80.0);
    let grip = d.between(0.25, 0.4 + diameter / 20.0);
    let lugs = 1 + d.row(6);
    let turn = d.between(4.5, 60.0);
    let wall = d.between(0.75, 4.0);
    let clearance = d.between(0.04, 0.5);
    let height = wall + grip + 2.0 * clearance + d.between(0.6, 12.0);
    let sizes = BayonetSizes {
        diameter,
        grip,
        height,
    };
    let spec = BayonetSpec {
        lugs,
        turn,
        wall,
        clearance,
        ..BayonetSpec::new(sizes)
    };
    Ok(bayonet(spec)?.into())
}

fn jar(d: &mut Dice) -> Result<Made, JointError> {
    let diameter = d.between(6.0, 80.0);
    let pitch = d.between(1.4, 6.0);
    let height = pitch * d.between(1.4, 4.0);
    let wall = d.between(0.75, 4.0);
    let clearance = d.between(0.04, 0.5);
    let hand = if d.one_in(2) { Hand::Left } else { Hand::Right };
    let sizes = ScrewLidSizes { diameter, height };
    let spec = ScrewLidSpec {
        pitch,
        wall,
        clearance,
        hand,
        ..ScrewLidSpec::new(sizes)
    };
    Ok(screw_lid(spec)?.into())
}

fn pocket(d: &mut Dice) -> Result<Made, JointError> {
    let kind = d.pick(4);
    let screw = d.between(0.9, 12.0);
    let across = screw + d.between(0.9, 8.0);
    let thickness = d.between(0.45, 8.0);
    let grip = d.between(0.75, 5.0);
    let tip = d.between(-0.1, 5.0);
    let wall = d.between(0.75, 4.0);
    let clearance = d.between(0.04, 0.4);
    let share = d.between(-0.02, 1.02);
    let is_hex = d.one_in(2);
    let is_along = d.one_in(2);
    let is_bored = d.one_in(2);
    let closed = d.one_in(3);
    let mut roofs = 0.0;
    let Pocket { joint, cutter } = match kind {
        0 => {
            let sizes = InsertSizes {
                diameter: across,
                length: thickness,
                hole: screw + (across - screw) * share,
                thread: screw,
            };
            insert_pocket(InsertSpec {
                spare: tip,
                wall,
                ..InsertSpec::new(sizes)
            })?
        }
        1 => {
            let sizes = NutSizes {
                shape: if is_hex {
                    NutShape::Hex
                } else {
                    NutShape::Square
                },
                across,
                thickness,
                screw,
            };
            if !is_along {
                roofs = roof(screw / 2.0 + clearance + 0.01, grip + tip.max(0.0));
            }
            nut_pocket(NutSpec {
                grip,
                tip,
                wall,
                clearance,
                way: if is_along {
                    NutWay::Along
                } else {
                    NutWay::Across
                },
                ..NutSpec::new(sizes)
            })?
        }
        _ => {
            let outer = screw + 3.0 + 3.0 * (across - screw);
            let spec = BearingSpec {
                wall,
                clearance,
                hole: is_bored.then_some(screw + (outer - screw) * share),
                closed,
                ..BearingSpec::new(screw, outer, thickness)
            };
            if kind == 2 {
                bearing_seat(spec)?
            } else {
                split_bearing_seat(spec)?
            }
        }
    };
    Ok(Made {
        joint,
        more: vec![cutter],
        numbers: Vec::new(),
        roofs,
        is_extra_bought: false,
    })
}

fn latch(d: &mut Dice) -> Result<Made, JointError> {
    let length = d.between(5.0, 80.0);
    let thickness = d.between(0.75, 0.8 + length / 14.0);
    let lid = d.between(0.75, 4.0);
    let height = lid + d.between(4.0, 40.0);
    let sizes = SnapLatchSizes {
        length,
        thickness,
        height,
        lid,
        grip: d.between(0.28, 1.0),
    };
    let material = SpringMaterial {
        allowed_strain: d.between(0.004, 0.05),
        modulus: d.between(800.0, 4000.0),
    };
    let spec = SnapLatchSpec {
        clearance: d.between(0.04, 0.3),
        gap: d.between(0.19, 1.0),
        nose: d.between(1.5, 15.0),
        lead: d.between(9.5, 60.5),
        tab: d.between(2.9, 25.0),
        least_force: 0.1,
        most_force: 60.0,
        ..SnapLatchSpec::new(sizes, material)
    };
    let l = snap_latch(spec)?;
    Ok(Made {
        joint: l.joint,
        more: vec![l.arm, l.pulled],
        numbers: vec![l.force, l.tab_force, l.hold, l.swing],
        // under the nose
        roofs: (spec.grip + EIGHTH * spec.clearance) * spec.nose,
        is_extra_bought: false,
    })
}
