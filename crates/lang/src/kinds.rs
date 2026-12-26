//! How values are held while a model runs
//!
//! Each [`Kind`] is one Rust type. A checked expression is a [`Code`] of the type that it gives, and variables lie in banks of
//! one type each, at the [`Place`] that the checker gave them. So a value of the wrong kind cannot be written down once a program is checked, and nothing here has a case for one

use std::rc::Rc;

use crate::host::Opaque;
pub use crate::machine::{Elements, Real, Shared, Text};
use crate::machine::{Flow, Machine};
use crate::place::{Place, alone};
use crate::source::Span;

/// A step of a checked program that gives a `T`
pub struct Code<T>(Rc<Run<T>>);

/// What a step does
type Run<T> = dyn Fn(&mut Machine) -> Flow<T>;

impl<T> Clone for Code<T> {
    fn clone(&self) -> Self {
        Self(Rc::clone(&self.0))
    }
}

impl<T: 'static> Code<T> {
    /// From what it does
    pub fn new(run: impl Fn(&mut Machine) -> Flow<T> + 'static) -> Self {
        Self(Rc::new(run))
    }

    /// Runs it
    pub fn run(&self, machine: &mut Machine) -> Flow<T> {
        (self.0)(machine)
    }

    /// With a change that cannot fail
    pub fn map<U: 'static>(self, change: impl Fn(T) -> U + 'static) -> Code<U> {
        Code::new(move |m| self.run(m).map(&change))
    }
}

impl<T: Clone + 'static> Code<T> {
    /// The same value each time
    pub fn constant(value: T) -> Self {
        Self::new(move |_| Ok(value.clone()))
    }
}

/// The fields of a record or a tuple, in the bank of their kind
pub type Record = Rc<Banks>;

/// A case with what it holds
#[derive(Clone)]
pub struct Variant {
    /// The number of the case in its enum
    pub tag: usize,
    /// What it holds
    pub fields: Record,
}

impl Variant {
    /// The number of `None`
    pub const NONE: usize = 0;
    /// The number of `Some`
    pub const SOME: usize = 1;
    /// The number of `Ok`
    pub const OK: usize = 0;
    /// The number of `Err`
    pub const ERR: usize = 1;

    /// A case that holds one value
    pub fn of<K: Kind>(tag: usize, value: K) -> Self {
        Self {
            tag,
            fields: alone(value),
        }
    }

    /// `None`
    pub fn none() -> Self {
        Self {
            tag: Self::NONE,
            fields: Record::default(),
        }
    }

    /// `Some`
    pub fn some<K: Kind>(value: K) -> Self {
        Self::of(Self::SOME, value)
    }

    /// The one value that it holds
    pub fn only<K: Kind>(&self) -> Flow<K> {
        Place::only(K::ID).read(&self.fields)
    }
}

/// A type of Rust that values of the language have
///
/// A copy of one is made wherever a model reads a name, and nothing pays for it. So it takes no memory that grows with the value
pub trait Kind: Clone + 'static {
    /// Its number
    const ID: KindId;

    /// The places for values of this kind. Only a [`Place`] looks into them
    fn bank(banks: &Banks) -> &[Option<Self>];

    /// The same to write to
    fn bank_mut(banks: &mut Banks) -> &mut Vec<Option<Self>>;

    /// Forgets the type for the checker, which keeps it beside the code
    fn any(code: Code<Self>) -> AnyCode;

    /// Takes the type back, if it is this one. It runs while checking, never while the model runs
    fn known(any: AnyCode) -> Option<Code<Self>>;

    /// How a value of the SDK looks in `dbg`
    fn describe(&self) -> String {
        String::new()
    }
}

/// A kind that lists can hold. A list of lists holds each of them in a record
pub trait Element: Kind {}

/// What holds a value of the SDK
macro_rules! held {
    (shared $ty:ty) => { $crate::kinds::Shared<$ty> };
    (copied $ty:ty) => { $ty };
    (counted $ty:ty) => { $ty };
}

/// Compiles only for a type that has no memory of its own
const fn is_copied<T: Copy>() {}

macro_rules! kinds {
    ($d:tt
     core { $($name:ident $names:ident $field:ident $fields:ident: $ty:ty,)* }
     geometry { $($geo:ident $geos:ident $geo_field:ident $geo_fields:ident: $hold:ident $geo_ty:ty,)* }) => {
        /// The number of a kind
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum KindId { $($name, $names,)* $($geo, $geos,)* }

        /// Values sorted by their kind
        #[derive(Clone, Default)]
        pub struct Banks {
            $($field: Vec<Option<$ty>>,)*
            rest: Vec<Bank>,
        }

        /// One bank of a kind that few records use, so a record pays only for the kinds it holds
        #[derive(Clone)]
        enum Bank {
            $($names(Vec<Option<crate::kinds::Elements<$ty>>>),)*
            $($geo(Vec<Option<held!($hold $geo_ty)>>), $geos(Vec<Option<crate::kinds::Elements<held!($hold $geo_ty)>>>),)*
        }

        /// Code of any kind, as the checker hands it around beside its type
        #[derive(Clone)]
        pub enum AnyCode {
            $($name(Code<$ty>), $names(Code<crate::kinds::Elements<$ty>>),)*
            $($geo(Code<held!($hold $geo_ty)>), $geos(Code<crate::kinds::Elements<held!($hold $geo_ty)>>),)*
        }

        impl KindId {
            /// Whether values of this kind are lists
            pub fn is_list(self) -> bool {
                match self {
                    $(Self::$name => false, Self::$names => true,)*
                    $(Self::$geo => false, Self::$geos => true,)*
                }
            }

            /// The kind of what a list holds. A value that is no list has none, and stands for itself
            pub fn element(self) -> Self {
                match self {
                    $(Self::$names => Self::$name,)*
                    $(Self::$geos => Self::$geo,)*
                    other => other,
                }
            }

            /// The kind of a list of these. A list of lists is one of records
            pub fn list(self) -> Self {
                match self {
                    $(Self::$name => Self::$names,)*
                    $(Self::$geo => Self::$geos,)*
                    _ => Self::Records,
                }
            }
        }

        $(kinds!(@core $name $field $ty); kinds!(@rest $names $fields crate::kinds::Elements<$ty>);
          impl Element for $ty {})*
        $(kinds!(@sdk $geo $geo_field held!($hold $geo_ty)); kinds!(@rest $geos $geo_fields crate::kinds::Elements<held!($hold $geo_ty)>);
          kinds!(@opaque $hold $geo_ty);
          impl Element for held!($hold $geo_ty) {})*

        /// Runs an expression for the kind of a code, with the code as it is typed
        macro_rules! each {
            ($d any:expr, $d code:ident => $d body:expr) => {
                match $d any {
                    $(#[allow(clippy::clone_on_copy, clippy::let_unit_value, clippy::unit_arg, reason = "the body is the same for every kind")]
                      $crate::kinds::AnyCode::$name($d code) => $d body, #[allow(clippy::clone_on_copy, clippy::let_unit_value, clippy::unit_arg, reason = "the body is the same for every kind")]
                      $crate::kinds::AnyCode::$names($d code) => $d body,)*
                    $(#[allow(clippy::clone_on_copy, clippy::let_unit_value, clippy::unit_arg, reason = "the body is the same for every kind")]
                      $crate::kinds::AnyCode::$geo($d code) => $d body, #[allow(clippy::clone_on_copy, clippy::let_unit_value, clippy::unit_arg, reason = "the body is the same for every kind")]
                      $crate::kinds::AnyCode::$geos($d code) => $d body,)*
                }
            };
        }

        /// Runs an expression with a type parameter for the kind with a number
        macro_rules! of_kind {
            ($d id:expr, $d kind:ident => $d body:expr) => {
                match $d id {
                    $(#[allow(clippy::clone_on_copy, clippy::let_unit_value, clippy::unit_arg, reason = "the body is the same for every kind")]
                      $crate::kinds::KindId::$name => { type $d kind = $ty; $d body }
                      #[allow(clippy::clone_on_copy, clippy::let_unit_value, clippy::unit_arg, reason = "the body is the same for every kind")]
                      $crate::kinds::KindId::$names => { type $d kind = crate::kinds::Elements<$ty>; $d body })*
                    $(#[allow(clippy::clone_on_copy, clippy::let_unit_value, clippy::unit_arg, reason = "the body is the same for every kind")]
                      $crate::kinds::KindId::$geo => { type $d kind = $crate::kinds::held!($hold $geo_ty); $d body }
                      #[allow(clippy::clone_on_copy, clippy::let_unit_value, clippy::unit_arg, reason = "the body is the same for every kind")]
                      $crate::kinds::KindId::$geos => { type $d kind = crate::kinds::Elements<$crate::kinds::held!($hold $geo_ty)>; $d body })*
                }
            };
        }

        /// The same for what a list can hold
        macro_rules! of_element {
            ($d id:expr, $d kind:ident => $d body:expr) => {
                match $d id {
                    $(#[allow(clippy::clone_on_copy, clippy::let_unit_value, clippy::unit_arg, reason = "the body is the same for every kind")]
                      $crate::kinds::KindId::$name => { type $d kind = $ty; $d body })*
                    $(#[allow(clippy::clone_on_copy, clippy::let_unit_value, clippy::unit_arg, reason = "the body is the same for every kind")]
                      $crate::kinds::KindId::$geo => { type $d kind = $crate::kinds::held!($hold $geo_ty); $d body })*
                    // the element of a list of lists is a record around the inner one
                    _ => { type $d kind = $crate::kinds::Record; $d body }
                }
            };
        }
    };
    (@core $name:ident $field:ident $ty:ty) => {
        impl Kind for $ty {
            const ID: KindId = KindId::$name;
            fn bank(banks: &Banks) -> &[Option<Self>] {
                &banks.$field
            }
            fn bank_mut(banks: &mut Banks) -> &mut Vec<Option<Self>> {
                &mut banks.$field
            }
            kinds!(@code $name);
        }
    };
    (@rest $name:ident $_field:ident $ty:ty) => {
        impl Kind for $ty {
            const ID: KindId = KindId::$name;
            kinds!(@rest_bank $name);
            kinds!(@code $name);
        }
    };
    (@sdk $name:ident $_field:ident $ty:ty) => {
        impl Kind for $ty {
            const ID: KindId = KindId::$name;
            kinds!(@rest_bank $name);
            fn describe(&self) -> String {
                crate::sdk::Describe::describe(self)
            }
            kinds!(@code $name);
        }
    };
    (@rest_bank $name:ident) => {
        fn bank(banks: &Banks) -> &[Option<Self>] {
            banks
                .rest
                .iter()
                .find_map(|one| match one {
                    Bank::$name(bank) => Some(bank.as_slice()),
                    _ => None,
                })
                .unwrap_or(&[])
        }
        fn bank_mut(banks: &mut Banks) -> &mut Vec<Option<Self>> {
            let at = banks
                .rest
                .iter()
                .position(|one| matches!(one, Bank::$name(_)))
                .unwrap_or_else(|| {
                    banks.rest.push(Bank::$name(Vec::new()));
                    banks.rest.len() - 1
                });
            let Bank::$name(bank) = &mut banks.rest[at] else {
                unreachable!("the entry at `at` holds this kind")
            };
            bank
        }
    };
    (@opaque copied $ty:ty) => {
        const _: () = is_copied::<$ty>();
        kinds!(@opaque counted $ty);
    };
    (@opaque counted $ty:ty) => {
        impl Opaque for $ty {
            type Kept = Self;
            fn keep(self) -> Self {
                self
            }
            fn take(kept: Self, _: &mut Machine, _: Span) -> Flow<Self> {
                Ok(kept)
            }
        }
    };
    (@opaque shared $ty:ty) => {
        impl Opaque for $ty {
            type Kept = Shared<Self>;
            fn keep(self) -> Shared<Self> {
                Shared::new(self)
            }
            fn take(kept: Shared<Self>, machine: &mut Machine, span: Span) -> Flow<Self> {
                kept.taken(machine, span)
            }
        }
    };
    (@code $name:ident) => {
        fn any(code: Code<Self>) -> AnyCode {
            AnyCode::$name(code)
        }
        fn known(any: AnyCode) -> Option<Code<Self>> {
            match any {
                AnyCode::$name(code) => Some(code),
                _ => None,
            }
        }
    };
}

kinds! { $
    core {
        // every quantity and every number with a fraction
        Real Reals real reals: crate::kinds::Real,
        Whole Wholes whole wholes: i64,
        Truth Truths truth truths: bool,
        Text Texts text texts: crate::kinds::Text,
        Nothing Nothings nothing nothings: (),
        Point2 Points2 point2 points2: [crate::kinds::Real; 2],
        Point3 Points3 point3 points3: [crate::kinds::Real; 3],
        Record Records record records: crate::kinds::Record,
        Variant Variants variant variants: crate::kinds::Variant,
    }
    // a model copies a value whenever it reads a name, so no copy may take memory: `copied` ones have none of their own, `shared`
    // ones lie behind one counter, and `counted` ones have such counters inside
    geometry {
        Fault Faults fault faults: counted crate::machine::Raised,
        Path Paths path all_path: shared feruscad::Path,
        Loop Loops outline all_outline: shared feruscad::Loop,
        Drawing Drawings drawing all_drawing: shared feruscad::Drawing,
        Solid Solids solid all_solid: shared feruscad::Solid,
        Direction Directions direction all_direction: copied feruscad::Direction,
        Axis Axes axis all_axis: copied feruscad::Axis,
        Plane Planes plane all_plane: copied feruscad::Plane,
        Move Moves movement all_movement: copied feruscad::Move,
        Bounds2 AllBounds2 bounds2 all_bounds2: copied feruscad::Bounds2,
        Bounds3 AllBounds3 bounds3 all_bounds3: copied feruscad::Bounds3,
        Gap Gaps gap all_gap: copied crate::sdk::Gap,
        Joint Joints joint all_joint: copied crate::sdk::Joint,
        Seam Seams seam all_seam: copied feruscad::Seam,
        Supports AllSupports supports all_supports: copied feruscad::Supports,
        Brim Brims brim all_brim: copied feruscad::Brim,
        Relief Reliefs relief all_relief: copied feruscad::Relief,
        Color Colors color all_color: copied crate::sdk::Color,
        Filament Filaments filament all_filament: shared feruscad::Filament,
        Body Bodies body all_body: shared feruscad::Body,
        Painted AllPainted painted all_painted: shared feruscad::Painted,
        Part Parts part all_part: shared feruscad::Part,
        PartFit PartFits part_fit all_part_fit: shared crate::asks::Asked<feruscad::PartFit>,
        PartItem PartItems part_item all_part_item: shared crate::sdk::Item,
        FitSide FitSides fit_side all_fit_side: shared crate::sdk::Side,
        Requirement Requirements requirement all_requirement: shared crate::asks::Asked<feruscad::Requirement>,
        Tolerance Tolerances tolerance all_tolerance: shared crate::sdk::Tolerance,
        StackLimits AllStackLimits stack_limits all_stack_limits: shared crate::sdk::Limits,
        ToleranceContributor ToleranceContributors tolerance_contributor all_tolerance_contributor: shared crate::sdk::Link,
        ToleranceChain ToleranceChains tolerance_chain all_tolerance_chain: shared crate::sdk::Chain,
        PartTolerance PartTolerances part_tolerance all_part_tolerance: shared crate::sdk::Loose,
        GeometricStack GeometricStacks geometric_stack all_geometric_stack: shared crate::sdk::Stack,
        Printer Printers printer all_printer: shared feruscad::Printer,
        Design Designs design all_design: shared feruscad::Design,
        Verified AllVerified verified all_verified: shared feruscad::Verified,
        Font Fonts font all_font: shared feruscad::Font,
        FaceFinder FaceFinders face_finder all_face_finder: shared crate::sdk::FaceFinder,
        EdgeFinder EdgeFinders edge_finder all_edge_finder: shared crate::sdk::EdgeFinder,
        CornerFinder CornerFinders corner_finder all_corner_finder: shared crate::sdk::CornerFinder,
        Order Orders order all_order: copied feruscad::Order,
        FaceName FaceNames face_name all_face_name: shared feruscad::FaceName,
        Face AllFace face all_face: shared feruscad::Face,
        Edge AllEdge edge all_edge: shared feruscad::Edge,
        Corner AllCorner corner all_corner: copied feruscad::Corner,
        Faces AllFaces faces all_faces: shared feruscad::Faces,
        Edges AllEdges edges all_edges: shared feruscad::Edges,
        FeatureFinder FeatureFinders feature_finder all_feature_finder: shared crate::sdk::FeatureFinder,
        Feature Features feature all_feature: shared feruscad::Feature,
        Bore Bores bore all_bore: shared feruscad::Bore,
        Implicit Implicits implicit all_implicit: shared crate::sdk::Implicit,
        Graded AllGraded graded all_graded: shared crate::sdk::Graded,
        Skin Skins skin all_skin: shared feruscad::Skin,
        Unrolled AllUnrolled unrolled all_unrolled: shared feruscad::Unrolled,
        Balance Balances balance all_balance: copied feruscad::Balance,
        GripPattern GripPatterns grip_pattern all_grip_pattern: copied feruscad::GripPattern,
        GripEnd GripEnds grip_end all_grip_end: copied feruscad::GripEnd,
        HeightMap HeightMaps height_map all_height_map: shared feruscad::HeightMap,
        TextureSpan TextureSpans texture_span all_texture_span: copied crate::sdk::Reach,
        File Files file all_file: shared crate::sdk::File,
        MeshFile MeshFiles mesh_file all_mesh_file: shared feruscad::MeshFile,
        ScannedPart ScannedParts scanned_part all_scanned_part: shared feruscad::ScannedPart,
        DrawingFile DrawingFiles drawing_file all_drawing_file: shared feruscad::DrawingFile,
        FileOutline FileOutlines file_outline all_file_outline: shared feruscad::FileOutline,
        Wire Wires wire all_wire: shared feruscad::Wire,
        FreeSurface FreeSurfaces free_surface all_free_surface: shared feruscad::FreeSurface,
        FreePatch FreePatches free_patch all_free_patch: shared feruscad::FreePatch,
        LoftEnd LoftEnds loft_end all_loft_end: copied feruscad::LoftEnd,
        Bar Bars bar all_bar: copied feruscad::Bar,
        InlayFit InlayFits inlay_fit all_inlay_fit: copied feruscad::InlayFit,
        CutGrip CutGrips cut_grip all_cut_grip: shared crate::sdk::CutGrip,
        LaidTexture LaidTextures laid_texture all_laid_texture: shared crate::sdk::LaidTexture,
        FreeSkin FreeSkins free_skin all_free_skin: shared feruscad::FreeSkin,
        Nozzle Nozzles nozzle all_nozzle: copied feruscad::Nozzle,
        Assembly Assemblies assembly all_assembly: shared feruscad::Assembly,
        Mated AllMated mated all_mated: shared feruscad::Mated,
        RigidGroup RigidGroups rigid_group all_rigid_group: shared feruscad::RigidGroup,
        Subassembly Subassemblies subassembly all_subassembly: shared crate::sdk::Subassembly,
        Seat Seats seat all_seat: shared feruscad::Seat,
        Mate Mates mate all_mate: shared feruscad::Mate,
        Member Members member all_member: shared crate::sdk::Member,
        MemberPair MemberPairs member_pair all_member_pair: shared crate::sdk::MemberPair,
        PlaySource PlaySources play_source all_play_source: copied feruscad::PlaySource,
        PlayEnvelope PlayEnvelopes play_envelope all_play_envelope: shared feruscad::PlayEnvelope,
        TurnMotion TurnMotions turn_motion all_turn_motion: shared crate::sdk::TurnMotion,
        SlideMotion SlideMotions slide_motion all_slide_motion: shared crate::sdk::SlideMotion,
        TurnMove TurnMoves turn_move all_turn_move: copied crate::sdk::TurnMove,
        SlideMove SlideMoves slide_move all_slide_move: copied crate::sdk::SlideMove,
        MotionPart MotionParts motion_part all_motion_part: shared crate::sdk::MotionPart,
        WayUp WaysUp way_up all_way_up: shared crate::sdk::WayUp,
        PlayLimit PlayLimits play_limit all_play_limit: copied crate::sdk::PlayLimit,
        InsertStep InsertSteps insert_step all_insert_step: shared crate::sdk::InsertStep,
        EdgeChoice EdgeChoices edge_choice all_edge_choice: shared crate::sdk::EdgeChoice,
        FaceChoice FaceChoices face_choice all_face_choice: shared crate::sdk::FaceChoice,
        EdgeRound EdgeRounds edge_round all_edge_round: shared crate::sdk::EdgeRound,
        RadiusAt AllRadiusAt radius_at all_radius_at: copied feruscad::RadiusAt,
        Across AllAcross across all_across: copied feruscad::Across,
        ToothLean ToothLeans tooth_lean all_tooth_lean: copied feruscad::ToothLean,
        Gear Gears gear all_gear: shared feruscad::Gear,
        GearDrive GearDrives gear_drive all_gear_drive: shared feruscad::GearDrive,
        BevelGears AllBevelGears bevel_gears all_bevel_gears: shared feruscad::BevelGears,
        WormGears AllWormGears worm_gears all_worm_gears: shared feruscad::WormGears,
        PlanetaryGears AllPlanetaryGears planetary_gears all_planetary_gears: shared feruscad::PlanetaryGears,
        PlanetarySet PlanetarySets planetary_set all_planetary_set: shared feruscad::PlanetarySet,
        StepDrive StepDrives step_drive all_step_drive: shared feruscad::StepDrive,
        DrillHead DrillHeads drill_head all_drill_head: copied crate::sdk::DrillHead,
        EdgeFinish EdgeFinishes edge_finish all_edge_finish: copied feruscad::EdgeFinish,
        StepFile StepFiles step_file all_step_file: shared feruscad::StepFile,
        StepBody StepBodies step_body all_step_body: shared feruscad::StepBody,
        Section Sections section all_section: shared crate::sdk::Section,
        SweepFrame SweepFrames sweep_frame all_sweep_frame: shared feruscad::SweepFrame,
        TwistAt AllTwistAt twist_at all_twist_at: copied feruscad::TwistAt,
        SweepTwist SweepTwists sweep_twist all_sweep_twist: shared feruscad::SweepTwist,
        SizeAt AllSizeAt size_at all_size_at: copied feruscad::SizeAt,
        SweepSize SweepSizes sweep_size all_sweep_size: shared feruscad::SweepSize,
        SweepWall SweepWalls sweep_wall all_sweep_wall: copied feruscad::SweepWall,
        DrawingAt AllDrawingAt drawing_at all_drawing_at: shared feruscad::DrawingAt,
        SweepChange SweepChanges sweep_change all_sweep_change: copied feruscad::SweepChange,
        LoftCourse LoftCourses loft_course all_loft_course: copied feruscad::LoftCourse,
        PipeArm PipeArms pipe_arm all_pipe_arm: shared feruscad::PipeArm,
        SpringTip SpringTips spring_tip all_spring_tip: copied crate::sdk::SpringTip,
        SpringWire SpringWires spring_wire all_spring_wire: copied feruscad::SpringWire,
        SpringRise SpringRises spring_rise all_spring_rise: copied feruscad::SpringRise,
        SpringShape SpringShapes spring_shape all_spring_shape: copied feruscad::SpringShape,
        Spring Springs spring all_spring: shared feruscad::Spring,
        Fastener Fasteners fastener all_fastener: copied feruscad::Fastener,
        HexNut HexNuts hex_nut all_hex_nut: copied feruscad::HexNut,
        Washer Washers washer all_washer: copied feruscad::Washer,
        HeatSetInsert HeatSetInserts heat_set_insert all_heat_set_insert: copied feruscad::HeatSetInsert,
        NemaMotor NemaMotors nema_motor all_nema_motor: copied feruscad::NemaMotor,
        BallBearing BallBearings ball_bearing all_ball_bearing: copied feruscad::BallBearing,
        StandardSpring StandardSprings standard_spring all_standard_spring: copied feruscad::StandardSpring,
        Medium Mediums medium all_medium: copied feruscad::Medium,
        DriveTool DriveTools drive_tool all_drive_tool: copied feruscad::DriveTool,
    }
}

#[allow(
    clippy::single_component_path_imports,
    reason = "this is how other modules find the macros"
)]
pub(crate) use {each, held, of_element, of_kind};
