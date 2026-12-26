//! Screws and bolts by their standards, as solids, holes and room for the tool

use std::fmt;

use feruscad_units::{Angle, Length};

use super::size::{HoleFit, MetricSize, checked, not_below_zero};
use crate::digest::{Digested, Digester};
use crate::drawing::{Drawing, Loop};
use crate::fault::{Fault, FaultCode, Result};
use crate::path::Path;
use crate::place::{Direction, Move, Plane};
use crate::point::{Point2, Point3};
use crate::solid::Solid;

/// How far a tool shape starts above the face that it works on, so that both do not touch
const LIFT: f64 = 0.05;

/// The head of a screw, which decides its standard
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FastenerKind {
    /// A cylinder with a hexagon socket, after ISO 4762
    SocketHeadCap,
    /// A low dome with a hexagon socket, after ISO 7380-1. The standard starts at M3
    ButtonHead,
    /// A cone of 90 degrees with a hexagon socket, after ISO 10642. It is also known as a flat head
    Countersunk,
    /// A hexagon for a wrench, after ISO 4014, or after ISO 4017 when the thread goes up to the head
    HexBolt,
}

impl FastenerKind {
    /// The standard that its sizes come from
    pub fn standard(self) -> &'static str {
        match self {
            Self::SocketHeadCap => "ISO 4762",
            Self::ButtonHead => "ISO 7380-1",
            Self::Countersunk => "ISO 10642",
            Self::HexBolt => "ISO 4014",
        }
    }
}

/// The sizes of a head, the largest that its standard allows
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct Head {
    /// The widest circle around it. For a cone it is the sharp edge, which no real head reaches. For a
    /// hexagon it goes through sharp corners
    pub diameter: Length,
    /// How high it is. A countersunk head has it inside of the length of the screw
    pub height: Length,
    /// Across the flats of the socket, or of the hexagon of a bolt. It is the size of the tool
    pub across_flats: Length,
    /// The least size across the corners of the hexagon of a bolt, after its standard
    pub across_corners: Option<Length>,
    /// The least depth of the hexagon socket
    pub socket_depth: Option<Length>,
}

/// What turns a screw
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DriveTool {
    /// A straight hex key or the bit of a driver, as wide as the corners of its hexagon
    HexKey,
    /// A socket for a square drive of 6.3 mm, with the widest diameters of ISO 2725-1
    Socket,
    /// Something round with this diameter, such as the handle of a driver or a chuck
    Round(Length),
}

/// A metric screw or bolt of steel
///
/// Its solids stand around the z axis with the head up, and the origin is where it is measured from:
/// under the head, or at the top of a countersunk one
///
/// ```
/// use feruscad::{Fastener, FastenerKind, MetricSize, mm};
///
/// let screw = Fastener::new(FastenerKind::SocketHeadCap, MetricSize::M4, mm(16.0))?;
/// assert_eq!(screw.head().diameter, mm(7.0));
/// assert_eq!(screw.solid()?.bounds().high().z, mm(4.0));
/// # Ok::<(), feruscad::Fault>(())
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fastener {
    kind: FastenerKind,
    size: MetricSize,
    length: Length,
    thread: Length,
}

/// The hole for a screw and its head
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HoleOptions {
    /// How wide the clearance hole is
    pub fit: HoleFit,
    /// Whether the head goes into the part. A countersunk head always does
    pub is_recessed: bool,
    /// The gap around the head in its counterbore, or around the socket of a bolt. A countersink has
    /// none
    pub head_gap: Length,
    /// How far the top of the head lies below the face of the part
    pub sink: Length,
    /// How far down the clearance hole goes from where the screw is measured. Below it the hole is as
    /// narrow as the screw needs for its thread. All the way when left out
    pub grip: Option<Length>,
    /// How much deeper than the screw the hole is
    pub tip: Length,
}

impl Default for HoleOptions {
    /// A medium hole that is 1 mm deeper than the screw, with a recess for a flush head and 0.5 mm
    /// around it
    fn default() -> Self {
        Self {
            fit: HoleFit::Medium,
            is_recessed: true,
            head_gap: Length::mm(0.5),
            sink: Length::ZERO,
            grip: None,
            tip: Length::mm(1.0),
        }
    }
}

/// An outline of radii and heights, turned around the z axis
pub(super) fn turned(outline: &Drawing) -> Result<Solid> {
    let upright = Plane::facing(Point3::ORIGIN, -Direction::Y)?;
    outline.revolve_on(upright, Direction::Z, Angle::degrees(360.0))
}

/// The same from the corners of the outline, in mm
pub(super) fn lathe(corners: &[(f64, f64)]) -> Result<Solid> {
    let corners: Vec<Point2> = corners
        .iter()
        .map(|&(r, z)| Point2::new(Length::mm(r), Length::mm(z)))
        .collect();
    turned(&Loop::polygon(&corners)?.drawing())
}

/// A hexagon from one height to another
pub(super) fn hexagon(across: Length, from: Length, to: Length) -> Result<Solid> {
    let foot = Plane::facing(Point3::new(Length::ZERO, Length::ZERO, from), Direction::Z)?;
    Loop::regular(6, across)?
        .drawing()
        .extrude_on(foot, to - from)
}

/// Across the sharp corners of a hexagon
pub(super) fn corners(across: Length) -> Length {
    across * (1.0 / Angle::degrees(30.0).cos())
}

/// Refuses a room for a tool that ends where it starts, a little above the head
pub(super) fn checked_access(length: Length) -> Result<Length> {
    let what = "room for the tool of a screw";
    checked(what, length)?;
    let least = Length::mm(LIFT);
    if length > least {
        return Ok(length);
    }
    let reason = format!("it starts {least} above the head, so it has to be longer than that");
    Err(Fault::new(FaultCode::OutOfRange, what, reason).measured(length, least))
}

impl Fastener {
    /// The longest thread that every length has under its head: twice the diameter and 12 mm
    const THREAD_MORE: f64 = 12.0;

    /// A screw of this length. Only a countersunk one has its head inside of the length
    ///
    /// Its thread is twice the diameter and 12 mm long, which is the reference length of ISO 4762,
    /// ISO 10642 and ISO 4014, or as long as the shank if that is shorter. Shorter screws often have a
    /// little more. [`fully_threaded`](Self::fully_threaded) is for the others
    pub fn new(kind: FastenerKind, size: MetricSize, length: Length) -> Result<Self> {
        let own = Self {
            kind,
            size,
            length,
            thread: length,
        };
        let name = own.to_string();
        if kind == FastenerKind::ButtonHead && size < MetricSize::M3 {
            let reason = "ISO 7380-1 starts at M3";
            return Err(Fault::new(FaultCode::OutOfRange, name, reason)
                .hint("use a socket head cap screw, or one of M3 or more"));
        }
        checked(&name, length)?;
        let shank = own.shank();
        if shank <= size.pitch() {
            let reason = "nothing is left of its thread below the head";
            let least = own.length - shank + size.pitch();
            return Err(Fault::new(FaultCode::OutOfRange, name, reason).measured(length, least));
        }
        let most = size.diameter() * 2.0 + Length::mm(Self::THREAD_MORE);
        Ok(Self {
            thread: shank.min(most),
            ..own
        })
    }

    /// The same with a thread up to the head, such as a bolt after ISO 4017
    #[must_use]
    pub fn fully_threaded(self) -> Self {
        Self {
            thread: self.shank(),
            ..self
        }
    }

    /// The same with a thread of this length, counted from the tip
    pub fn with_thread(self, thread: Length) -> Result<Self> {
        let shank = self.shank();
        if thread > Length::ZERO && thread <= shank {
            return Ok(Self { thread, ..self });
        }
        let reason = "the thread is above 0 mm long, and no longer than the shank";
        Err(Fault::new(FaultCode::OutOfRange, self.to_string(), reason).measured(thread, shank))
    }

    /// The kind of its head
    pub fn kind(self) -> FastenerKind {
        self.kind
    }

    /// The size of its thread
    pub fn size(self) -> MetricSize {
        self.size
    }

    /// The length by which it is sold
    pub fn length(self) -> Length {
        self.length
    }

    /// How long its thread is, counted from the tip
    pub fn thread_length(self) -> Length {
        self.thread
    }

    /// How far the head reaches down from where the screw is measured from
    pub(super) fn head_depth(self) -> Length {
        match self.kind {
            FastenerKind::Countersunk => self.head().height,
            _ => Length::ZERO,
        }
    }

    /// What of it is below the head
    pub(super) fn shank(self) -> Length {
        self.length - self.head_depth()
    }

    /// How high the head reaches above where the screw is measured from
    pub(super) fn head_top(self) -> Length {
        match self.kind {
            FastenerKind::Countersunk => Length::ZERO,
            _ => self.head().height,
        }
    }

    /// The sizes of its head, from the table of its standard
    pub fn head(self) -> Head {
        use MetricSize::{M2, M2_5, M3, M4, M5, M6, M8, M10};
        // diameter, height, across flats, and the socket depth or the corners of a bolt
        let [diameter, height, across_flats, last] = match (self.kind, self.size) {
            (FastenerKind::SocketHeadCap, M2) => [3.8, 2.0, 1.5, 1.0],
            (FastenerKind::SocketHeadCap, M2_5) => [4.5, 2.5, 2.0, 1.1],
            (FastenerKind::SocketHeadCap, M3) => [5.5, 3.0, 2.5, 1.3],
            (FastenerKind::SocketHeadCap, M4) => [7.0, 4.0, 3.0, 2.0],
            (FastenerKind::SocketHeadCap, M5) => [8.5, 5.0, 4.0, 2.5],
            (FastenerKind::SocketHeadCap, M6) => [10.0, 6.0, 5.0, 3.0],
            (FastenerKind::SocketHeadCap, M8) => [13.0, 8.0, 6.0, 4.0],
            (FastenerKind::SocketHeadCap, M10) => [16.0, 10.0, 8.0, 5.0],
            // no screw of this kind is smaller than M3, which `new` refuses
            (FastenerKind::ButtonHead, M2 | M2_5 | M3) => [5.7, 1.65, 2.0, 1.04],
            (FastenerKind::ButtonHead, M4) => [7.6, 2.2, 2.5, 1.3],
            (FastenerKind::ButtonHead, M5) => [9.5, 2.75, 3.0, 1.56],
            (FastenerKind::ButtonHead, M6) => [10.5, 3.3, 4.0, 2.08],
            (FastenerKind::ButtonHead, M8) => [14.0, 4.4, 5.0, 2.6],
            (FastenerKind::ButtonHead, M10) => [17.5, 5.5, 6.0, 3.12],
            (FastenerKind::Countersunk, M2) => [4.7, 1.35, 1.3, 0.75],
            (FastenerKind::Countersunk, M2_5) => [5.88, 1.69, 1.5, 1.0],
            (FastenerKind::Countersunk, M3) => [6.72, 1.86, 2.0, 1.1],
            (FastenerKind::Countersunk, M4) => [8.96, 2.48, 2.5, 1.4],
            (FastenerKind::Countersunk, M5) => [11.2, 3.1, 3.0, 1.75],
            (FastenerKind::Countersunk, M6) => [13.44, 3.72, 4.0, 2.2],
            (FastenerKind::Countersunk, M8) => [17.92, 4.96, 5.0, 2.9],
            (FastenerKind::Countersunk, M10) => [22.4, 6.2, 6.0, 3.5],
            (FastenerKind::HexBolt, M2) => [0.0, 1.525, 4.0, 4.32],
            (FastenerKind::HexBolt, M2_5) => [0.0, 1.825, 5.0, 5.45],
            (FastenerKind::HexBolt, M3) => [0.0, 2.125, 5.5, 6.01],
            (FastenerKind::HexBolt, M4) => [0.0, 2.925, 7.0, 7.66],
            (FastenerKind::HexBolt, M5) => [0.0, 3.65, 8.0, 8.79],
            (FastenerKind::HexBolt, M6) => [0.0, 4.15, 10.0, 11.05],
            (FastenerKind::HexBolt, M8) => [0.0, 5.45, 13.0, 14.38],
            (FastenerKind::HexBolt, M10) => [0.0, 6.58, 16.0, 17.77],
        }
        .map(Length::mm);
        let is_bolt = self.kind == FastenerKind::HexBolt;
        Head {
            diameter: if is_bolt {
                corners(across_flats)
            } else {
                diameter
            },
            height,
            across_flats,
            across_corners: is_bolt.then_some(last),
            socket_depth: (!is_bolt).then_some(last),
        }
    }

    /// The tool for its head
    pub fn tool(self) -> DriveTool {
        match self.kind {
            FastenerKind::HexBolt => DriveTool::Socket,
            _ => DriveTool::HexKey,
        }
    }

    /// The diameter of the room that a tool takes around the axis of the screw
    pub fn tool_diameter(self, tool: DriveTool) -> Result<Length> {
        let across = self.head().across_flats;
        match tool {
            DriveTool::Round(diameter) => checked("tool of a screw", diameter),
            DriveTool::HexKey if self.kind == FastenerKind::HexBolt => {
                let reason = "the head of a bolt has no socket for a hex key";
                Err(Fault::new(FaultCode::BadOptions, self.to_string(), reason)
                    .hint("use a socket, or give the diameter of the tool"))
            }
            DriveTool::HexKey => Ok(corners(across)),
            DriveTool::Socket if self.kind != FastenerKind::HexBolt => {
                let reason = "a socket turns the head of a hex bolt, and this one has none";
                Err(Fault::new(FaultCode::BadOptions, self.to_string(), reason)
                    .hint("use a hex key, or give the diameter of the tool"))
            }
            // the end with the square drive is the wider one for small heads
            DriveTool::Socket => Ok(Length::mm(match self.size {
                MetricSize::M2
                | MetricSize::M2_5
                | MetricSize::M3
                | MetricSize::M4
                | MetricSize::M5 => 12.5,
                MetricSize::M6 => 14.7,
                MetricSize::M8 => 18.5,
                MetricSize::M10 => 22.0,
            })),
        }
    }

    /// The screw itself, with a smooth shank as wide as the crests of its thread
    ///
    /// Every size is the largest of the standard, so what has room for this has room for a real one
    pub fn solid(self) -> Result<Solid> {
        let head = self.head();
        let shank = self.size.diameter().in_mm() / 2.0;
        let (wide, high) = (head.diameter.in_mm() / 2.0, head.height.in_mm());
        let low = -self.length.in_mm();
        let whole = match self.kind {
            FastenerKind::SocketHeadCap => lathe(&[
                (0.0, low),
                (shank, low),
                (shank, 0.0),
                (wide, 0.0),
                (wide, high),
                (0.0, high),
            ])?,
            FastenerKind::Countersunk => lathe(&[
                (0.0, low),
                (shank, low),
                (shank, shank - wide),
                (wide, 0.0),
                (0.0, 0.0),
            ])?,
            FastenerKind::ButtonHead => {
                let at = |r: f64, z: f64| Point2::new(Length::mm(r), Length::mm(z));
                // the ball through the rim and the top, with a point of it between both
                let ball = (wide * wide + high * high) / (2.0 * high);
                let middle = wide / 2.0;
                let rise = (ball * ball - middle * middle).sqrt() - (ball - high);
                let outline = Path::start(at(0.0, low))?
                    .line(at(shank, low))?
                    .line(at(shank, 0.0))?
                    .line(at(wide, 0.0))?
                    .arc(at(middle, rise), at(0.0, high))?;
                turned(&outline.close()?.drawing())?
            }
            FastenerKind::HexBolt => {
                let rod = lathe(&[
                    (0.0, low),
                    (shank, low),
                    (shank, high / 2.0),
                    (0.0, high / 2.0),
                ])?;
                hexagon(head.across_flats, Length::ZERO, head.height)?.join(&rod)?
            }
        };
        let Some(depth) = head.socket_depth else {
            return Ok(whole);
        };
        let top = self.head_top();
        let socket = hexagon(head.across_flats, top - depth, top + Length::mm(1.0))?;
        whole.cut(&socket)
    }

    /// The move that brings its solids to where it is measured from, with the shank `into` the object
    pub fn place(self, at: impl Into<Point3>, into: Direction) -> Result<Move> {
        let frame = Plane::facing(at, -into)?;
        Ok(Move(feruscad_kernel::Affine::onto(frame.0)))
    }

    /// Where the screw is measured from when its hole starts in a face at a point
    ///
    /// Place [`hole`](Self::hole) and the [`FastenerInstall`](super::FastenerInstall) there. `into`
    /// is the way that the screw goes in
    pub fn seat_below(
        self,
        face: impl Into<Point3>,
        into: Direction,
        options: &HoleOptions,
    ) -> Point3 {
        let is_recessed = options.is_recessed || self.kind == FastenerKind::Countersunk;
        let depth = if is_recessed {
            self.head_top() + options.sink
        } else {
            Length::ZERO
        };
        face.into() + into * depth
    }

    /// What to cut from the parts that it holds together: the clearance hole, and the counterbore or
    /// the countersink of 90 degrees for its head
    ///
    /// It reaches 1 mm past the face, so that no skin is left there
    pub fn hole(self, options: &HoleOptions) -> Result<Solid> {
        let mm = Length::in_mm;
        let name = || format!("hole for {self}");
        for (what, own) in [
            ("gap around the head", options.head_gap),
            ("depth of the head below the face", options.sink),
            ("depth of the hole below the tip", options.tip),
        ] {
            not_below_zero(&format!("{what} in the {}", name()), own)?;
        }
        let is_cone = self.kind == FastenerKind::Countersunk;
        let free = mm(self.size.clearance_hole(options.fit)) / 2.0;
        let low = -mm(self.length + options.tip);
        let past = mm(options.sink) + 1.0;
        // where the clearance hole ends at its top
        let neck = if is_cone {
            free - mm(self.head().diameter) / 2.0
        } else {
            0.0
        };
        let mut outline = vec![(0.0, low)];
        if let Some(grip) = options.grip {
            let is_inside = -mm(grip) < neck && -mm(grip) > low;
            if !is_inside {
                let what = "the clearance hole ends between the head and the end of the hole";
                let fault = Fault::new(FaultCode::OutOfRange, name(), what);
                return Err(fault.measured(grip, self.length));
            }
            let narrow = mm(self.size.thread_hole()) / 2.0;
            outline.extend([(narrow, low), (narrow, -mm(grip)), (free, -mm(grip))]);
        } else {
            outline.push((free, low));
        }
        if is_cone {
            let wide = mm(self.head().diameter) / 2.0;
            outline.extend([(free, neck), (wide, 0.0), (wide, past), (0.0, past)]);
        } else if options.is_recessed {
            let wide = mm(self.recess(options.head_gap)?) / 2.0;
            let top = mm(self.head_top()) + past;
            outline.extend([(free, 0.0), (wide, 0.0), (wide, top), (0.0, top)]);
        } else {
            outline.extend([(free, 1.0), (0.0, 1.0)]);
        }
        lathe(&outline)
    }

    /// The diameter of a counterbore with this gap around the head, and around the socket of a bolt
    pub fn recess(self, gap: Length) -> Result<Length> {
        let gap = not_below_zero("gap around the head of a screw", gap)?;
        let around = match self.kind {
            FastenerKind::HexBolt => self
                .head()
                .diameter
                .max(self.tool_diameter(DriveTool::Socket)?),
            _ => self.head().diameter,
        };
        Ok(around + gap * 2.0)
    }

    /// The room for a tool, a cylinder from the head to `length` above it
    ///
    /// A socket goes around the head, so its room starts at the foot of the head
    pub fn tool_room(self, tool: DriveTool, length: Length) -> Result<Solid> {
        let radius = self.tool_diameter(tool)? * 0.5;
        checked_access(length)?;
        let top = self.head_top();
        let foot = match tool {
            DriveTool::Socket => Length::ZERO,
            DriveTool::HexKey | DriveTool::Round(_) => top,
        } + Length::mm(LIFT);
        let at = Point3::new(Length::ZERO, Length::ZERO, foot);
        Solid::cylinder(radius, top + length - foot, at)
    }
}

/// Such as `M4 x 16 mm ISO 4762`
impl fmt::Display for Fastener {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} x {} {}",
            self.size,
            self.length,
            self.kind.standard()
        )
    }
}

impl Digested for Fastener {
    fn digest_into(&self, d: &mut Digester) {
        let Self {
            kind,
            size,
            length,
            thread,
        } = self;
        d.text(match kind {
            FastenerKind::SocketHeadCap => "socket head cap",
            FastenerKind::ButtonHead => "button head",
            FastenerKind::Countersunk => "countersunk",
            FastenerKind::HexBolt => "hex bolt",
        });
        d.all(&[size, length, thread]);
    }
}

impl Digested for DriveTool {
    fn digest_into(&self, d: &mut Digester) {
        match self {
            Self::HexKey => d.text("hex key"),
            Self::Socket => d.text("socket"),
            Self::Round(diameter) => {
                d.text("round");
                diameter.digest_into(d);
            }
        }
    }
}
