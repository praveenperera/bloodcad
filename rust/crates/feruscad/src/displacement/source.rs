//! What lets a part leave its modeled place

use std::fmt;

use feruscad_kernel::{Affine, ORIGIN, REACH, V3, trig};
use feruscad_units::{Angle, Length};

use super::offset::{lean, sides, swing, unit};
use crate::digest::{Digested, Digester};
use crate::fault::{Fault, FaultCode, Result};
use crate::place::Axis;
use crate::point::Point3;
use crate::text::{point_text, way_text};

/// A tilt is less than this, in degrees. No bearing lets a shaft lie down
const MOST_TILT: f64 = 90.0;

/// Directions around an axis in which a single play is looked at
const AROUND: u32 = 8;

/// Components of a direction below this say nothing about which way to go
const NO_WAY: f64 = 1e-9;

/// What the axis and the directions of a play go along with while its part moves
///
/// Both are where the finished object has them when the drive is at zero. For parts that stand still
/// there is no difference
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PlayFrame {
    /// They move with the part, as the bearing in a carriage that slides on a rail
    Part,
    /// They stay where they are, as a bushing in a wall that a rod slides through, or a weight that
    /// pulls down
    World,
}

/// The play of a bearing: how far what it carries can shift and rock
///
/// The three are independent, so the part may be off by all of them at once
///
/// ```
/// use feruscad::{BearingPlay, Direction, degrees, mm};
///
/// # fn main() -> feruscad::Result<()> {
/// let worn = BearingPlay::new(Direction::Z, mm(0.1))?.with_axial(mm(0.05))?.with_tilt(degrees(0.5))?;
/// assert_eq!(worn.radial(), mm(0.1));
/// assert!(BearingPlay::new(Direction::Z, mm(-0.1)).is_err());
/// # Ok(())
/// # }
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BearingPlay {
    axis: Axis,
    radial: Length,
    axial: Length,
    tilt: Angle,
    frame: PlayFrame,
}

/// The room of a shaft in its bore, which lets it sit off the center and lean
///
/// A shaft that is off the center has less room to lean. Where the tilt follows from the length of the
/// bore, each end of the shaft in it stays within the clearance, so it is never counted as off the
/// center and tilted by as much as either allows
///
/// ```
/// use feruscad::{Direction, ShaftClearance, mm};
///
/// # fn main() -> feruscad::Result<()> {
/// // a shaft of 7.8 mm in a bore of 8 mm that holds it over 10 mm
/// let loose = ShaftClearance::diametral(Direction::Z, mm(0.2))?.over(mm(10.0))?;
/// assert_eq!(loose.radial(), mm(0.1));
/// assert!((loose.tilt().in_degrees() - 1.14576).abs() < 1e-5);
/// # Ok(())
/// # }
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShaftClearance {
    axis: Axis,
    radial: Length,
    lean: ShaftLean,
    frame: PlayFrame,
}

/// What limits the tilt of a shaft
#[derive(Clone, Copy, Debug, PartialEq)]
enum ShaftLean {
    /// Something else holds it straight
    Straight,
    /// The ends of a bore of this length
    Over(Length),
    /// Somebody measured it
    Upto(Angle),
}

/// How far a load shifts and turns a part, somewhere between nothing and its limits
///
/// These limits come from a measurement or a calculation of your own. Nothing here knows how stiff a
/// part is
///
/// ```
/// use feruscad::{Direction, LoadDisplacement, Point3, degrees, mm};
///
/// # fn main() -> feruscad::Result<()> {
/// // the end of an arm sags by up to 0.4 mm, and turns down by up to half a degree
/// let sags = LoadDisplacement::toward((mm(0.0), mm(0.0), mm(-0.4)))?
///     .with_turn(Direction::Y, degrees(0.0), degrees(0.5))?;
/// // a belt pulls to either side, and more to the right
/// let pulls = LoadDisplacement::between((mm(-0.1), mm(0.0), mm(0.0)), (mm(0.3), mm(0.0), mm(0.0)))?;
/// # let _ = (sags, pulls);
/// # Ok(())
/// # }
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LoadDisplacement {
    shift: LoadShift,
    turn: Option<LoadTurn>,
    frame: PlayFrame,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum LoadShift {
    /// From nothing to all of this
    Toward(Point3),
    /// Along each axis for itself
    Between(Point3, Point3),
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct LoadTurn {
    around: Axis,
    least: Angle,
    most: Angle,
}

/// One reason why a part is not where it is modeled
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub enum PlaySource {
    /// The play of a bearing
    Bearing(BearingPlay),
    /// The room of a shaft in its bore
    Shaft(ShaftClearance),
    /// What a load does
    Load(LoadDisplacement),
}

impl From<BearingPlay> for PlaySource {
    fn from(own: BearingPlay) -> Self {
        Self::Bearing(own)
    }
}

impl From<ShaftClearance> for PlaySource {
    fn from(own: ShaftClearance) -> Self {
        Self::Shaft(own)
    }
}

impl From<LoadDisplacement> for PlaySource {
    fn from(own: LoadDisplacement) -> Self {
        Self::Load(own)
    }
}

/// A play of zero or more, in reach. A number that is none is refused too
fn play(subject: &str, value: Length) -> Result<Length> {
    if (0.0..=REACH).contains(&value.in_mm()) {
        // not below zero either, as for `unsigned`
        return Ok(value + Length::ZERO);
    }
    let limit = if value.in_mm() > REACH { REACH } else { 0.0 };
    let reason = "a play is 0 mm or more, and in reach";
    Err(Fault::new(FaultCode::OutOfRange, subject, reason).measured(value, Length::mm(limit)))
}

fn tilt(subject: &str, value: Angle) -> Result<Angle> {
    if (0.0..MOST_TILT).contains(&value.in_degrees()) {
        return Ok(value + Angle::degrees(0.0));
    }
    let reason = "a tilt is 0 degrees or more, and less than 90";
    Err(Fault::new(FaultCode::BadAngle, subject, reason))
}

/// The same point without a zero below zero, which would be another digest for the same wish
fn unsigned(p: Point3) -> Point3 {
    p + Point3::ORIGIN
}

fn near(subject: &str, axis: Axis) -> Result<Axis> {
    if V3::from(axis.through).is_in_reach() {
        let through = unsigned(axis.through);
        return Ok(Axis { through, ..axis });
    }
    let reason = "its axis goes through a point that is no place within 1 km";
    Err(Fault::new(FaultCode::OutOfReach, subject, reason))
}

impl BearingPlay {
    /// A bearing whose part can shift by so much from the center, to every side of the axis
    ///
    /// That is half of the play that a gauge shows from one side to the other. The part rocks around
    /// the point that the axis goes [`through`](Axis::through), so put that into the middle of the
    /// bearing
    pub fn new(axis: impl Into<Axis>, radial: Length) -> Result<Self> {
        Ok(Self {
            axis: near("bearing play", axis.into())?,
            radial: play("bearing play, radial", radial)?,
            axial: Length::ZERO,
            tilt: Angle::degrees(0.0),
            frame: PlayFrame::Part,
        })
    }

    /// The same with so much play along the axis, either way
    pub fn with_axial(self, axial: Length) -> Result<Self> {
        let axial = play("bearing play, axial", axial)?;
        Ok(Self { axial, ..self })
    }

    /// The same with an axis that can lean by so much to every side
    pub fn with_tilt(self, most: Angle) -> Result<Self> {
        let tilt = tilt("bearing play, tilt", most)?;
        Ok(Self { tilt, ..self })
    }

    /// The same with another frame. Without this, the bearing goes along with the part
    #[must_use]
    pub fn in_frame(self, frame: PlayFrame) -> Self {
        Self { frame, ..self }
    }

    /// The axis, through the point that the part rocks around
    pub fn axis(self) -> Axis {
        self.axis
    }

    /// How far it shifts from the center
    pub fn radial(self) -> Length {
        self.radial
    }

    /// How far it shifts along the axis, either way
    pub fn axial(self) -> Length {
        self.axial
    }

    /// How far it leans
    pub fn tilt(self) -> Angle {
        self.tilt
    }
}

impl ShaftClearance {
    /// A shaft with so much room on each side when it is in the middle. The axis goes through the middle
    /// of the bore
    pub fn radial_gap(axis: impl Into<Axis>, gap: Length) -> Result<Self> {
        Ok(Self {
            axis: near("shaft clearance", axis.into())?,
            radial: play("shaft clearance", gap)?,
            lean: ShaftLean::Straight,
            frame: PlayFrame::Part,
        })
    }

    /// The same from the difference of the two diameters, which is twice as much
    pub fn diametral(axis: impl Into<Axis>, difference: Length) -> Result<Self> {
        let difference = play("shaft clearance", difference)?;
        Self::radial_gap(axis, difference * 0.5)
    }

    /// The same with the tilt that a bore of this length leaves
    ///
    /// The shaft leans until it touches the bore at both ends, so the tangent of the most tilt is the
    /// difference of the diameters over this length
    pub fn over(self, length: Length) -> Result<Self> {
        if length.in_mm() > 0.0 && length.in_mm() <= REACH {
            let lean = ShaftLean::Over(length);
            return Ok(Self { lean, ..self });
        }
        let reason = "the length that holds a shaft is above 0 mm, and in reach";
        Err(Fault::new(
            FaultCode::NotPositive,
            "shaft clearance, length",
            reason,
        ))
    }

    /// The same with a tilt that somebody knows, up to which the shaft leans wherever it sits
    pub fn with_tilt(self, most: Angle) -> Result<Self> {
        let lean = ShaftLean::Upto(tilt("shaft clearance, tilt", most)?);
        Ok(Self { lean, ..self })
    }

    /// The same with another frame. Without this, the bore goes along with the part
    #[must_use]
    pub fn in_frame(self, frame: PlayFrame) -> Self {
        Self { frame, ..self }
    }

    /// The axis, through the middle of the bore
    pub fn axis(self) -> Axis {
        self.axis
    }

    /// The room on each side when the shaft is in the middle
    pub fn radial(self) -> Length {
        self.radial
    }

    /// The most that the shaft leans
    pub fn tilt(self) -> Angle {
        match self.lean {
            ShaftLean::Straight => Angle::degrees(0.0),
            ShaftLean::Upto(most) => most,
            ShaftLean::Over(length) => {
                let slope = 2.0 * self.radial.in_mm() / length.in_mm();
                Angle::degrees(trig::atan(slope).to_degrees())
            }
        }
    }
}

impl LoadDisplacement {
    /// A load that shifts the part straight toward one side, by all of this at the most
    pub fn toward(shift: impl Into<Point3>) -> Result<Self> {
        let shift = unsigned(shift.into());
        Self::of(LoadShift::Toward(shift), &[shift])
    }

    /// A load that shifts the part along x, y and z, each between its two limits
    ///
    /// Without the load the part is where it is modeled, so zero lies between them
    pub fn between(least: impl Into<Point3>, most: impl Into<Point3>) -> Result<Self> {
        let (least, most) = (unsigned(least.into()), unsigned(most.into()));
        let is_around_zero = [(least.x, most.x), (least.y, most.y), (least.z, most.z)]
            .into_iter()
            .all(|(low, high)| low <= Length::ZERO && high >= Length::ZERO);
        if !is_around_zero {
            let reason = "along each axis, the first limit is 0 mm or below and the second one 0 mm or above";
            return Err(
                Fault::new(FaultCode::OutOfRange, "load displacement", reason)
                    .hint("without a load the part is where it is modeled, so move the part if it always sags"),
            );
        }
        Self::of(LoadShift::Between(least, most), &[least, most])
    }

    fn of(shift: LoadShift, limits: &[Point3]) -> Result<Self> {
        if !limits.iter().all(|&p| V3::from(p).is_in_reach()) {
            let reason = "a load shifts a part by a number of mm that is in reach";
            return Err(Fault::new(
                FaultCode::OutOfReach,
                "load displacement",
                reason,
            ));
        }
        Ok(Self {
            shift,
            turn: None,
            frame: PlayFrame::World,
        })
    }

    /// The same with a turn around an axis, as of what bends or twists under the load
    ///
    /// It goes counterclockwise as seen from the tip of the axis, from the first limit to the second one.
    /// The first one is 0 degrees or below, and the second one 0 degrees or above
    pub fn with_turn(self, around: impl Into<Axis>, least: Angle, most: Angle) -> Result<Self> {
        let around = near("load displacement, turn", around.into())?;
        let (low, high) = (least.in_degrees(), most.in_degrees());
        let is_turn = low > -MOST_TILT && low <= 0.0 && (0.0..MOST_TILT).contains(&high);
        if !is_turn {
            let reason = "a load turns a part from 0 degrees or below to 0 degrees or above, and by less than 90";
            return Err(Fault::new(
                FaultCode::BadAngle,
                "load displacement, turn",
                reason,
            ));
        }
        let turn = Some(LoadTurn {
            around,
            least: least + Angle::degrees(0.0),
            most: most + Angle::degrees(0.0),
        });
        Ok(Self { turn, ..self })
    }

    /// The same with another frame. Without this, the load pulls toward the same side of the world
    /// wherever the part is
    #[must_use]
    pub fn in_frame(self, frame: PlayFrame) -> Self {
        Self { frame, ..self }
    }
}

impl PlaySource {
    /// What its axis and directions go along with
    pub fn frame(&self) -> PlayFrame {
        match self {
            Self::Bearing(own) => own.frame,
            Self::Shaft(own) => own.frame,
            Self::Load(own) => own.frame,
        }
    }

    /// How far a point is from what this turns it around, in mm
    pub(super) fn lever(&self, p: V3) -> f64 {
        match self {
            Self::Bearing(own) => (p - own.axis.through.into()).len(),
            Self::Shaft(own) => (p - own.axis.through.into()).len(),
            Self::Load(own) => own.turn.map_or(0.0, |turn| {
                let along = turn.around.direction.0.vector();
                (p - turn.around.through.into()).cross(along).len()
            }),
        }
    }

    /// The most that this moves any point with at most such a lever, in mm
    ///
    /// The two limits of a load and of a bearing are independent, so shift and turn add up. For a shaft
    /// that its bore holds at both ends, let `u` be its shift in the middle of the bore and `w` that of
    /// one end against the middle. Both `u + w` and `u - w` stay within the clearance, so the squares of
    /// `u` and `w` add up to no more than its square. A point moves by `|u| + lever / half |w|` at the
    /// most, which is what the last case has
    pub(super) fn most_shift(&self, lever: f64) -> f64 {
        match self {
            Self::Bearing(own) => {
                let shift = trig::hypot(own.radial.in_mm(), own.axial.in_mm());
                shift + swing(lever, own.tilt.in_degrees())
            }
            Self::Shaft(own) => {
                let radial = own.radial.in_mm();
                match own.lean {
                    ShaftLean::Straight => radial,
                    ShaftLean::Upto(most) => radial + swing(lever, most.in_degrees()),
                    ShaftLean::Over(length) => {
                        trig::hypot(radial, lever * 2.0 * radial / length.in_mm())
                    }
                }
            }
            Self::Load(own) => {
                let shift = match own.shift {
                    LoadShift::Toward(all) => V3::from(all).len(),
                    LoadShift::Between(least, most) => {
                        let (a, b) = (V3::from(least), V3::from(most));
                        let far = |a: f64, b: f64| a.abs().max(b.abs());
                        let corner = [far(a.x, b.x), far(a.y, b.y), far(a.z, b.z)];
                        corner.iter().map(|x| x * x).sum::<f64>().sqrt()
                    }
                };
                let turn = own.turn.map_or(0.0, |t| t.most.max(-t.least).in_degrees());
                shift + swing(lever, turn)
            }
        }
    }

    /// The directions that this one shifts along by itself: its axis and two at right angles to it
    pub(super) fn ways(&self) -> [V3; 3] {
        let along = match self {
            Self::Bearing(own) => own.axis.direction,
            Self::Shaft(own) => own.axis.direction,
            Self::Load(_) => crate::place::Direction::Z,
        };
        let along = along.0.vector();
        let (x, y) = sides(along);
        [x, y, along]
    }

    /// The place that carries the point `p` farthest toward `way`, to the first order
    pub(super) fn toward(&self, p: V3, way: V3) -> Affine {
        match self {
            Self::Bearing(own) => {
                let across = unit(own.across(way));
                let along = own.axis.direction.0.vector();
                let shift = across * own.radial.in_mm()
                    + along * (own.axial.in_mm() * sign(way.dot(along)));
                let leans = unit(gain(own.axis, p, way));
                lean(own.axis, leans, own.tilt.in_degrees()).then(Affine::shift(shift))
            }
            Self::Shaft(own) => {
                let radial = own.radial.in_mm();
                let straight = across(own.axis, way);
                let leaning = gain(own.axis, p, way);
                match own.lean {
                    ShaftLean::Straight => Affine::shift(unit(straight) * radial),
                    ShaftLean::Upto(most) => lean(own.axis, unit(leaning), most.in_degrees())
                        .then(Affine::shift(unit(straight) * radial)),
                    // the two ends of the shaft in its bore are free of each other
                    ShaftLean::Over(length) => {
                        let leaning = leaning * (2.0 / length.in_mm());
                        own.with_ends(
                            unit(straight + leaning) * radial,
                            unit(straight - leaning) * radial,
                            length,
                        )
                    }
                }
            }
            Self::Load(own) => {
                let shift = match own.shift {
                    LoadShift::Toward(all) => {
                        let all = V3::from(all);
                        all * f64::from(u8::from(all.dot(way) > 0.0))
                    }
                    LoadShift::Between(least, most) => {
                        let (a, b) = (V3::from(least), V3::from(most));
                        let pick = |way: f64, low: f64, high: f64| match sign(way) {
                            s if s > 0.0 => high,
                            s if s < 0.0 => low,
                            _ => 0.0,
                        };
                        feruscad_kernel::v3(
                            pick(way.x, a.x, b.x),
                            pick(way.y, a.y, b.y),
                            pick(way.z, a.z, b.z),
                        )
                    }
                };
                let turned = own.turn.map_or(Affine::IDENTITY, |turn| {
                    let r = p - turn.around.through.into();
                    let gains = turn.around.direction.0.vector().dot(r.cross(way));
                    let angle = match sign(gains) {
                        s if s > 0.0 => turn.most,
                        s if s < 0.0 => turn.least,
                        _ => Angle::degrees(0.0),
                    };
                    Affine::turn(angle.in_degrees(), turn.around.into())
                });
                turned.then(Affine::shift(shift))
            }
        }
    }

    /// The extreme places of each kind of play alone: off the center to eight sides, along the axis both
    /// ways and leaning to eight sides, or each limit of a load
    pub(super) fn extremes(&self) -> Vec<Affine> {
        let [x, y, _] = self.ways();
        let around: Vec<V3> = (0..AROUND)
            .map(|k| {
                let (s, c) = trig::sin_cos_degrees(360.0 * f64::from(k) / f64::from(AROUND));
                x * c + y * s
            })
            .collect();
        let shifts = |far: Length| {
            let far = far.in_mm();
            around.iter().map(move |&way| Affine::shift(way * far))
        };
        let tilts = |axis: Axis, most: Angle| {
            let most = most.in_degrees();
            around.iter().map(move |&way| lean(axis, way, most))
        };
        let mut all: Vec<Affine> = Vec::new();
        match self {
            Self::Bearing(own) => {
                all.extend(shifts(own.radial));
                let along = own.axis.direction.0.vector() * own.axial.in_mm();
                all.extend([along, ORIGIN - along].map(Affine::shift));
                all.extend(tilts(own.axis, own.tilt));
            }
            Self::Shaft(own) => {
                all.extend(shifts(own.radial));
                all.extend(tilts(own.axis, own.tilt()));
            }
            Self::Load(own) => {
                match own.shift {
                    LoadShift::Toward(most) => all.push(Affine::shift(most.into())),
                    LoadShift::Between(least, most) => {
                        let ends = [V3::from(least), V3::from(most)];
                        all.extend((0..8).map(|k: usize| {
                            Affine::shift(feruscad_kernel::v3(
                                ends[k & 1].x,
                                ends[(k >> 1) & 1].y,
                                ends[(k >> 2) & 1].z,
                            ))
                        }));
                    }
                }
                if let Some(turn) = own.turn {
                    all.extend(
                        [turn.least, turn.most]
                            .map(|a| Affine::turn(a.in_degrees(), turn.around.into())),
                    );
                }
            }
        }
        all
    }
}

impl BearingPlay {
    fn across(self, way: V3) -> V3 {
        across(self.axis, way)
    }
}

impl ShaftClearance {
    /// Where the shaft is when its axis is off by these at the far and the near end of the bore
    fn with_ends(self, far: V3, near: V3, length: Length) -> Affine {
        let (shift, leans) = ((far + near) * 0.5, (far - near) * 0.5);
        let slope = leans.len() * 2.0 / length.in_mm();
        lean(self.axis, unit(leans), trig::atan(slope).to_degrees()).then(Affine::shift(shift))
    }
}

/// What of a way goes to the side of an axis
fn across(axis: Axis, way: V3) -> V3 {
    let along = axis.direction.0.vector();
    way - along * way.dot(along)
}

/// How much a lean of the axis carries the point `p` toward `way`, by the side that it leans to
///
/// A lean toward a side `s` turns around `axis x s`, so the point moves with `(axis x s) x r`, and
/// what of that goes toward `way` is `s . ((r x way) x axis)`
fn gain(axis: Axis, p: V3, way: V3) -> V3 {
    let r = p - axis.through.into();
    r.cross(way).cross(axis.direction.0.vector())
}

/// 1, -1, or 0 for what is only rounding
fn sign(x: f64) -> f64 {
    if x.abs() <= NO_WAY { 0.0 } else { x.signum() }
}

impl fmt::Display for PlaySource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let line = |axis: Axis| {
            format!(
                "along {} through {}",
                way_text(axis.direction.0),
                point_text(axis.through.into())
            )
        };
        match self {
            Self::Bearing(own) => write!(
                f,
                "a bearing {} with {} of radial and {} of axial play and {} of tilt",
                line(own.axis),
                own.radial,
                own.axial,
                own.tilt
            )?,
            Self::Shaft(own) => {
                write!(
                    f,
                    "a shaft {} with {} of room on each side",
                    line(own.axis),
                    own.radial
                )?;
                match own.lean {
                    ShaftLean::Straight => {}
                    ShaftLean::Over(length) => write!(f, " over a length of {length}")?,
                    ShaftLean::Upto(most) => write!(f, " and {most} of tilt")?,
                }
            }
            Self::Load(own) => {
                match own.shift {
                    LoadShift::Toward(all) => {
                        write!(
                            f,
                            "a load that shifts it by up to {} mm",
                            point_text(all.into())
                        )?;
                    }
                    LoadShift::Between(least, most) => write!(
                        f,
                        "a load that shifts it from {} to {} mm",
                        point_text(least.into()),
                        point_text(most.into())
                    )?,
                }
                if let Some(turn) = own.turn {
                    write!(
                        f,
                        " and turns it from {} to {} {}",
                        turn.least,
                        turn.most,
                        line(turn.around)
                    )?;
                }
            }
        }
        // the usual frame goes without a word
        match (self, self.frame()) {
            (Self::Load(_), PlayFrame::Part) => write!(f, ", in directions that go along with it"),
            (Self::Bearing(_) | Self::Shaft(_), PlayFrame::World) => {
                write!(f, ", which stays where it is while the part moves")
            }
            _ => Ok(()),
        }
    }
}

impl Digested for PlayFrame {
    fn digest_into(&self, d: &mut Digester) {
        d.text(match self {
            Self::Part => "of the part",
            Self::World => "of the world",
        });
    }
}

impl Digested for PlaySource {
    fn digest_into(&self, d: &mut Digester) {
        match self {
            Self::Bearing(own) => {
                d.text("bearing");
                own.digest_into(d);
            }
            Self::Shaft(own) => {
                d.text("shaft");
                own.digest_into(d);
            }
            Self::Load(own) => {
                d.text("load");
                own.digest_into(d);
            }
        }
    }
}

impl Digested for BearingPlay {
    fn digest_into(&self, d: &mut Digester) {
        let Self {
            axis,
            radial,
            axial,
            tilt,
            frame,
        } = self;
        d.all(&[axis, radial, axial, tilt, frame]);
    }
}

impl Digested for ShaftClearance {
    fn digest_into(&self, d: &mut Digester) {
        let Self {
            axis,
            radial,
            lean,
            frame,
        } = self;
        d.all(&[axis, radial, lean, frame]);
    }
}

impl Digested for ShaftLean {
    fn digest_into(&self, d: &mut Digester) {
        match self {
            Self::Straight => d.text("straight"),
            Self::Over(length) => {
                d.text("over");
                length.digest_into(d);
            }
            Self::Upto(most) => {
                d.text("up to");
                most.digest_into(d);
            }
        }
    }
}

impl Digested for LoadDisplacement {
    fn digest_into(&self, d: &mut Digester) {
        let Self { shift, turn, frame } = self;
        d.all(&[shift, turn, frame]);
    }
}

impl Digested for LoadShift {
    fn digest_into(&self, d: &mut Digester) {
        match self {
            Self::Toward(all) => {
                d.text("toward");
                all.digest_into(d);
            }
            Self::Between(least, most) => {
                d.text("between");
                d.all(&[least, most]);
            }
        }
    }
}

impl Digested for LoadTurn {
    fn digest_into(&self, d: &mut Digester) {
        let Self {
            around,
            least,
            most,
        } = self;
        d.all(&[around, least, most]);
    }
}
