//! Random springs, and pipes with branches

use std::f64::consts::PI;

use feruscad_kernel::trig::sin_cos_degrees;
use feruscad_kernel::{
    CompressionSpec, Direction, ExtensionSpec, Hand, ORIGIN, PipeArm, PipeOptions, Solid, Spring,
    SpringEnds, SpringHook, SpringRise, SpringShape, SpringWire, SweepError, Tolerance,
    TorsionSpec, V3, Wire, branched_pipe, compression_spring, extension_spring,
    rounded_branched_pipe, torsion_spring, v3,
};

use super::Drawn;
use super::cases::tolerance;
use crate::dice::Dice;

/// What a random spring is wound to
#[derive(Clone, Copy, Debug)]
enum Winding {
    Compression(CompressionSpec),
    Extension(ExtensionSpec),
    Torsion(TorsionSpec),
}

/// A random spring and what it should come out as
#[derive(Clone, Debug)]
pub struct SpringCase {
    winding: Winding,
    /// Of the cut of its wire
    pub area: f64,
    /// How much higher it is than its free length, which goes from the inside of each hook
    pub hooks: f64,
    /// Corners less edges plus faces
    pub euler: i64,
    /// Ends that are cut flat or lie on their neighbor cost some of the wire. This share stays
    pub least: f64,
    /// The facets of a round wire stay inside of it by less than this
    pub slack: f64,
    /// Whether the coil has little room for its wire, so that it may run into itself
    pub is_tight: bool,
    /// Whether these sizes may be refused
    pub may_fail: bool,
    /// What was drawn, for a report
    pub label: String,
}

impl SpringCase {
    /// The spring of a seed
    pub fn new(seed: u64) -> Drawn<Self> {
        let mut dice = Dice::new(seed);
        let wire = dice.between(0.8, 5.0);
        let wide = wire * dice.between(0.6, 2.0);
        let turns = dice.between(1.0, 8.0);
        let thick = wide.max(wire);
        let coil = thick * dice.between(1.5, 12.0);
        let hand = if dice.one_in(2) {
            Hand::Left
        } else {
            Hand::Right
        };
        let tolerance = Tolerance::new(wire / 200.0, 10.0)?;
        let (cut, area) = if dice.one_in(3) {
            let flat = SpringWire::Flat {
                width: wide,
                height: wire,
            };
            (flat, wide * wire)
        } else {
            (SpringWire::Round(wire), PI * wire * wire / 4.0)
        };
        let mut is_roomy = coil > 3.0 * thick;
        let (mut euler, mut least, mut hooks) = (2, 0.98, 0.0);
        let mut own_area = area;
        let (winding, may_fail) = match dice.pick(4) {
            0 | 1 => {
                let ends = [
                    SpringEnds::Open,
                    SpringEnds::OpenGround,
                    SpringEnds::Closed,
                    SpringEnds::ClosedGround,
                ][dice.row(4)];
                let pitch = wire * dice.between(1.05, 4.0);
                // its other size, at the top or halfway up
                let other = coil * dice.between(0.4, 1.8);
                let shape = match dice.pick(3) {
                    0 => SpringShape::Even,
                    1 => SpringShape::Cone { top: other },
                    _ => SpringShape::Barrel { middle: other },
                };
                if shape != SpringShape::Even {
                    is_roomy = other.min(coil) > 3.0 * thick && turns > 1.5;
                }
                if matches!(ends, SpringEnds::Closed | SpringEnds::ClosedGround) {
                    // each closed end is a ring of its own
                    euler = -2;
                }
                if ends != SpringEnds::Open {
                    least = 0.4;
                }
                let spec = CompressionSpec {
                    wire: cut,
                    coil,
                    shape,
                    turns,
                    rise: SpringRise::Pitch(pitch),
                    ends,
                    hand,
                    tolerance,
                };
                let has_to_work = is_roomy && pitch < coil && pitch > 1.2 * wire;
                (Winding::Compression(spec), !has_to_work)
            }
            2 => {
                let gap = wire * dice.between(0.05, 1.0);
                let opening = dice.between(0.1, 0.5) * coil;
                let hook = SpringHook {
                    across: None,
                    opening,
                };
                let both = dice.pick(3) > 0;
                hooks = if both { 2.0 * wire } else { wire };
                own_area = PI * wire * wire / 4.0;
                let spec = ExtensionSpec {
                    wire,
                    coil,
                    turns,
                    gap,
                    lower: Some(hook),
                    upper: both.then_some(hook),
                    hand,
                    tolerance,
                };
                let has_to_work = is_roomy && opening < 0.4 * coil - wire;
                (Winding::Extension(spec), !has_to_work)
            }
            _ => {
                let spec = TorsionSpec {
                    wire: cut,
                    coil,
                    turns,
                    gap: wire * dice.between(0.05, 1.0),
                    lower_leg: dice.between(0.0, 40.0),
                    upper_leg: dice.between(0.0, 40.0),
                    hand,
                    tolerance,
                };
                (Winding::Torsion(spec), !is_roomy)
            }
        };
        Ok(Self {
            label: format!("{winding:?}"),
            winding,
            area: own_area,
            hooks,
            euler,
            least,
            slack: wire / 150.0 + 0.001,
            is_tight: !is_roomy,
            may_fail,
        })
    }

    /// Winds it
    pub fn wound(&self) -> Result<Spring, SweepError> {
        match &self.winding {
            Winding::Compression(spec) => compression_spring(spec),
            Winding::Extension(spec) => extension_spring(spec),
            Winding::Torsion(spec) => torsion_spring(spec),
        }
    }
}

/// A random main pipe with arms that leave it on alternate sides, some of them bent
#[derive(Clone, Debug)]
pub struct PipeCase {
    /// The main pipe comes first
    pub arms: Vec<PipeArm>,
    /// Square to every arm, which all stay in a plane through the z axis
    pub sides: Vec<V3>,
    /// The radius of the crotches, if they are rounded
    pub round: Option<f64>,
    /// The wall
    pub options: PipeOptions,
    /// What was drawn, for a report
    pub label: String,
}

impl PipeCase {
    /// The pipe of a seed
    pub fn new(seed: u64, is_rounded: bool) -> Drawn<Self> {
        let mut dice = Dice::new(seed);
        let (bore, wall) = (dice.between(6.0, 40.0), dice.between(0.8, 3.0));
        let count = 1 + dice.pick(3);
        // far enough apart for arms on the same side
        let step = 2.5 * (bore + 2.0 * wall);
        let length = step * (count as f64 + 1.0);
        let mut arms = vec![PipeArm {
            path: Wire::line(ORIGIN, v3(0.0, 0.0, length))?,
            bore,
        }];
        let mut sides = vec![v3(1.0, 0.0, 0.0)];
        let mut label = format!("pipe of {bore}, wall {wall}, length {length}");
        for i in 0..count {
            let around = if i.is_multiple_of(2) {
                dice.between(0.0, 60.0)
            } else {
                dice.between(180.0, 240.0)
            };
            let (sine, cosine) = sin_cos_degrees(around);
            let lean = dice.between(45.0, 90.0);
            let (out, up) = sin_cos_degrees(lean);
            let from = v3(0.0, 0.0, step * (i as f64 + 1.0) - step / 4.0);
            let way = v3(out * cosine, out * sine, up);
            let reach = (bore / 2.0 + wall) * dice.between(3.0, 4.0);
            let own = bore * dice.between(0.4, 0.98);
            let to = from + way * reach;
            let straight = Wire::line(from, to)?;
            let path = if dice.one_in(3) && lean < 80.0 {
                // turns up on the way out
                let end = to + v3(cosine, sine, 0.0) * own + v3(0.0, 0.0, 2.0 * own);
                let bend = Wire::tangent_arc(to, Direction::new(way)?, end)?;
                Wire::joined(&[straight, bend])?
            } else {
                straight
            };
            arms.push(PipeArm { path, bore: own });
            sides.push(v3(-sine, cosine, 0.0));
            label += &format!(
                ", arm of {own} at {}, around {around}, lean {lean}, reach {reach}",
                from.z
            );
        }
        let round = is_rounded.then(|| dice.between(0.1, 0.3) * bore);
        if let Some(round) = round {
            label += &format!(", round {round}");
        }
        Ok(Self {
            arms,
            sides,
            round,
            options: PipeOptions {
                wall,
                tolerance: tolerance()?,
            },
            label,
        })
    }

    /// Builds it
    pub fn solid(&self) -> Result<Solid, SweepError> {
        match self.round {
            Some(round) => rounded_branched_pipe(&self.arms, round, self.options),
            None => branched_pipe(&self.arms, self.options),
        }
    }
}
