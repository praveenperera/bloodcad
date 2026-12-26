//! The geometry engine: closed solids, drawings and Booleans in plain numbers
//!
//! Lengths are in millimeters and angles in degrees. A [`Solid`] is a closed mesh of triangles that
//! face outward, and nothing but a proof of that makes one. Curves stay exact in a [`Path`], a
//! [`Loop`] or a [`Profile`], and become facets when a solid is made of them. No operation returns
//! a damaged shape: it refuses, with a [`ShapeError`] that has a kind and, where one is known, a
//! place

mod affine;
mod around;
mod assembly;
mod ball;
mod boolean;
mod bounds;
mod budget;
mod bulge;
mod chosen;
mod clip;
mod curve;
mod detail;
mod drawing;
mod edge;
mod error;
mod exact;
mod faces;
mod facet;
mod features;
mod field;
mod file_mesh;
mod flat_face;
mod flat_hull;
mod fold;
mod font;
mod frame;
mod freeform;
mod gap;
mod gear;
mod geneva;
mod heal;
mod hull;
mod ids;
mod implicit;
mod in_file;
mod inspect_error;
mod interference;
mod joint;
mod lap;
mod level;
mod machining;
mod mass;
mod mates;
mod mesh;
mod moments;
mod motion;
pub mod motion_certificate;
mod nearest;
mod offset;
mod order;
mod paint;
mod path;
mod pattern;
mod pick;
mod pinch;
mod pipe;
mod placement;
mod plane;
mod plane_fit;
mod primitive;
mod printing;
mod probe;
mod profile;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod proven;
mod region;
mod repair;
mod resize;
mod roof;
mod section;
mod shadow;
mod sheet;
mod shells;
mod shown;
mod side;
mod simplify;
mod sketch;
mod skin;
mod slide;
mod solid;
mod sound;
mod spring;
mod stretch;
mod surface;
mod sweep;
mod tangle;
#[cfg(test)]
mod test_support;
mod text;
mod thick;
mod thin;
mod threads;
mod tolerance;
mod topology;
mod tree;
mod trimmed;
mod vector;
mod walls;
mod winding;
mod wire;
mod works;

pub use feruscad_trig as trig;

pub use affine::{Affine, Affine2};
pub use assembly::{
    Assembly, AssemblyError, ClearanceError, PartFit, PlacedPart, PrintPart, Visited,
};
pub use ball::InnerBall;
pub use ball::over::{BallOver, PressedCorners};
pub use boolean::{BooleanDoubt, Look, Operation};
pub use bounds::{Bounds, Bounds2};
pub use budget::{Budget, Limit, check_budget, limit_now, outside_budget};
pub use bulge::LOFT_BULGE;
pub use chosen::{ChosenEdges, ChosenFaces};
pub use curve::{Curve, CurveKind, OnCurve, Shared};
pub use detail::{
    DetailError, DetailErrorKind, FreeSkin, Grip, GripEnd, GripOptions, GripPattern, GripPrint,
    Groove, HeightMap, HeightMapError, Inlay, InlayLip, Legibility, MOST_STRETCH, Nozzle,
    PrintedFace, Projected, ReliefPrint, Room, Texture, TextureEnd, TextureOptions, TexturePrint,
    TextureScale, TextureShape, TextureSpan, WholeSkin,
};
pub use drawing::{CornerJoin, Drawing, DrawingWidths, FillRule, WidthAt};
pub use edge::{
    ChamferSize, EdgeError, EdgeRound, EdgeTrouble, FilletRoom, FilletStop, LargestEdge, NoEdgeRoom,
};
pub use error::{Excess, Place, ShapeError, ShapeErrorKind};
pub use faces::{
    END_FACE, FaceGeometry, FaceName, FaceNameError, FaceNameErrorKind, FaceNumber, START_FACE,
    SmoothPatch, SurfaceAccuracy,
};
pub use features::{
    EdgeFinish, EditError, Feature, FeatureFinder, FeatureKind, FeatureRule, FeatureShape,
    Features, HoleEnd, OutlineShape, RoundRow, RoundStep, RowEnd, RowLong, ShaftFlat,
};
pub use field::error::{CellLimit, FieldError, FieldErrorKind, ThinSpot};
pub use field::grid::{Grid, MOST_SAMPLES, Sampling};
pub use field::{Blend, Field, ThinParts, voxel_cut, voxel_intersect, voxel_union};
pub use file_mesh::{FileError, FileMesh};
pub use flat_face::triangles_of_face;
pub use fold::find_fold;
pub use font::{Font, FontError};
pub use frame::{
    BarRadius, FrameBodies, FrameError, FrameErrorKind, FrameOptions, frame, rod, rod_lean,
};
pub use freeform::error::{FreeformError, FreeformErrorKind, MOST_OF_BEND};
pub use freeform::{
    ControlOptions, FreePatch, FreeSurface, GuidedLoftOptions, LineEnds, LoftEnd, PatchOptions,
    SurfaceOptions, SurfaceSpot, WallSide,
};
pub use gap::{Closest, Meeting, triangle_gap2};
pub use gear::{
    BevelGears, BevelSpec, ExternalGearOptions, Gear, GearDrive, GearError, GearGeometry, GearHand,
    GearKind, GearMesh, GearSpec, GearWarning, GivesWay, InternalGearOptions, PlanetPlacement,
    PlanetaryBase, PlanetaryFault, PlanetaryGear, PlanetaryGearOptions, PlanetaryLayout,
    PlanetarySet, PlanetarySetSpec, PlanetarySpec, Rack, RackSpec, RingWall, Teeth, ToothPlane,
    ToothStress, TrainStress, WormDrive, WormSizes, WormSpec, bevel_gears, external_gear,
    gear_rack, internal_gear, mesh_gears, mesh_rack, planetary_gear, planetary_layout,
    print_in_place_planetary, validate_planetary, worm_drive,
};
pub use geneva::{GenevaDrive, GenevaSpec, geneva_drive};
pub use heal::RemoveError;
pub use hull::HullError;
pub use ids::{Id, PointId, Side, Table, Triangle};
pub use implicit::graded::{Graded, Ramp};
pub use implicit::lattice::{LatticeSurface, LatticeWall};
pub use implicit::{Implicit, PathEnds};
pub use in_file::{JoinedInFile, PlaceOrder, join_in_file, point_in_file};
pub use inspect_error::{InspectError, InspectErrorKind};
pub use interference::{Clash, Interference};
pub use joint::{
    BallJointSizes, BallJointSpec, BayonetSizes, BayonetSpec, BearingSpec, BoltLatchSizes,
    BoltLatchSpec, BoxHingeSizes, BoxHingeSpec, DovetailSizes, DovetailSpec, FlatHingeRange,
    FlatHingeSizes, FlatHingeSpec, HingePin, HingeSizes, HingeSpec, InsertSizes, InsertSpec, Joint,
    JointBend, JointError, JointExtra, JointFault, JointForced, JointHalf, JointHold, JointLean,
    JointSwing, JointTravel, LatchChange, NutShape, NutSizes, NutSpec, NutWay, Pocket,
    ScrewLidSizes, ScrewLidSpec, SnapFitSizes, SnapFitSpec, SnapLatch, SnapLatchSizes,
    SnapLatchSpec, SnapRingSizes, SnapRingSpec, SnapTongue, SnapTongueSizes, SnapTongueSpec,
    SpringMaterial, ball_joint, bayonet, bearing_seat, bolt_latch, box_hinge, dovetail, flat_hinge,
    insert_pocket, nut_pocket, pin_hinge, print_in_place_hinge, screw_lid, snap_fit, snap_latch,
    snap_ring, snap_tongue, split_bearing_seat,
};
pub use lap::{LapError, LapGaps, LapPieces, LapSpec};
pub use machining::{
    DrillHead, DrillOptions, FeatureError, FeatureErrorKind, ReliefOptions, relief,
};
pub use mass::{Inertia, LinearProps, MainBox, MaterialDensity, SurfaceProps, VolumeProps};
pub use mates::{MateError, MateFailure, MateGeometry, MatePair, MateRule, MateSolution, Mates};
pub use mesh::Mesh;
pub use motion::{
    Approach, MayTouch, Motion, MotionError, MotionPart, MotionReport, PartMove, PartPath,
    PartRest, PartTrack, Play, PlayStop, placement_at, play_of, screw_moves,
};
pub use nearest::Nearby;
pub use nearest::closest_on_triangle;
pub use offset::{GridWall, NoExactWall, OffsetError, WallTrouble};
pub use paint::{Color, PaintError, Painted};
pub use path::{
    Arrival, Chain, ChainPen, Corner, CornerCut, EllipseOptions, Loop, Path, RectanglePosition,
    SmoothOptions, polyside_inner_radius, toward,
};
pub use pattern::{CopyCircle, CopyRow};
pub use pick::FaceReach;
pub use pinch::{ThinOrigin, ThinStart, ThinStarts};
pub use pipe::{PipeArm, PipeOptions, branched_pipe, rounded_branched_pipe};
pub use placement::{Placement, PlacementError};
pub use plane::{Axis, Direction, Plane, PlaneName};
pub use primitive::{
    BoxPosition, RingOptions, RoundOptions, block, cone, cylinder, ellipsoid, sphere, torus,
};
pub use printing::{
    AirStart, BedFit, BetterDirection, DirectionGain, DirectionRules, DirectionStep, DirectionTest,
    Growth, HeldPoint, LayerHeight, LongestBridge, ON_BED, OverhangAngle, OverhangHold,
    OverhangPlace, PrintDirection, PrintDirections, PrintGoal, PrintRoom, SMALL_OVERHANG,
};
pub use probe::{Probe, ProbeFace};
pub use profile::Profile;
pub use repair::{
    CutFace, DroppedPiece, FilledHole, InnerFacing, InnerSurface, MeshFaults, RepairError,
    RepairErrorKind, RepairOptions, RepairReport, Repaired,
};
pub use resize::Resize;
pub use roof::SkeletonLine;
pub use section::Halves;
pub use sheet::{PunchOptions, Sheet};
pub use shells::{GridMade, WallError, WallWay, Walled};
pub use shown::{FoundSurface, Sureness};
pub use side::PointSide;
pub use simplify::{FewerOptions, FewerTriangles, SimplifyError, SimplifyErrorKind};
pub use sketch::{Pin, Sketch, SketchError, SketchRule, Solved};
pub use skin::{FaceOutline, Skin, SkinError, SkinErrorKind};
pub use slide::{Slide, SlideError};
pub use solid::{ClosedSurface, Solid};
pub use spring::{
    CompressionSpec, ExtensionSpec, Spring, SpringEnds, SpringHook, SpringRise, SpringShape,
    SpringWire, TorsionSpec, compression_spring, extension_spring, torsion_spring,
};
pub use stretch::{StretchError, StretchErrorKind};
pub use surface::Surface;
pub use surface::beside::RoundGap;
pub use sweep::{
    ExtrudeOptions, LoftCourse, LoftOptions, RidgeOptions, ScaleLaw, Section, SizeStop,
    SurfaceSweepError, SurfaceSweepOptions, SweepChange, SweepError, SweepFrame, SweepGuides,
    SweepOptions, SweepSize, SweepStop, SweepTwist, SweepWall, ThreadOptions, ThreadSize,
    TwistStop, extrude, extrude_beveled, extrude_shaped, loft, loft_shaped, revolve, sweep,
    sweep_between, thread_cutter, thread_ridge, threaded_rod,
};
pub use text::{
    FontMetrics, RoundLetters, TextAlign, TextError, TextMetrics, TextOptions, TextSpacing,
};
pub use thick::BallRoom;
pub use threads::in_parallel;
pub use tolerance::{REACH, SPECK, Tolerance};
pub use topology::{
    Curvature, Edge, EdgeFinder, EdgeId, EdgeKind, EdgeRule, EdgeShape, Face, FaceFinder, FaceId,
    FaceLoop, FaceRule, FaceShape, FaceSpot, Finder, FinderOrder, Found, LoopFinder, LoopRule,
    Miss, NearMiss, Outlines, Rule, SIZE_SLACK, Size, SizeGap, SolidSummary, Test, Topology,
    Vertex, VertexFinder, VertexId, VertexRule,
};
pub use trimmed::error::{TrimmedError, TrimmedErrorKind};
pub use trimmed::{
    CornerNumber, EdgeCurve, EdgeNumber, EdgeSpline, EdgeUse, SplineQuery, SurfaceSpline,
    SweptSpline, TrimmedBody, TrimmedEdge, TrimmedFace, TrimmedSurface,
};
pub use vector::{ORIGIN, V2, V3, v2, v3};
pub use walls::{Span, Taper, Thinnest};
pub use wire::{Hand, SpaceCurve, TurnOptions, Wire};
pub use works::{AtLeast, AtMost};
