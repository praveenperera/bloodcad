//! The fields of a certificate file. A field that nobody knows here is an error, as it could say
//! something that is not looked at

use serde::Deserialize;

/// What tells whether the rest can be read
#[derive(Deserialize)]
pub(super) struct RawKind {
    pub(super) format: String,
    pub(super) version: u64,
    pub(super) unit: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RawCertificate {
    #[serde(rename = "format")]
    _format: String,
    #[serde(rename = "version")]
    _version: u64,
    #[serde(rename = "unit")]
    _unit: String,
    pub(super) parts: Vec<RawPart>,
    pub(super) claims: Vec<Entry>,
}

/// The files that the claims are about, and where each part goes
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RawPart {
    pub(super) id: String,
    pub(super) assembly_transform: Vec<f64>,
    pub(super) bodies: Vec<RawBody>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RawBody {
    pub(super) id: String,
    pub(super) sha256: String,
}

/// One claim with what came of it
#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub(super) enum Entry {
    Certified(Certified),
    Refuted(Refuted),
    Unsupported(Unsupported),
}

/// A claim that holds. Each kind has the witness that it needs, so none can come without
#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "claim", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Certified {
    Clearance {
        first: String,
        second: String,
        second_moved_mm: [f64; 3],
        min_gap_mm: f64,
        separation: Separation,
    },
    NoOverlap {
        first: String,
        second: String,
        max_depth_mm: f64,
        freed_by_mm: f64,
        separation: Separation,
    },
    Contact {
        first: String,
        second: String,
        max_gap_mm: f64,
        max_depth_mm: f64,
        freed_by_mm: f64,
        separation: Separation,
        touch: Touch,
    },
}

/// A claim that does not hold
#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "claim", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Refuted {
    Clearance {
        first: String,
        second: String,
        second_moved_mm: [f64; 3],
        min_gap_mm: f64,
        witness: Closer,
    },
    NoOverlap {
        first: String,
        second: String,
        max_depth_mm: f64,
        witness: Ball,
    },
    Contact {
        first: String,
        second: String,
        max_gap_mm: f64,
        max_depth_mm: f64,
        witness: NoContact,
    },
}

/// Something that nothing is claimed about
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Unsupported {
    /// The question in words
    pub(super) about: String,
    pub(super) parts: Vec<String>,
    pub(super) reason: String,
    pub(super) text: String,
}

/// Why two parts are closer than they should be
#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Closer {
    /// Two places of their surfaces
    Near { touch: Touch },
    /// Material that both have
    Shared { ball: Ball },
}

/// Why two parts do not just touch
#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum NoContact {
    /// They are farther apart
    Apart { separation: Separation },
    /// They are deeper in each other
    Shared { ball: Ball },
}

/// How the second part comes away from the first one along a straight way
#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Separation {
    /// One plane is between them, and the way is its normal
    Plane { normal: [f64; 3], offset_mm: f64 },
    /// Many planes, each between some triangles of one and some of the other
    Pieces {
        way: [f64; 3],
        /// The numbers of all triangles of the first part, each once
        first_order: Vec<usize>,
        second_order: Vec<usize>,
        steps: Vec<Step>,
    },
}

/// What to do with the topmost cell of a stack. A cell is a run of each order, and the first one is
/// all of both
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Step {
    /// Cut the run of the first part before this place in its order. The front comes next
    SplitFirst(usize),
    SplitSecond(usize),
    /// This plane is between the two runs
    Plane {
        normal: [f64; 3],
        offset_mm: f64,
    },
}

/// A place on each of two parts
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Touch {
    pub(super) first: OnTriangle,
    pub(super) second: OnTriangle,
}

/// The mean of the corners of a triangle with these weights
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct OnTriangle {
    pub(super) triangle: usize,
    pub(super) weights: [f64; 3],
}

/// A ball that is all inside of both parts
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Ball {
    pub(super) center_mm: [f64; 3],
    pub(super) radius_mm: f64,
}
