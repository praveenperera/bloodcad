//! The sizes of involute gears: circles, angles, and the feet of their teeth

mod bevel;
mod drive;
mod error;
mod foot;
mod outline;
mod pair;
mod planetary;
mod rack;
mod ring_fit;
mod room;
mod solid;
#[cfg(test)]
mod tests;
mod wall;
mod worm;

use std::f64::consts::{FRAC_PI_2, PI};

use crate::tolerance::{REACH, SPECK};
use crate::trig::{acos, atan, cos, sin, tan};

pub use bevel::{BevelGears, BevelSpec, bevel_gears};
pub use drive::GearDrive;
pub use error::GearError;
pub use pair::{GearMesh, mesh_gears};
pub use planetary::{
    GearWarning, GivesWay, PlanetPlacement, PlanetaryBase, PlanetaryFault, PlanetaryGear,
    PlanetaryGearOptions, PlanetaryLayout, PlanetarySet, PlanetarySetSpec, PlanetarySpec, RingWall,
    ToothStress, TrainStress, planetary_gear, planetary_layout, print_in_place_planetary,
    validate_planetary,
};
pub use rack::{Rack, RackSpec, gear_rack, mesh_rack};
use solid::external_geometry;
pub use solid::{ExternalGearOptions, Gear, InternalGearOptions, external_gear, internal_gear};
pub use worm::{WormDrive, WormSizes, WormSpec, worm_drive};

pub(crate) use foot::polar;
use foot::{Cutter, Foot};

/// Which way the teeth lean. Gears side by side need opposite hands, and a gear in a ring the same
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(missing_docs, reason = "both hands are explained above")]
pub enum GearHand {
    Right,
    Left,
}

impl GearHand {
    /// The other hand
    #[must_use]
    pub fn other(self) -> Self {
        match self {
            Self::Right => Self::Left,
            Self::Left => Self::Right,
        }
    }
}

/// How the teeth run along the axis
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Teeth {
    /// A spur gear
    Straight,
    /// Teeth that wind around the axis, which run more quietly but push sideways
    Helical {
        /// The lean against the axis at the pitch circle, above 0 and up to 60
        degrees: f64,
        /// The way they lean
        hand: GearHand,
    },
    /// Helical teeth that turn back at half the thickness, so nothing pushes sideways
    Herringbone {
        /// The lean against the axis at the pitch circle, above 0 and up to 60
        degrees: f64,
        /// That of the lower half
        hand: GearHand,
    },
}

impl Teeth {
    /// The same lean with the other hand
    #[must_use]
    pub fn mirrored(self) -> Self {
        match self {
            Self::Straight => Self::Straight,
            Self::Helical { degrees, hand } => Self::Helical {
                degrees,
                hand: hand.other(),
            },
            Self::Herringbone { degrees, hand } => Self::Herringbone {
                degrees,
                hand: hand.other(),
            },
        }
    }

    /// Whether the teeth turn back at half the thickness
    pub(crate) fn turns_back(self) -> bool {
        matches!(self, Self::Herringbone { .. })
    }

    /// The lean in radians, positive for the right hand
    pub(crate) fn helix(self) -> Result<f64, GearError> {
        let (degrees, hand) = match self {
            Self::Straight => return Ok(0.0),
            Self::Helical { degrees, hand } | Self::Herringbone { degrees, hand } => {
                (degrees, hand)
            }
        };
        if !(degrees > 0.0 && degrees <= 60.0) {
            return Err(GearError::BadHelix);
        }
        Ok(match hand {
            GearHand::Right => radians(degrees),
            GearHand::Left => -radians(degrees),
        })
    }
}

/// Where the module and the pressure angle of leaning teeth are measured. Straight teeth are the
/// same both ways
///
/// The height of the teeth goes by the same module. So of two gears with the same number, the one
/// measured across the axis has the taller teeth
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToothPlane {
    /// Square to the teeth, as the tools that cut metal gears have it. The gear grows wider as its
    /// teeth lean more
    Normal,
    /// In a flat cut across the axis, where each tooth takes a module of the pitch diameter however
    /// far it leans. The cut looks like that of a spur gear with the same sizes
    Transverse,
}

/// The size of the teeth of one gear
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GearSpec {
    /// Their number, 4 or more
    pub teeth: usize,
    /// The pitch diameter of a spur gear in mm for each tooth
    pub module: f64,
    /// How the module and the pressure angle are measured if the teeth lean
    pub plane: ToothPlane,
    /// In degrees
    pub pressure_angle: f64,
    /// The profile shift in modules
    pub shift: f64,
    /// The extra depth of the root in modules. The facets between the teeth of a ring stand in by up
    /// to the chord of the tolerance, so a gear inside needs more than that
    pub clearance: f64,
    /// The millimeters taken off each flank along the pitch circle. A tooth between two others then
    /// has the thinning of both gears as its gap on either side
    pub flank_thinning: f64,
    /// How much shorter the teeth are at the tip in modules. A ring needs it when
    /// [`GearMesh::tip_cut`] says so
    pub tip_cut: f64,
    /// How much deeper the feet of the teeth are hollowed in modules, for the tips of ring teeth
    /// around this gear. The tips and the core at the root circle keep their size. A gear needs it
    /// when [`GearMesh::foot_relief`] says so
    pub foot_relief: f64,
    /// How they run along the axis
    pub lean: Teeth,
}

impl GearSpec {
    /// Straight teeth at 20 degrees with a root clearance of 0.25 modules and no play
    pub fn new(teeth: usize, module: f64) -> Self {
        Self {
            teeth,
            module,
            plane: ToothPlane::Normal,
            pressure_angle: 20.0,
            shift: 0.0,
            clearance: 0.25,
            flank_thinning: 0.0,
            tip_cut: 0.0,
            foot_relief: 0.0,
            lean: Teeth::Straight,
        }
    }

    pub(crate) fn count(&self) -> f64 {
        self.teeth as f64
    }
}

/// An external gear has teeth that point out, an internal gear is a ring with teeth that point in
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(missing_docs, reason = "both kinds are explained above")]
pub enum GearKind {
    External,
    Internal,
}

/// The circles and angles of a gear that can be drawn, in millimeters and radians, in a cut across
/// its axis
///
/// For a ring, the tooth is the space between its teeth, which has the shape of a mating gear
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GearGeometry {
    kind: GearKind,
    spec: GearSpec,
    helix: f64,
    /// The pressure angle across the axis
    angle: f64,
    /// The pressure angle square to the teeth
    square: f64,
    pitch: f64,
    base: f64,
    tip: f64,
    root: f64,
    half_tooth: f64,
    /// How far the involute has rolled where it starts
    flank_start: f64,
    /// How far the involute has rolled where it ends
    flank_end: f64,
    foot: Foot,
}

/// `tan a - a` for an angle in radians, the turn of an involute
pub(crate) fn involute(angle: f64) -> f64 {
    tan(angle) - angle
}

pub(crate) fn radians(degrees: f64) -> f64 {
    degrees * PI / 180.0
}

/// The size if it is above 0 and in reach
pub(crate) fn positive(x: f64, wrong: GearError) -> Result<f64, GearError> {
    if x > 0.0 && x <= REACH {
        Ok(x)
    } else {
        Err(wrong)
    }
}

/// The value between `low` and `high` where `under` turns from true to false
fn turning_point(low: f64, high: f64, under: impl Fn(f64) -> bool) -> f64 {
    let (mut a, mut b) = (low, high);
    for _ in 0..60 {
        let middle = f64::midpoint(a, b);
        if under(middle) {
            a = middle;
        } else {
            b = middle;
        }
    }
    f64::midpoint(a, b)
}

impl GearGeometry {
    /// The circles and angles of a gear
    pub fn new(spec: GearSpec, kind: GearKind) -> Result<Self, GearError> {
        let is_external = kind == GearKind::External;
        if spec.teeth < 4 {
            return Err(GearError::TooFewTeeth);
        }
        let m = positive(spec.module, GearError::BadModule)?;
        check_teeth(
            spec.pressure_angle,
            spec.clearance,
            spec.flank_thinning,
            || {
                if spec.shift.is_finite() {
                    Ok(())
                } else {
                    Err(GearError::BadShift)
                }
            },
        )?;
        if !(spec.tip_cut >= 0.0 && spec.tip_cut.is_finite()) {
            return Err(GearError::BadTipCut);
        }
        let has_known_feet = (0.0..=REACH).contains(&spec.foot_relief);
        if !has_known_feet || (!is_external && spec.foot_relief > 0.0) {
            return Err(GearError::BadFootRelief);
        }
        let helix = spec.lean.helix()?;
        let z = spec.count();
        let given = radians(spec.pressure_angle);
        let lean = cos(helix);
        // leaning teeth are wider in a cut across the axis
        let (angle, square, pitch) = match spec.plane {
            ToothPlane::Normal => (atan(tan(given) / lean), given, z * m / (2.0 * lean)),
            ToothPlane::Transverse => (given, atan(tan(given) * lean), z * m / 2.0),
        };
        let base = pitch * cos(angle);
        let thinning = spec.flank_thinning / pitch;
        let even_half = (FRAC_PI_2 + 2.0 * spec.shift * tan(given)) / z;
        let (tip, root, half_tooth) = match kind {
            GearKind::External => (
                pitch + m * (1.0 + spec.shift - spec.tip_cut),
                pitch - m * (1.0 + spec.clearance - spec.shift),
                even_half - thinning,
            ),
            // a thinner ring tooth leaves a wider space
            GearKind::Internal => (
                pitch - m * (1.0 - spec.shift - spec.tip_cut),
                pitch + m * (1.0 + spec.clearance + spec.shift),
                even_half + thinning,
            ),
        };
        let (inner, outer) = (tip.min(root), tip.max(root));
        let has_core = inner > 0.0;
        if !has_core {
            return Err(GearError::ClosedRoot);
        }
        if is_external != (tip > root) || outer <= base {
            return Err(GearError::NoFlank);
        }
        let g = Self {
            kind,
            spec,
            helix,
            angle,
            square,
            pitch,
            base,
            tip,
            root,
            half_tooth,
            flank_start: if inner > base {
                acos(base / inner)
            } else {
                0.0
            },
            flank_end: acos(base / outer),
            foot: Foot::Bare,
        };
        // an edge narrower than a speck would vanish in an operation
        let has_tip = g.half_angle(g.flank_end) * outer > SPECK;
        if !has_tip {
            return Err(GearError::PointedTooth);
        }
        if is_external {
            let space = 2.0 * pitch * (PI / z - half_tooth);
            return g.joined(Cutter::of(&g, space)?)?.with_flank();
        }
        let has_space = (PI / z - g.half_angle(g.flank_start)) * inner > SPECK;
        if !has_space {
            return Err(GearError::ClosedRoot);
        }
        g.rounded().with_flank()
    }

    /// Refuses a gear if its root reaches the tips of the teeth, so that nothing of the involute is
    /// left
    fn with_flank(self) -> Result<Self, GearError> {
        let rolled = self.base * (tan(self.flank_end) - tan(self.flank_start));
        if rolled > SPECK {
            Ok(self)
        } else {
            Err(GearError::NoFlank)
        }
    }

    /// The same external gear with teeth that reach to a radius, or as far as they stay `land` wide at
    /// their tips. They never get shorter, also when they are narrower than that already
    fn reaching(self, radius: f64, land: f64) -> Self {
        let is_wide = |tip: f64| 2.0 * tip * self.half_angle(acos(self.base / tip)) >= land;
        let tip = if radius <= self.tip || !is_wide(self.tip) {
            self.tip
        } else if is_wide(radius) {
            radius
        } else {
            turning_point(self.tip, radius, is_wide)
        };
        Self {
            tip,
            flank_end: acos(self.base / tip),
            ..self
        }
    }

    /// Half the angle of a tooth where the involute has rolled this far
    fn half_angle(&self, roll: f64) -> f64 {
        self.half_tooth + involute(self.angle) - involute(roll)
    }

    /// Whether the teeth point out or in
    pub fn kind(&self) -> GearKind {
        self.kind
    }

    /// The size that the geometry was made from
    pub fn spec(&self) -> GearSpec {
        self.spec
    }

    /// Where the gear rolls on another without slipping, if neither is shifted
    pub fn pitch_radius(&self) -> f64 {
        self.pitch
    }

    /// Where the involutes start
    pub fn base_radius(&self) -> f64 {
        self.base
    }

    /// The outer radius of an external gear and the inner one of a ring
    pub fn tip_radius(&self) -> f64 {
        self.tip
    }

    /// The inner radius of an external gear and the outer one of the tooth spaces of a ring
    pub fn root_radius(&self) -> f64 {
        self.root
    }

    /// The pressure angle in a cut across the axis, in radians
    pub fn pressure_angle(&self) -> f64 {
        self.angle
    }

    /// Half the angle of a tooth on the pitch circle, with shift and thinning
    pub fn half_tooth_angle(&self) -> f64 {
        self.half_tooth
    }

    /// The pressure angle of the involute on the outer circle
    pub fn tip_pressure_angle(&self) -> f64 {
        acos(self.base / self.tip.max(self.root))
    }

    /// Where the root ends and the involute starts, or where it ends in a ring
    pub fn flank_radius(&self) -> f64 {
        let roll = match self.kind {
            GearKind::Internal => self.flank_end,
            GearKind::External => self.flank_start,
        };
        self.base / cos(roll)
    }

    /// The angle from one tooth to the next
    pub fn tooth_pitch(&self) -> f64 {
        2.0 * PI / self.spec.count()
    }

    /// The width of a tooth along the pitch circle in millimeters
    pub fn tooth_thickness(&self) -> f64 {
        2.0 * self.half_tooth * self.pitch
    }

    /// The shift in modules that is missing to keep a rack from cutting into the flanks, always 0
    /// for a ring
    ///
    /// The teeth of such a gear are thinner at the root and touch for a shorter time. What a
    /// `foot_relief` takes away on purpose does not count
    pub fn undercut(&self) -> f64 {
        if self.spec.foot_relief > 0.0 {
            // a shallower rack leaves more of the tooth, so this gear exists too
            let plain = GearSpec {
                foot_relief: 0.0,
                ..self.spec
            };
            return Self::new(plain, self.kind).map_or(0.0, |g| g.undercut());
        }
        let Foot::Cut(cutter) = self.foot else {
            return 0.0;
        };
        let sine = sin(self.angle);
        ((cutter.straight(self.square) - self.pitch * sine * sine) / self.spec.module).max(0.0)
    }

    /// How far the teeth touch along the line of contact, in a cut across the axes
    ///
    /// `across` is the distance along that line between the points where it leaves the two base
    /// circles
    fn contact_length(&self, other: &Self, across: f64) -> f64 {
        let (start, end) = (
            other.base * tan(other.flank_start),
            other.base * tan(other.flank_end),
        );
        let (from, to) = match other.kind {
            GearKind::Internal => (start - across, end - across),
            GearKind::External => (across - end, across - start),
        };
        let own_end = self.base * tan(self.flank_end);
        let own_start = self.base * tan(self.flank_start);
        (own_end.min(to) - own_start.max(from)).max(0.0)
    }

    /// How far the involute rolls between its start and the pressure angle, and from there to its
    /// end, along the base circle
    pub(crate) fn rolls(&self) -> [f64; 2] {
        let middle = tan(self.angle);
        [
            self.base * (middle - tan(self.flank_start)),
            self.base * (tan(self.flank_end) - middle),
        ]
    }

    /// The distance between teeth along the line of contact
    pub(crate) fn base_pitch(&self) -> f64 {
        self.base * self.tooth_pitch()
    }

    /// How many more teeth touch because they lean, as the contact wanders along them
    pub(crate) fn overlap(&self, thickness: f64) -> f64 {
        // both halves of a herringbone tooth touch at the same time, so only the length of one
        // counts
        let length = if self.spec.lean.turns_back() {
            thickness / 2.0
        } else {
            thickness
        };
        self.twist(length).abs() / self.tooth_pitch()
    }

    /// The turn from one end to the other in radians, for the part that leans one way
    fn twist(&self, length: f64) -> f64 {
        length * tan(self.helix) / self.pitch
    }

    /// The angle in radians at which gears with shifts press on each other
    ///
    /// `shift` and `teeth` are sums for two external gears, and the ring less the gear inside for a
    /// ring
    fn working_angle(&self, shift: f64, teeth: f64) -> Result<f64, GearError> {
        if shift == 0.0 {
            return Ok(self.angle);
        }
        let target =
            involute(self.angle) + 2.0 * shift * tan(radians(self.spec.pressure_angle)) / teeth;
        let (low, high): (f64, f64) = (1e-4, FRAC_PI_2 - 1e-6);
        if !(target >= involute(low) && target <= involute(high)) {
            return Err(GearError::ShiftOutOfRange);
        }
        Ok(turning_point(low, high, |a| involute(a) < target))
    }

    /// Whether teeth of these sizes are like those of the gear
    pub(crate) fn has_teeth_like(
        &self,
        module: f64,
        pressure_angle: f64,
        plane: ToothPlane,
    ) -> bool {
        self.spec.module == module
            && self.spec.pressure_angle == pressure_angle
            && (self.spec.plane == plane || self.helix == 0.0)
    }
}

/// Refuses teeth that are thicker than their spaces, which run into each other in a pair. A single
/// gear may have them, for another one that is thinner
pub(crate) fn refuse_thicker(flank_thinning: f64) -> Result<(), GearError> {
    if flank_thinning < 0.0 {
        Err(GearError::BadBacklash)
    } else {
        Ok(())
    }
}

/// Refuses numbers that no tooth of any kind can have. `shift` comes between the others, so that
/// the first wrong number is always the one that is told
pub(crate) fn check_teeth(
    pressure_angle: f64,
    clearance: f64,
    flank_thinning: f64,
    shift: impl FnOnce() -> Result<(), GearError>,
) -> Result<(), GearError> {
    if !(pressure_angle > 0.0 && pressure_angle < 90.0) {
        return Err(GearError::BadPressureAngle);
    }
    shift()?;
    if !(clearance >= 0.0 && clearance.is_finite()) {
        return Err(GearError::BadClearance);
    }
    if !flank_thinning.is_finite() {
        return Err(GearError::BadBacklash);
    }
    Ok(())
}
