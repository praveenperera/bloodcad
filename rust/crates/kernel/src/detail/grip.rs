//! Grooves around a turned face, for a hand that turns the part

mod exits;
mod net;

use std::f64::consts::{PI, TAU};

use super::check_depth;
use super::error::{DetailError, DetailErrorKind, Room};
use super::lean::Upright;
use super::stretch::chord_turn;
use super::tool::Floor;
use crate::faces::START_FACE;
use crate::skin::turned::Turned;
use crate::skin::{Base, Skin, SkinErrorKind, Span};
use crate::solid::Solid;
use crate::tolerance::{MOST_POINTS, REACH, SPECK, Tolerance};
use crate::trig::tan;
use crate::vector::{V3, v2};
use exits::{Exits, OpenEnds};
use net::{GripNet, NetLimits};

/// How the grooves of a grip run, as seen from outside with the skin upright
///
/// The angle is the lean from the straight up direction in degrees, 5 to 85
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GripPattern {
    /// Along the axis
    Straight,
    /// Rising to the right, or to the left for a negative angle
    Diagonal(f64),
    /// Both ways, with a pyramid between the grooves. 30 degrees is common for knurled metal
    Diamond(f64),
}

/// How a grip ends
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GripEnd {
    /// The grooves get shallower and narrower over this length in mm, as if the cutter lifts, until
    /// nothing is left of them. A diamond pattern takes the next whole row
    RunOut(f64),
    /// The grooves run at full depth to the end of the band, for a band that reaches past the end
    /// of the part
    Open,
}

/// Sizes of a grip, in mm
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GripOptions {
    /// The way of the grooves
    pub pattern: GripPattern,
    /// From one groove to the next, measured around the part at the place. A whole number of
    /// grooves has to fit, so [`Grip::pitch`] can differ a little
    pub pitch: f64,
    /// Depth of the grooves below the surface, measured square to it
    pub depth: f64,
    /// Length of the band along the surface, with the place in its middle
    pub length: f64,
    /// The end that "up" points away from
    pub low: GripEnd,
    /// The end that "up" points to
    pub high: GripEnd,
}

/// A part with a grip, and the sizes that made the pattern close around it
#[derive(Clone, Debug)]
pub struct Grip {
    /// The part with the grooves in it
    pub solid: Solid,
    /// Grooves around the part, in each direction
    pub grooves: usize,
    /// The pitch that this gives at the place, in mm
    pub pitch: f64,
    /// The pitch where the band comes closest to the axis. The same as `pitch` on a cylinder
    pub narrowest_pitch: f64,
    /// The pitch where the band is widest
    pub widest_pitch: f64,
    /// Depth of the grooves below the old surface, in mm
    pub depth: f64,
    /// How far the crests lie below the surface, in mm. The whole band is cut anew, so that no
    /// scraps of the old surface stay on them
    pub crest: f64,
    /// The lean of the grooves in degrees. A diamond changes it a little, so that whole rows fill
    /// the band
    pub degrees: f64,
    /// How far the steepest flank leans out over the layers below it when the part stands upright,
    /// with the up direction of the skin upwards. In degrees, with the lean of a cone. The ends
    /// count too
    pub overhang: f64,
}

/// The narrowest groove of a grip, for [`Nozzle::grip`](crate::Nozzle::grip)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Groove {
    /// From one to the next, in mm
    pub pitch: f64,
    /// From the crests to the bottom, in mm
    pub depth: f64,
    /// How far the steepest flank of the grip leans out, in degrees
    pub overhang: f64,
}

impl Grip {
    /// The groove where the band comes closest to the axis
    pub fn narrowest(&self) -> Groove {
        Groove {
            pitch: self.narrowest_pitch,
            depth: self.depth - self.crest,
            overhang: self.overhang,
        }
    }
}

/// The fewest grooves around a part
const LEAST_GROOVES: f64 = 6.0;

impl GripEnd {
    /// The length over which the grooves run out
    fn run(self) -> Option<f64> {
        match self {
            Self::RunOut(run) => Some(run),
            Self::Open => None,
        }
    }
}

impl GripPattern {
    /// The lean that the caller asked for, in degrees
    fn degrees(self) -> f64 {
        match self {
            Self::Straight => 0.0,
            Self::Diagonal(d) | Self::Diamond(d) => d,
        }
    }

    fn check(self) -> Result<(), DetailError> {
        let lean = match self {
            Self::Straight => return Ok(()),
            Self::Diagonal(d) => d.abs(),
            Self::Diamond(d) => d,
        };
        if (5.0..=85.0).contains(&lean) {
            Ok(())
        } else {
            Err(DetailErrorKind::BadLean.into())
        }
    }
}

impl GripOptions {
    /// A diamond pattern of 30 degrees over a band of `length`, with grooves of 0.6 mm every 2 mm
    /// that run out over the last millimeter
    pub fn new(length: f64) -> Self {
        Self {
            pattern: GripPattern::Diamond(30.0),
            pitch: 2.0,
            depth: 0.6,
            length,
            low: GripEnd::RunOut(1.0),
            high: GripEnd::RunOut(1.0),
        }
    }

    /// The lengths over which the ends run out
    fn runs(&self) -> impl Iterator<Item = f64> {
        [self.low, self.high].into_iter().filter_map(GripEnd::run)
    }

    fn runs_out(&self) -> bool {
        self.runs().count() == 2
    }

    fn band(&self) -> Span {
        Span {
            low: -0.5 * self.length,
            high: 0.5 * self.length,
        }
    }

    /// How far the cutter is down at a distance along the band, from 0 at an end that runs out to 1
    fn end_share(&self, y: f64) -> f64 {
        let mut share = 1.0_f64;
        for (end, away) in [
            (self.low, 0.5 * self.length + y),
            (self.high, 0.5 * self.length - y),
        ] {
            if let Some(run) = end.run() {
                share = share.min(away / run);
            }
        }
        share.max(0.0)
    }

    /// How far diagonal grooves go around the part while they run out, in mm
    fn steepest_run(&self) -> f64 {
        let GripPattern::Diagonal(degrees) = self.pattern else {
            return 0.0;
        };
        self.runs().fold(0.0, f64::max) * tan(degrees * PI / 180.0).abs()
    }

    /// Checks the numbers, and turns the ends around for a skin that is upside down
    fn checked(self, is_upside_down: bool) -> Result<Self, DetailError> {
        let is_size = |x: f64| x > SPECK && x <= REACH;
        check_depth(self.depth)?;
        if !is_size(self.pitch) {
            return Err(DetailErrorKind::BadPitch.into());
        }
        let runs_fit = self.runs().all(|run| run > SPECK && run <= self.length)
            && self.runs().sum::<f64>() <= self.length;
        if !is_size(self.length) || !runs_fit {
            return Err(DetailErrorKind::BadBand.into());
        }
        self.pattern.check()?;
        Ok(if is_upside_down {
            Self {
                low: self.high,
                high: self.low,
                ..self
            }
        } else {
            self
        })
    }
}

impl Skin {
    /// The surface as a curve that runs around an axis. A flat face has none, and a ball takes the
    /// axis that the upright direction of the skin runs along
    pub(super) fn turning(&self) -> Result<Turned, DetailError> {
        match &self.base {
            Base::Turned(shape) => Ok((**shape).clone()),
            Base::Unrolls(shape) => shape
                .turned()
                .ok_or_else(|| DetailErrorKind::CannotClose.at(self.place(v2(0.0, 0.0), 0.0))),
            Base::Ball(ball) => Ok(ball.turned()?),
        }
    }

    /// The surface around an axis, if the skin stands upright along it
    pub(super) fn turning_upright(&self) -> Result<Turned, DetailError> {
        let shape = self.turning()?;
        if shape.turn.y.x.abs() > 1e-9 {
            let place = self.place(v2(0.0, 0.0), 0.0);
            return Err(DetailErrorKind::Skin(SkinErrorKind::NoDirection).at(place));
        }
        Ok(shape)
    }
}

impl Solid {
    /// Cuts a grip into a cylinder, a cone or any other turned face, outside or in a hole, in a
    /// band around the place
    ///
    /// The grooves are V-shaped and `depth` deep below the surface. Nothing stands out beyond the
    /// surface, so the part still fits where it fitted before. Where a turned face gets wider or
    /// narrower, so do the grooves, and [`Grip`] tells how much. On a ball they run around the axis
    /// that the skin points along. The floor of the grip gets [`START_FACE`](crate::START_FACE),
    /// counted behind the faces of the part
    ///
    /// The grooves have to stay in the surface: over a hole or a groove around the part, or where
    /// they come out on the other side of a wall, they are refused with `OffFace`, and over a step
    /// that is lower than they are deep with `Blocked`. A band with an `Open` end may reach past
    /// the end of the part on that side, and goes out through a lid, a bevel, a shoulder or a
    /// slanted, coped or notched end there
    pub fn gripped(
        &self,
        on: &Skin,
        options: GripOptions,
        tolerance: Tolerance,
    ) -> Result<Grip, DetailError> {
        let Turned { radius, turn, .. } = on.turning_upright()?;
        let o = options.checked(turn.y.y < 0.0)?;
        // an open end leaves the part and does not follow the next face
        let band = o.band();
        let on = on.reaching(Span {
            low: o.low.run().map_or(0.0, |_| band.low),
            high: o.high.run().map_or(0.0, |_| band.high),
        });
        let shape = on.turning()?;
        if let Some(lap) = shape.lap.filter(|&lap| o.length >= lap) {
            let room = Room::Length {
                found: o.length,
                most: lap,
            };
            return Err(DetailError::from(DetailErrorKind::BadBand).with_room(room));
        }
        let crest = on.clear(tolerance);
        let is_deep = o.depth > crest + SPECK;
        if !is_deep {
            return Err(
                DetailError::from(DetailErrorKind::BadDepth).with_room(Room::Depth {
                    found: o.depth,
                    least: crest + SPECK,
                }),
            );
        }
        let count = (TAU * radius / o.pitch).round();
        if count < LEAST_GROOVES {
            // half a groove less than the fewest still rounds up to them
            let room = Room::Length {
                found: o.pitch,
                most: TAU * radius / (LEAST_GROOVES - 0.5),
            };
            return Err(DetailError::from(DetailErrorKind::BadPitch).with_room(room));
        }
        if count > MOST_POINTS as f64 {
            return Err(DetailErrorKind::TooFine.into());
        }
        let grooves = count as usize;
        let reach = shape.stretch(band, Span::at(0.0))?;
        let step = chord_turn(reach.radii.high, tolerance.chord, tolerance.step);
        // a triangle reaches over one point around and over the turn between two rows, together a
        // step at most
        let twist = match o.pattern {
            GripPattern::Diagonal(_) => (o.steepest_run() / radius).max(PI / count),
            GripPattern::Straight | GripPattern::Diamond(_) => 0.0,
        };
        let limits = NetLimits {
            least: ((PI / count + twist) / step).ceil() as usize,
            step,
            tall: reach.row_step(o.depth, tolerance.chord / 2.0, tolerance.step),
        };
        let net = GripNet::new(&o, grooves, radius, limits)?;
        let tool = net.tool(&shape, on.sag, crest, o.depth, tolerance.chord)?;
        let floor = if o.runs_out() {
            Floor::Whole
        } else {
            Floor::Open
        };
        let solid = tool.engrave(self, floor)?;
        match floor {
            Floor::Whole => on.check_way(self, &tool)?,
            Floor::Open => {
                let open = OpenEnds {
                    low: o.low == GripEnd::Open,
                    high: o.high == GripEnd::Open,
                };
                let is_surface = |t: [V3; 3]| on.is_near(t);
                Exits::new(self, &shape, band, open, is_surface)
                    .check(&tool, &solid, is_surface)?;
            }
        }
        let pitch = TAU * radius / count;
        let upright = Upright {
            way: shape.up,
            rises: shape.spot(0.0).way.y * turn.y.y,
        };
        Ok(Grip {
            grooves,
            pitch,
            narrowest_pitch: pitch * reach.radii.low / radius,
            widest_pitch: pitch * reach.radii.high / radius,
            depth: o.depth,
            crest,
            degrees: net.degrees,
            overhang: upright.steepest_on(&solid, START_FACE.behind(self)),
            solid,
        })
    }
}
