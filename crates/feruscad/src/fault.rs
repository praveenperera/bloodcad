//! Why a step gives nothing, with what helps to change that

use std::fmt;
use std::ops::Deref;

use feruscad_files::FilePlace;
use feruscad_kernel::{AtLeast, AtMost, Limit, Place, ShapeError, ShapeErrorKind, V3};
use feruscad_units::{NotPositive, Quantity};

use crate::point::{Point2, Point3};

/// The outcome of a step that can fail
pub type Result<T> = std::result::Result<T, Fault>;

macro_rules! codes {
    ($($(#[doc = $doc:literal])+ $name:ident = $text:literal,)+) => {
        /// What went wrong, for a program to match on
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        #[non_exhaustive]
        pub enum FaultCode {
            $($(#[doc = $doc])+ $name,)+
        }

        impl FaultCode {
            /// All codes in order
            pub const ALL: &[Self] = &[$(Self::$name),+];

            /// The stable name, as reports and messages show it
            pub fn as_str(self) -> &'static str {
                match self {
                    $(Self::$name => $text,)+
                }
            }

            /// One sentence that says what the code means
            pub fn meaning(self) -> &'static str {
                match self {
                    $(Self::$name => concat!($($doc),+).trim_ascii(),)+
                }
            }
        }
    };
}

codes! {
    /// A coordinate or size is not a number, or lies farther than 1 km from the origin
    OutOfReach = "out_of_reach",
    /// A size, edge, direction or triangle has no extent
    Degenerate = "degenerate",
    /// A tolerance is outside of its range
    BadTolerance = "bad_tolerance",
    /// A shape needs more facets or points than a solid can have
    TooFine = "too_fine",
    /// An angle is outside the range of the step
    BadAngle = "bad_angle",
    /// A move flattens the shape
    Flattened = "flattened",
    /// Two directions run along each other where they have to differ
    ParallelDirections = "parallel_directions",
    /// The three points of an arc lie on one line, or almost
    StraightArc = "straight_arc",
    /// A path does not end where it starts, or a curve does not start where the last one ends
    OpenOutline = "open_outline",
    /// An outline crosses or touches itself or a hole
    CrossesItself = "crosses_itself",
    /// A hole lies outside of its outline or inside of another hole
    StrayHole = "stray_hole",
    /// Outlines touch in a point or along an edge
    Touching = "touching",
    /// Edges come so close to each other that inside and outside cannot be told apart
    Unclear = "unclear",
    /// A size is below zero, or too small to make a difference
    BadSize = "bad_size",
    /// There is no corner at that place
    NoCorner = "no_corner",
    /// A corner needs more room than the edges beside it have
    CornerTooLarge = "corner_too_large",
    /// An inset removes an edge
    InsetTooLarge = "inset_too_large",
    /// The sections of a loft do not match, are out of order or cross each other
    BadSections = "bad_sections",
    /// An outline crosses the axis that it turns around
    CrossesAxis = "crosses_axis",
    /// A surface is open, doubled or faces the wrong way
    OpenSurface = "open_surface",
    /// A surface passes through itself, or two solids are in nearly perfect contact
    Tangled = "tangled",
    /// The faces do not lie in one plane
    NotFlat = "not_flat",
    /// A step leaves nothing
    NothingLeft = "nothing_left",
    /// A size that has to be above zero is not
    NotPositive = "not_positive",
    /// A value lies outside of its range
    OutOfRange = "out_of_range",
    /// A part, body, filament or face has a name of the wrong form
    BadName = "bad_name",
    /// Two things have the same name
    NameTaken = "name_taken",
    /// A design has two limits of one kind for one part, or for one gap
    AskedTwice = "asked_twice",
    /// A name stands for a part that the design or the assembly does not have
    UnknownPart = "unknown_part",
    /// A fit asks for contact or an overlap where it needs a gap, or for a gap so small that parts
    /// that touch would pass
    NoGap = "no_gap",
    /// Two filaments claim one slot, or a slot does not exist
    BadSlot = "bad_slot",
    /// A design or a part has nothing in it, or too much
    BadCount = "bad_count",
    /// The options of a part or a seam do not go together
    BadOptions = "bad_options",
    /// A size leaves no room for what is around it, such as a joint in its cut or a part on its plate
    NoRoom = "no_room",
    /// A round or a chamfer does not fit on the edges
    NoEdgeRoom = "no_edge_room",
    /// No round or chamfer can follow an edge, or outward and inward edges meet badly
    BadEdge = "bad_edge",
    /// A wall, plate or move is too large for the faces around it, or leaves nothing of the part
    NoWallRoom = "no_wall_room",
    /// The faces of the part do not give a wall of this thickness, though a grid may
    NoExactWall = "no_exact_wall",
    /// The bytes are no font that this program reads
    BadFont = "bad_font",
    /// The font has no letter for a character
    MissingGlyph = "missing_glyph",
    /// The text cannot be drawn, such as an empty one
    BadText = "bad_text",
    /// A file has more bytes, triangles or levels than the engine reads
    FileTooLarge = "file_too_large",
    /// A file has no shape that the reader knows
    EmptyFile = "empty_file",
    /// A file has content that the reader does not know, and the shape would be wrong without it
    UnreadContent = "unread_content",
    /// A requirement does not hold, or nothing can tell
    NotVerified = "not_verified",
    /// The triangles of a body bound nothing that a file can hold, such as a wall that is too thin
    BadMesh = "bad_mesh",
    /// Two bodies of one part, or two parts, share material
    Overlap = "overlap",
    /// A part does not lie flat on its bed, or its place does more than turn and move it
    BadPlace = "bad_place",
    /// There is more of something than a file may have
    TooLarge = "too_large",
    /// A file cannot be read or written
    File = "file",
    /// A file is damaged, or holds something else than what this program reads
    BadFile = "bad_file",
    /// Somebody else made or changed a file that an export would replace
    NotOurs = "not_ours",
    /// The files of an earlier export list the parts in another order
    OrderChanged = "order_changed",
    /// Another export is writing into the same folder
    Busy = "busy",
    /// A face or an edge was picked on another solid, or a motion moves another solid than the part
    /// of a design with the same name
    WrongSolid = "wrong_solid",
    /// A point of a sketch was used in another sketch
    WrongSketch = "wrong_sketch",
    /// No face, edge or corner fits the description
    NotFound = "not_found",
    /// More than one fits where one was asked for, or several are equally near
    Several = "several",
    /// A list of faces, edges or finders has nothing in it
    EmptyList = "empty_list",
    /// The solid has no face with this name
    UnknownFaceName = "unknown_face_name",
    /// A feature is of another kind than the step works on, such as a round where a hole is needed
    OtherFeature = "other_feature",
    /// The outline of a named shape has another number of sides than the name says
    OtherSides = "other_sides",
    /// Nothing is left of the face with this name
    Gone = "gone",
    /// The named face forms one face with a flush neighbor
    Joined = "joined",
    /// Two named faces do not meet, so there is no edge between them
    NotBeside = "not_beside",
    /// Only triangles tell where a face is, and no exact surface
    NotExact = "not_exact",
    /// A face bulges, so no flat drawing lies on it without a stretch
    CannotUnroll = "cannot_unroll",
    /// A drawing goes all the way around a part and meets itself, or lies around the tip of a cone
    OverlapsItself = "overlaps_itself",
    /// A detail reaches the axis or the center of a part, or folds into itself over a sharp bend
    DetailTooDeep = "detail_too_deep",
    /// A cut that needs a floor comes out on another side of the part
    ThroughWall = "through_wall",
    /// Part of a drawing has no surface below it, as beyond an edge or over a hole
    OffFace = "off_face",
    /// The part has more material in the way of a detail, or no free space where a cut has to end
    Blocked = "blocked",
    /// The surface leans so much that a drawing would stretch more than allowed
    TooSteep = "too_steep",
    /// Two areas of one drawing meet on the surface
    AreasMeet = "areas_meet",
    /// A piece of the part would come loose, as inside a ring whose lip closes under it
    LoosePiece = "loose_piece",
    /// A detail is too fine, too flat or too steep for the line of the printer
    Unprintable = "unprintable",
    /// Nothing can go around the face as a closed band, or the faces around an opening do not meet
    CannotClose = "cannot_close",
    /// Too few grooves fit around a part, or none
    BadPitch = "bad_pitch",
    /// A band is too short for its ends, or longer than the surface that it goes around
    BadBand = "bad_band",
    /// Nothing can tell the answer to this question
    Undecided = "undecided",
    /// A wall, bar or gap is too thin for the cells of a grid, or a first layer for its relief
    TooThin = "too_thin",
    /// The cells of a grid are too coarse for the size, below 0.01 mm, or there are none
    BadCells = "bad_cells",
    /// A grid needs more samples than it may have
    TooManyCells = "too_many_cells",
    /// A shape without end is used as a solid
    Endless = "endless",
    /// The surfaces of two solids do not meet, so there is no seam to fill
    NoSeam = "no_seam",
    /// A path has too few or too many points, one out of reach, or leads where nothing can follow it
    BadPath = "bad_path",
    /// A move stretches a shape that is given by distances
    Stretched = "stretched",
    /// The rows of a surface have different lengths, lie on each other, or are too few
    BadRows = "bad_rows",
    /// The degrees, weights or knots of a free surface do not fit its control points
    BadControls = "bad_controls",
    /// A free surface has no clear side, because it folds back or is only a line
    Pinched = "pinched",
    /// A free surface has a sharp edge, where a wall has no direction
    Creased = "creased",
    /// A surface or a path bends too tightly for the wall or the outline that follows it
    BendTooTight = "bend_too_tight",
    /// A piece of a path is too short for the bends or miters at its ends
    ShortPiece = "short_piece",
    /// What follows a path runs into itself
    MeetsItself = "meets_itself",
    /// The coils of a spring are too close to each other
    CoilsTouch = "coils_touch",
    /// An open end or a start lies inside of the material
    Buried = "buried",
    /// Seen from the plane below it, a free surface stands upright, hangs over or covers itself
    Overhangs = "overhangs",
    /// A free surface reaches the plane that a block goes down to
    BelowFloor = "below_floor",
    /// A point of a patch lies outside of its loop, or over the loop or another point
    StrayPoint = "stray_point",
    /// A direction does not fit the loop of a patch or the top of a dome
    Askew = "askew",
    /// A guide of a loft does not touch an outline
    StrayGuide = "stray_guide",
    /// A loft goes past its outlines by more than allowed
    Bulges = "bulges",
    /// A plane has no material on one of its sides or lies between two bodies, a tool misses
    /// the part, or a shape does not reach what it has to meet
    Missed = "missed",
    /// A part leans, bends or ends where it has to run straight
    NotStraight = "not_straight",
    /// Two bars of a frame go between the same points
    SameBar = "same_bar",
    /// Two points of a frame are nearly in one place
    ClosePoints = "close_points",
    /// A bar of a frame passes a point where others end
    PassesPoint = "passes_point",
    /// The ball at a point of a frame does not cover the ends of its bars
    SmallBall = "small_ball",
    /// What has to be one body falls into several
    Apart = "apart",
    /// Two parts come closer to each other than they may
    TooClose = "too_close",
    /// A mate joins two things that no mate can join
    BadMate = "bad_mate",
    /// Mates or rules want different places for one thing, so nothing satisfies them all
    Conflict = "conflict",
    /// Parts hang together, and nothing joins them to a part that stands still
    Loose = "loose",
    /// No gear can have teeth of this number, size or shift
    BadTeeth = "bad_teeth",
    /// A gear has so few teeth that their feet lose a part of the flanks
    Undercut = "undercut",
    /// The rim between the teeth of a gear and its hole or its outside is too thin
    ThinRim = "thin_rim",
    /// Two gears have teeth that do not belong together
    BadPair = "bad_pair",
    /// The teeth of two gears run into each other
    TeethCollide = "teeth_collide",
    /// The teeth of two gears let go of each other before the next ones touch
    LosesTouch = "loses_touch",
    /// A joint or a drive does not hold what it has to hold
    NoHold = "no_hold",
    /// The material of a joint has to stretch by more than allowed
    TooMuchStrain = "too_much_strain",
    /// A latch opens at less or more force than allowed
    WrongForce = "wrong_force",
    /// The parts of a joint meet or come too close on their way in
    CannotAssemble = "cannot_assemble",
    /// Something is in the way of a hook, a rim or an arm that has to spring aside
    SpringBlocked = "spring_blocked",
    /// Two parts run into each other as they move
    Collides = "collides",
    /// A part that rests on others is lifted by more than allowed as they move
    Climbs = "climbs",
    /// Nothing holds a loose part up
    Falls = "falls",
    /// Parts are joined and move against each other
    Torn = "torn",
    /// A part cannot follow its drive by this ratio or along this path
    BadMove = "bad_move",
    /// The budget of the run is used up
    OverBudget = "budget",
}

impl fmt::Display for FaultCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Where a fault shows
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FaultPlace {
    /// In the plane of a drawing
    Drawing(Point2),
    /// In the space of the solid
    Space(Point3),
}

impl From<Place> for FaultPlace {
    fn from(place: Place) -> Self {
        match place {
            Place::Sketch(p) => Self::Drawing(p.into()),
            Place::Space(p) => Self::Space(p.into()),
        }
    }
}

/// Everything that is known about a fault
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct FaultDetails {
    /// What went wrong
    pub code: FaultCode,
    /// The step or the part that it is about
    pub subject: String,
    /// What is wrong, for a person to read
    pub reason: String,
    /// A place that shows it
    pub place: Option<FaultPlace>,
    /// The line or the entry of the file that is to blame, which `reason` names as well
    pub in_file: Option<FilePlace>,
    /// What was found
    pub measured: Option<Quantity>,
    /// What would have been right, as the nearest value that works. A limit that was computed is
    /// rounded to the side that works, so that it still does when somebody types what is shown
    pub required: Option<Quantity>,
    /// What the reader can do about it
    pub hints: Vec<String>,
}

/// Why a step gives nothing
///
/// Its fields are those of [`FaultDetails`], as in `fault.code`
#[derive(Clone, Debug, PartialEq)]
pub struct Fault(Box<FaultDetails>);

impl Deref for Fault {
    type Target = FaultDetails;
    fn deref(&self) -> &FaultDetails {
        &self.0
    }
}

impl Fault {
    /// A fault without a place, numbers or hints
    pub fn new(code: FaultCode, subject: impl Into<String>, reason: impl Into<String>) -> Self {
        Self(Box::new(FaultDetails {
            code,
            subject: subject.into(),
            reason: reason.into(),
            place: None,
            in_file: None,
            measured: None,
            required: None,
            hints: Vec::new(),
        }))
    }

    /// The same with a place
    #[must_use]
    pub fn at(mut self, place: FaultPlace) -> Self {
        self.0.place = Some(place);
        self
    }

    /// The same with the place in the file that is to blame
    #[must_use]
    pub(crate) fn in_file(mut self, place: Option<FilePlace>) -> Self {
        self.0.in_file = place;
        self
    }

    /// The same with what was found and the nearest value that works. What was asked for may be no
    /// number at all, and then no value is nearest
    #[must_use]
    pub fn measured(mut self, found: impl Into<Quantity>, required: impl Into<Quantity>) -> Self {
        self.0.measured = Some(found.into());
        self.0.required = Some(required.into()).filter(|q| q.value.is_finite());
        self
    }

    /// The same with its place moved, as from the bed back to where the part was modeled
    pub(crate) fn moved(mut self, by: impl Fn(V3) -> V3) -> Self {
        if let Some(FaultPlace::Space(at)) = self.0.place {
            self.0.place = Some(FaultPlace::Space(by(at.into()).into()));
        }
        self
    }

    /// The same with what was found and the most that works, rounded down to what a person types
    ///
    /// For a limit that was computed. One that somebody chose stays as it is with
    /// [`measured`](Self::measured)
    #[must_use]
    pub fn at_most(self, found: impl Into<Quantity>, most: impl Into<Quantity>) -> Self {
        let most = most.into();
        self.measured(
            found,
            Quantity::new(AtMost(most.value).number(), most.dimension),
        )
    }

    /// The same with what was found and the least that works, rounded up to what a person types
    ///
    /// For a limit that was computed, like [`at_most`](Self::at_most)
    #[must_use]
    pub fn at_least(self, found: impl Into<Quantity>, least: impl Into<Quantity>) -> Self {
        let least = least.into();
        self.measured(
            found,
            Quantity::new(AtLeast(least.value).number(), least.dimension),
        )
    }

    /// The same with one more thing that the reader can do
    #[must_use]
    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.0.hints.push(hint.into());
        self
    }

    /// The same about another subject, for a model that knows a better name for the step
    #[must_use]
    pub fn about(mut self, subject: impl Into<String>) -> Self {
        self.0.subject = subject.into();
        self
    }

    /// Says which step an error of the kernel comes from
    pub(crate) fn of_shape(step: &str, e: ShapeError) -> Self {
        let (code, hint) = coded(e.kind);
        let mut fault = Self::new(code, step, e.kind.to_string());
        fault.0.place = e.place.map(FaultPlace::from);
        fault.0.hints.extend(hint.map(String::from));
        fault
    }
}

/// The code for a kind of error, and what helps
pub(crate) fn coded(kind: ShapeErrorKind) -> (FaultCode, Option<&'static str>) {
    use ShapeErrorKind as Kind;
    match kind {
        Kind::OutOfReach => (FaultCode::OutOfReach, None),
        Kind::Degenerate => (
            FaultCode::Degenerate,
            Some("give every size more than 0.00002 mm"),
        ),
        Kind::BadTolerance => (FaultCode::BadTolerance, None),
        Kind::TooFine | Kind::TooManyPoints(_) => (
            FaultCode::TooFine,
            Some("use fewer holes or edges, or a coarser tolerance"),
        ),
        Kind::TooManySurfaces(_) => (
            FaultCode::TooFine,
            Some("leave out loose parts, or split them over several meshes"),
        ),
        Kind::BadAngle => (FaultCode::BadAngle, None),
        Kind::Singular | Kind::BadMirror => (FaultCode::Flattened, None),
        Kind::ParallelAxes => (FaultCode::ParallelDirections, None),
        Kind::StraightArc => (
            FaultCode::StraightArc,
            Some("use a line, or move the middle point off it"),
        ),
        Kind::Apart => (FaultCode::OpenOutline, None),
        Kind::SelfCrossing => (FaultCode::CrossesItself, None),
        Kind::StrayHole => (FaultCode::StrayHole, None),
        Kind::Touching => (
            FaultCode::Touching,
            Some("let the outlines overlap a little, or move them apart"),
        ),
        Kind::Unclear => (
            FaultCode::Unclear,
            Some("move one of the outlines by 0.01 mm or more"),
        ),
        Kind::BadSize => (FaultCode::BadSize, None),
        Kind::NoCorner => (FaultCode::NoCorner, None),
        Kind::CornerTooLarge => (FaultCode::CornerTooLarge, Some("use a smaller radius")),
        Kind::BadInset => (FaultCode::InsetTooLarge, Some("use a smaller distance")),
        Kind::Mismatch | Kind::Folded => (FaultCode::BadSections, None),
        Kind::CrossesAxis => (FaultCode::CrossesAxis, None),
        Kind::StrayCorner | Kind::Open | Kind::InsideOut => (FaultCode::OpenSurface, None),
        Kind::Tangled => (
            FaultCode::Tangled,
            Some("move or resize one of the shapes slightly"),
        ),
        Kind::NotFlat => (FaultCode::NotFlat, None),
        Kind::Nothing => (FaultCode::NothingLeft, None),
        Kind::WrongSolid => (
            FaultCode::WrongSolid,
            Some("pick it on the solid that the step works on"),
        ),
        Kind::OverBudget(limit) => (FaultCode::OverBudget, Some(more_of(limit))),
    }
}

fn more_of(limit: Limit) -> &'static str {
    match limit {
        Limit::Time => "give the run more time, or make the model simpler",
        Limit::Triangles => "use fewer curves, or allow more triangles",
        Limit::Stopped => "start the run again",
    }
}

impl From<NotPositive> for Fault {
    fn from(e: NotPositive) -> Self {
        let mut fault = Self::new(FaultCode::NotPositive, "size", e.to_string());
        fault.0.measured = Some(e.found);
        fault
    }
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {} [{}]", self.subject, self.reason, self.code)?;
        match self.place {
            Some(FaultPlace::Drawing(p)) => write!(f, ", near {p}")?,
            Some(FaultPlace::Space(p)) => write!(f, ", near {p}")?,
            None => {}
        }
        if let (Some(found), Some(required)) = (self.measured, self.required) {
            write!(f, ". Found {found}, and {required} works")?;
        }
        for hint in &self.hints {
            write!(f, ". Hint: {hint}")?;
        }
        Ok(())
    }
}

impl std::error::Error for Fault {}

/// Adds the name of the step to an error of the kernel
pub(crate) trait InStep<T> {
    fn step(self, name: &str) -> Result<T>;
}

impl<T> InStep<T> for std::result::Result<T, ShapeError> {
    fn step(self, name: &str) -> Result<T> {
        self.map_err(|e| Fault::of_shape(name, e))
    }
}

impl<T> InStep<T> for std::result::Result<T, Limit> {
    fn step(self, name: &str) -> Result<T> {
        self.map_err(|limit| Fault::of_shape(name, limit.into()))
    }
}
