//! How values are held while a model runs
//!
//! Each [`Kind`] is one Rust type. A checked expression is a [`Code`] of the type that it gives, and variables lie in banks of
//! one type each, at the [`Place`] that the checker gave them. So a value of the wrong kind cannot be written down once a program is checked, and nothing here has a case for one

use std::rc::Rc;

pub use crate::machine::{Elements, Real, Text};
use crate::machine::{Flow, Machine};
use crate::place::{Place, alone};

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

macro_rules! kinds {
    ($d:tt
     core { $($name:ident $names:ident $field:ident $fields:ident: $ty:ty,)* }
     geometry { $($geo:ident $geos:ident $geo_field:ident $geo_fields:ident: $geo_ty:ty,)* }) => {
        /// The number of a kind
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum KindId { $($name, $names,)* $($geo, $geos,)* }

        /// Values sorted by their kind
        #[derive(Clone, Default)]
        pub struct Banks {
            $($field: Vec<Option<$ty>>,)*
            rest: Option<Box<Rest>>,
        }

        /// The banks that few records use, so that most of them stay small
        #[derive(Clone, Default)]
        struct Rest {
            $($fields: Vec<Option<crate::kinds::Elements<$ty>>>,)*
            $($geo_field: Vec<Option<$geo_ty>>, $geo_fields: Vec<Option<crate::kinds::Elements<$geo_ty>>>,)*
        }

        /// Code of any kind, as the checker hands it around beside its type
        #[derive(Clone)]
        pub enum AnyCode {
            $($name(Code<$ty>), $names(Code<crate::kinds::Elements<$ty>>),)*
            $($geo(Code<$geo_ty>), $geos(Code<crate::kinds::Elements<$geo_ty>>),)*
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
        $(kinds!(@sdk $geo $geo_field $geo_ty); kinds!(@rest $geos $geo_fields crate::kinds::Elements<$geo_ty>);
          impl Element for $geo_ty {})*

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
                      $crate::kinds::KindId::$geo => { type $d kind = $geo_ty; $d body }
                      #[allow(clippy::clone_on_copy, clippy::let_unit_value, clippy::unit_arg, reason = "the body is the same for every kind")]
                      $crate::kinds::KindId::$geos => { type $d kind = crate::kinds::Elements<$geo_ty>; $d body })*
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
                      $crate::kinds::KindId::$geo => { type $d kind = $geo_ty; $d body })*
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
    (@rest $name:ident $field:ident $ty:ty) => {
        impl Kind for $ty {
            const ID: KindId = KindId::$name;
            fn bank(banks: &Banks) -> &[Option<Self>] {
                banks.rest.as_ref().map_or(&[], |rest| &rest.$field)
            }
            fn bank_mut(banks: &mut Banks) -> &mut Vec<Option<Self>> {
                &mut banks.rest.get_or_insert_default().$field
            }
            kinds!(@code $name);
        }
    };
    (@sdk $name:ident $field:ident $ty:ty) => {
        impl Kind for $ty {
            const ID: KindId = KindId::$name;
            fn bank(banks: &Banks) -> &[Option<Self>] {
                banks.rest.as_ref().map_or(&[], |rest| &rest.$field)
            }
            fn bank_mut(banks: &mut Banks) -> &mut Vec<Option<Self>> {
                &mut banks.rest.get_or_insert_default().$field
            }
            fn describe(&self) -> String {
                crate::sdk::Describe::describe(self)
            }
            kinds!(@code $name);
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
    geometry {
        Fault Faults fault faults: crate::machine::Raised,
        Path Paths path all_path: bloodcad::Path,
        Loop Loops outline all_outline: bloodcad::Loop,
        Drawing Drawings drawing all_drawing: bloodcad::Drawing,
        Solid Solids solid all_solid: bloodcad::Solid,
        Direction Directions direction all_direction: bloodcad::Direction,
        Axis Axes axis all_axis: bloodcad::Axis,
        Plane Planes plane all_plane: bloodcad::Plane,
        Move Moves movement all_movement: bloodcad::Move,
        Bounds2 AllBounds2 bounds2 all_bounds2: bloodcad::Bounds2,
        Bounds3 AllBounds3 bounds3 all_bounds3: bloodcad::Bounds3,
        Gap Gaps gap all_gap: crate::sdk::Gap,
        Joint Joints joint all_joint: crate::sdk::Joint,
        Seam Seams seam all_seam: bloodcad::Seam,
        Supports AllSupports supports all_supports: bloodcad::Supports,
        Brim Brims brim all_brim: bloodcad::Brim,
        Color Colors color all_color: crate::sdk::Color,
        Filament Filaments filament all_filament: bloodcad::Filament,
        Body Bodies body all_body: bloodcad::Body,
        BedFace BedFaces bed_face all_bed_face: crate::sdk::BedFace,
        PieceTurns AllPieceTurns piece_turns all_piece_turns: crate::sdk::PieceTurns,
        Painted AllPainted painted all_painted: bloodcad::Painted,
        Part Parts part all_part: bloodcad::Part,
        PartFit PartFits part_fit all_part_fit: crate::asks::Asked<bloodcad::PartFit>,
        Requirement Requirements requirement all_requirement: crate::asks::Asked<bloodcad::Requirement>,
        Printer Printers printer all_printer: bloodcad::Printer,
        Design Designs design all_design: bloodcad::Design,
        Verified AllVerified verified all_verified: bloodcad::Verified,
        Font Fonts font all_font: bloodcad::Font,
        FaceFinder FaceFinders face_finder all_face_finder: crate::sdk::FaceFinder,
        EdgeFinder EdgeFinders edge_finder all_edge_finder: crate::sdk::EdgeFinder,
        CornerFinder CornerFinders corner_finder all_corner_finder: crate::sdk::CornerFinder,
        Order Orders order all_order: bloodcad::Order,
        FaceName FaceNames face_name all_face_name: bloodcad::FaceName,
        Face AllFace face all_face: bloodcad::Face,
        Edge AllEdge edge all_edge: bloodcad::Edge,
        Corner AllCorner corner all_corner: bloodcad::Corner,
        Faces AllFaces faces all_faces: bloodcad::Faces,
        Edges AllEdges edges all_edges: bloodcad::Edges,
        FeatureFinder FeatureFinders feature_finder all_feature_finder: crate::sdk::FeatureFinder,
        Feature Features feature all_feature: bloodcad::Feature,
        Bore Bores bore all_bore: bloodcad::Bore,
        Implicit Implicits implicit all_implicit: crate::sdk::Implicit,
        Graded AllGraded graded all_graded: crate::sdk::Graded,
        Skin Skins skin all_skin: bloodcad::Skin,
        Unrolled AllUnrolled unrolled all_unrolled: bloodcad::Unrolled,
        Balance Balances balance all_balance: bloodcad::Balance,
        GripPattern GripPatterns grip_pattern all_grip_pattern: bloodcad::GripPattern,
        GripEnd GripEnds grip_end all_grip_end: bloodcad::GripEnd,
        HeightMap HeightMaps height_map all_height_map: bloodcad::HeightMap,
        TextureSpan TextureSpans texture_span all_texture_span: crate::sdk::Reach,
        File Files file all_file: crate::sdk::File,
        MeshFile MeshFiles mesh_file all_mesh_file: bloodcad::MeshFile,
        ScannedPart ScannedParts scanned_part all_scanned_part: bloodcad::ScannedPart,
        DrawingFile DrawingFiles drawing_file all_drawing_file: bloodcad::DrawingFile,
        FileOutline FileOutlines file_outline all_file_outline: bloodcad::FileOutline,
        Wire Wires wire all_wire: bloodcad::Wire,
        FreeSurface FreeSurfaces free_surface all_free_surface: bloodcad::FreeSurface,
        FreePatch FreePatches free_patch all_free_patch: bloodcad::FreePatch,
        LoftEnd LoftEnds loft_end all_loft_end: bloodcad::LoftEnd,
        Bar Bars bar all_bar: bloodcad::Bar,
        InlayFit InlayFits inlay_fit all_inlay_fit: bloodcad::InlayFit,
        CutGrip CutGrips cut_grip all_cut_grip: crate::sdk::CutGrip,
        LaidTexture LaidTextures laid_texture all_laid_texture: crate::sdk::LaidTexture,
        Nozzle Nozzles nozzle all_nozzle: bloodcad::Nozzle,
        Assembly Assemblies assembly all_assembly: bloodcad::Assembly,
        Mated AllMated mated all_mated: bloodcad::Mated,
        Seat Seats seat all_seat: bloodcad::Seat,
        Mate Mates mate all_mate: bloodcad::Mate,
        Member Members member all_member: crate::sdk::Member,
        MemberPair MemberPairs member_pair all_member_pair: crate::sdk::MemberPair,
        EdgeChoice EdgeChoices edge_choice all_edge_choice: crate::sdk::EdgeChoice,
        FaceChoice FaceChoices face_choice all_face_choice: crate::sdk::FaceChoice,
        EdgeRound EdgeRounds edge_round all_edge_round: crate::sdk::EdgeRound,
        RadiusAt AllRadiusAt radius_at all_radius_at: bloodcad::RadiusAt,
        Across AllAcross across all_across: bloodcad::Across,
        ToothLean ToothLeans tooth_lean all_tooth_lean: bloodcad::ToothLean,
        Gear Gears gear all_gear: bloodcad::Gear,
        GearDrive GearDrives gear_drive all_gear_drive: bloodcad::GearDrive,
        BevelGears AllBevelGears bevel_gears all_bevel_gears: bloodcad::BevelGears,
        WormGears AllWormGears worm_gears all_worm_gears: bloodcad::WormGears,
        PlanetaryGears AllPlanetaryGears planetary_gears all_planetary_gears: bloodcad::PlanetaryGears,
        PlanetarySet PlanetarySets planetary_set all_planetary_set: bloodcad::PlanetarySet,
        StepDrive StepDrives step_drive all_step_drive: bloodcad::StepDrive,
        DrillHead DrillHeads drill_head all_drill_head: crate::sdk::DrillHead,
        EdgeFinish EdgeFinishes edge_finish all_edge_finish: bloodcad::EdgeFinish,
        StepFile StepFiles step_file all_step_file: bloodcad::StepFile,
        StepBody StepBodies step_body all_step_body: bloodcad::StepBody,
    }
}

#[allow(
    clippy::single_component_path_imports,
    reason = "this is how other modules find the macros"
)]
pub(crate) use {each, of_element, of_kind};
