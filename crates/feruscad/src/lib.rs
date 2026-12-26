//! Typed SDK for parts that a 3D printer makes
//!
//! A model goes through these states, and each is a type that only the step before can make:
//!
//! ```text
//! Path (open) -> Loop (closed) -> Drawing -> Solid -> Part -> Design -> Verified -> files
//! ```
//!
//! Every step that can go wrong returns a [`Fault`], and none returns a damaged shape. Values are
//! cheap to clone and nothing changes in place: `cut` or `moved` give a new value
//!
//! ```
//! use feruscad::{Length, Point3, Solid, mm};
//!
//! # fn main() -> feruscad::Result<()> {
//! let post = Solid::cylinder(mm(4.0), mm(10.0), Point3::ORIGIN)?;
//! let long = post.moved(Point3::new(mm(0.0), mm(0.0), mm(5.0)))?;
//! assert_eq!(long.bounds().high().z, mm(15.0));
//! # Ok(())
//! # }
//! ```

mod answers;
mod assembly;
mod bounds;
mod budget;
mod certificate;
mod checks;
mod coordinates;
mod design;
mod detail;
mod digest;
mod directions;
mod displacement;
mod drawing;
mod edge;
mod estimate;
mod export;
mod extrude;
mod face;
mod fault;
mod feature;
mod field;
mod filament;
mod finder;
mod font;
mod frame;
mod free;
mod gears;
mod group;
mod hardware;
mod holding;
mod hull;
mod implicit;
mod import;
mod inexact;
mod input;
mod item;
mod joint;
mod joints;
mod json;
mod lap;
mod machining;
mod measure;
mod motion;
mod name;
pub mod optimize;
mod painted;
mod part;
mod path;
mod pattern;
mod pictures;
mod piece;
mod pieces;
mod pipe;
mod place;
mod plates;
mod point;
mod print;
mod printer;
pub mod ranges;
mod relief;
mod repair;
mod report;
mod require;
mod shell;
mod sketch;
mod solid;
mod split;
mod spring;
mod stretch;
mod sweep;
mod text;
mod thread;
mod tips;
mod tolerance;
mod topology;
mod verify;
mod walls;
mod wire;

pub use answers::Answers;
pub use assembly::{Assembly, Mate, Mated, Seat};
pub use bounds::{Bounds2, Bounds3};
pub use budget::Budget;
pub use certificate::{
    Certificate, CertificateOutcome, CertificateTally, Certificates, Claim, PenetrationWitness,
    Question, Refutation, Unsupported, UnsupportedReason,
};
pub use checks::model::{Geometry, PartGap};
pub use coordinates::{AssemblyFrame, BedFrame, Frame, FrameMove, PartFrame, PointIn, VectorIn};
pub use design::Design;
pub use detail::{
    DrawnWidth, FreeSkin, Grip, GripEnd, GripPattern, GripPrint, Gripped, HeightMap, Inlaid, Inlay,
    InlayFit, InlayLip, Legibility, Nozzle, OpenEnds, PrintedFace, Projected, Projection,
    ReliefPrint, Skin, Texture, TexturePrint, TextureSpan, Textured, WholeSkin,
};
pub use digest::Digest;
pub use directions::{DirectionGain, DirectionOptions, PrintDirection, PrintDirections, PrintGoal};
pub use displacement::{
    BearingPlay, LoadDisplacement, MotionWithPlay, OffCenterPose, PartOffset, PlayEnvelope,
    PlayEvidence, PlayFrame, PlayParts, PlaySource, PlaySources, ShaftClearance,
};
pub use drawing::{Drawing, Loop};
pub use edge::{Across, RadiusAt, RoundRoom};
pub use estimate::{Plastic, SolidEstimate};
pub use export::{
    Change, DesignDelta, Export, FilesIn, LayoutPolicy, PartDelta, ReadyExport, ReportFile,
    diff_reports,
};
pub use extrude::{ExtrudeOptions, LoftCourse, LoftOptions, PunchOptions};
pub use face::{Corner, Edge, EdgeShape, Edges, Face, Faces, Surface};
pub use fault::{Fault, FaultCode, FaultDetails, FaultPlace, Result};
pub use feature::{
    Bore, BoreEnd, BoreStep, Feature, FeatureFinder, FeatureKind, HoleEnd, OutlineShape, ShaftFlat,
    features,
};
pub use feruscad_files::{DxfOptions, FilePlace, FileUnit, GlbList, PictureChannel, ScaleSource};
pub use feruscad_kernel::{ControlOptions, LineEnds, SurfaceOptions, WallSide};
pub use feruscad_kernel::{FaceName, FrameBodies, LatticeSurface, MeshFaults, PathEnds, ThinParts};
pub use feruscad_kernel::{GearHand, GivesWay, InnerFacing, PlanetaryBase, ToothPlane};
pub use feruscad_kernel::{Hand, SpringEnds};
pub use feruscad_kernel::{RoundLetters, TextAlign};
/// What a printed part holds: how a load is described, and what is known about a filament
pub use feruscad_strength as strength;
pub use feruscad_units::{
    Angle, Area, Clearance, Density, Dimension, Force, Length, Mass, Positive, Pressure, Quantity,
    Time, Torque, Typed, Volume,
};
pub use field::{Blend, Sampling};
pub use filament::{Color, Filament};
pub use finder::{CornerFinder, EdgeFinder, FaceFinder, Order, corners, edges, faces};
pub use font::{Font, TextOptions, TextRoom};
pub use frame::{Bar, FrameOptions};
pub use free::{
    FreePatch, FreeSurface, GuidedLoft, LoftEnd, PatchOptions, SurfaceSpot, SurfaceSweep,
};
pub use gears::{
    BevelGears, BevelOptions, Follow, Gear, GearDrive, GearMesh, GearOptions, PlanetaryGears,
    PlanetaryOptions, PlanetarySet, PlanetarySetOptions, StepDrive, StepDriveOptions, ToothLean,
    ToothStress, TrainStress, Undercut, WormGears, WormOptions,
};
pub use group::RigidGroup;
pub use hardware::{
    BallBearing, DriveTool, Fastener, FastenerInstall, FastenerKind, FastenerRules, Head,
    HeatSetInsert, HexNut, HoleFit, HoleOptions, Medium, MetricSize, NemaFrame, NemaMotor,
    SpringInstall, StandardSpring, Washer,
};
pub use holding::{Holding, Inside, StrengthReport, Touch};
pub use implicit::{Graded, Implicit, Ramp};
pub use import::{
    DrawingFile, FileOutline, HeightPicture, MeshFile, ScannedPart, StepAssembly, StepBody,
    StepFile, WrittenStep, write_obj, write_step, write_stl_text,
};
pub use input::{Input, InputFile, InputValue};
pub use item::PartItem;
pub use joint::{Dovetails, Joint, Pins, Seam};
pub use joints::{
    BallJointOptions, BallJointSizes, BayonetOptions, BayonetSizes, BearingOptions,
    BoltLatchOptions, BoltLatchSizes, BoxHingeOptions, BoxHingeSizes, DovetailOptions,
    DovetailSizes, FlatHingeOptions, FlatHingeRange, FlatHingeSizes, HingeOptions, HingePin,
    HingeSizes, InsertOptions, InsertSizes, JointBend, JointExtra, JointHold, JointLean, JointPair,
    JointSwing, JointTravel, JointWay, NutOptions, NutShape, NutSizes, NutWay, Pocket,
    ScrewLidOptions, ScrewLidSizes, SnapFitOptions, SnapFitSizes, SnapLatch, SnapLatchOptions,
    SnapLatchSizes, SnapRingOptions, SnapRingSizes, SnapTongue, SnapTongueOptions, SnapTongueSizes,
    SpringMaterial,
};
pub use lap::{Lap, LapGaps, Lapped};
pub use machining::{Drill, EdgeFinish};
pub use measure::{Balance, MainBox, Unrolled};
pub use motion::order::{AssemblyOrder, InsertStep};
pub use motion::play::{GroupPlay, GroupStop, PartPlay, Reach};
pub use motion::{Approach, Drive, Motion, MotionCertification, Play, Pushed, Rest, Stop};
pub use name::Name;
pub use painted::Painted;
pub use part::{Body, Brim, Part, PartRole, Supports};
pub use path::Path;
pub use pattern::Row;
pub use pictures::{Look, LookError, LookFrom, Looked, LookedPart, Pictures};
pub use piece::PrintedPiece;
pub use pieces::{Halves, Resize};
pub use pipe::PipeArm;
pub use place::{Axis, Direction, Move, Plane};
pub use plates::{MovedPart, PartPlace};
pub use point::{Point2, Point3, polar};
pub use print::{File, Leftovers, Project, Saved, Skipped, save};
pub use printer::{Bed, BedEdges, BedMargin, Fit, Gap, Material, Printer};
pub use relief::Relief;
pub use repair::{
    DroppedPiece, Fewer, FewerTriangles, FilledHole, InnerSurface, Repair, RepairReport, Repaired,
};
pub use report::{
    Answer, Basis, Detail, Evidence, HardwareAsk, Limits, Note, PlayLimit, PlayWay, Report,
    Subject, Tally, Verdict,
};
pub use require::{FitSide, PartFit, Requirement, RestOptions, Sides};
pub use shell::{WallWay, Walled};
pub use sketch::{Pin, Sketch, SketchRule, SolvedSketch};
pub use solid::Solid;
pub use spring::{
    CompressionSpring, ExtensionSpring, Spring, SpringHook, SpringRise, SpringShape, SpringWire,
    TorsionSpring,
};
pub use sweep::{
    DrawingAt, SizeAt, SweepChange, SweepFrame, SweepGuides, SweepOptions, SweepSize, SweepTwist,
    SweepWall, TwistAt,
};
pub use thread::{RidgeOptions, ThreadOptions, ThreadSize, thread_flank_clearance};
pub use tolerance::{
    BoundMethod, Contributor, GeometricStack, ManufacturingTolerance, NotProvenReason,
    PartTolerance, PrintEffect, StackBound, StackEvidence, StackLimits, StackReport, StackSamples,
    StackShare, StackStatistics, StackTolerance, StackWitness, ToleranceChain, ToleranceOrigin,
    ToleranceStack, ToleranceValue,
};
pub use topology::{Summary, Topology};
pub use verify::{Exceptions, Refused, Verified};
pub use walls::{Thinnest, Wall, Walls};
pub use wire::Wire;

/// So many millimeters
pub fn mm(count: f64) -> Length {
    Length::mm(count)
}

/// So many degrees
pub fn degrees(count: f64) -> Angle {
    Angle::degrees(count)
}

/// Runs the examples of the guides
#[cfg(doctest)]
#[doc = include_str!("../../../docs/faces.md")]
struct FacesGuide;

#[cfg(doctest)]
#[doc = include_str!("../../../docs/features.md")]
struct FeaturesGuide;

#[cfg(doctest)]
#[doc = include_str!("../../../docs/mechanisms.md")]
struct MechanismsGuide;

#[cfg(doctest)]
#[doc = include_str!("../../../docs/displacement.md")]
struct DisplacementGuide;

#[cfg(doctest)]
#[doc = include_str!("../../../docs/assemblies.md")]
struct AssembliesGuide;

#[cfg(doctest)]
#[doc = include_str!("../../../docs/hardware.md")]
struct HardwareGuide;

#[cfg(doctest)]
#[doc = include_str!("../../../docs/joints.md")]
struct JointsGuide;

#[cfg(doctest)]
#[doc = include_str!("../../../docs/measuring.md")]
struct MeasuringGuide;

#[cfg(doctest)]
#[doc = include_str!("../../../docs/directions.md")]
struct DirectionsGuide;

#[cfg(doctest)]
#[doc = include_str!("../../../docs/detail.md")]
struct DetailGuide;

#[cfg(doctest)]
#[doc = include_str!("../../../docs/textures.md")]
struct TexturesGuide;

#[cfg(doctest)]
#[doc = include_str!("../../../docs/inlays.md")]
struct InlaysGuide;

#[cfg(doctest)]
#[doc = include_str!("../../../docs/fields.md")]
struct FieldsGuide;

#[cfg(doctest)]
#[doc = include_str!("../../../docs/edges.md")]
struct EdgesGuide;

#[cfg(doctest)]
#[doc = include_str!("../../../docs/shells.md")]
struct ShellsGuide;

#[cfg(doctest)]
#[doc = include_str!("../../../docs/files.md")]
struct FilesGuide;

#[cfg(doctest)]
#[doc = include_str!("../../../docs/repair.md")]
struct RepairGuide;

#[cfg(doctest)]
#[doc = include_str!("../../../docs/step.md")]
struct StepGuide;

#[cfg(doctest)]
#[doc = include_str!("../../../docs/surfaces.md")]
struct SurfacesGuide;

#[cfg(doctest)]
#[doc = include_str!("../../../docs/stretch.md")]
struct StretchGuide;

#[cfg(doctest)]
#[doc = include_str!("../../../docs/patterns.md")]
struct PatternsGuide;

#[cfg(doctest)]
#[doc = include_str!("../../../docs/coordinates.md")]
struct CoordinatesGuide;

#[cfg(doctest)]
#[doc = include_str!("../../../docs/frames.md")]
struct FramesGuide;

#[cfg(doctest)]
#[doc = include_str!("../../../docs/strength.md")]
struct StrengthGuide;

#[cfg(doctest)]
#[doc = include_str!("../../../docs/sweeps.md")]
struct SweepsGuide;

#[cfg(doctest)]
#[doc = include_str!("../../../docs/springs.md")]
struct SpringsGuide;

#[cfg(doctest)]
#[doc = include_str!("../../../docs/pictures.md")]
struct PicturesGuide;

#[cfg(doctest)]
#[doc = include_str!("../../../docs/reference-parts.md")]
struct ReferencePartsGuide;

#[cfg(doctest)]
#[doc = include_str!("../../../docs/printers.md")]
struct PrintersGuide;

#[cfg(doctest)]
#[doc = include_str!("../../../docs/editing.md")]
struct EditingGuide;

#[cfg(doctest)]
#[doc = include_str!("../../../docs/tolerance.md")]
struct ToleranceGuide;

#[cfg(doctest)]
#[doc = include_str!("../../../docs/sketches.md")]
struct SketchesGuide;

/// Data and independent checker for continuous motion clearance certificates.
pub use feruscad_kernel::motion_certificate;
