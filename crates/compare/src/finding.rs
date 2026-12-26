//! What was compared, and what came out

use feruscad_check::Point;
use serde::ser::SerializeStruct;
use serde::{Serialize, Serializer};

use crate::asked::{Asked, Limit, Sameness};

/// A property that both sides have
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum What {
    /// Whether it is there at all
    There,
    /// Whether the files can be read
    Readable,
    /// Whether the judge finds nothing wrong with the surface
    Sound,
    /// How many triangles it has
    Triangles,
    /// Separate solids
    Solids,
    /// Sealed hollows
    Hollows,
    /// Holes that go through
    Tunnels,
    /// The largest distance from the first surface to the second one
    SurfaceThere,
    /// The largest distance from the second surface to the first one
    SurfaceBack,
    /// The box around it
    Bounds,
    /// The middle of the volume
    Center,
    /// The volume in mm3
    Volume,
    /// The area in mm2
    Area,
    /// Where it lies on the plate
    Pose,
    /// A setting, by its name
    Setting,
    /// Whether it is material or support
    Kind,
    /// The material with its color
    Material,
    /// The area that is painted with a filament
    Painted,
    /// The area with a material of its own
    Colored,
    /// The parts of a plate
    OnPlate,
    /// Faces by the kind of their surface
    Faces,
    /// Faces by their color
    Colors,
    /// The unit of the lengths
    LengthUnit,
    /// The bytes of the file
    Bytes,
    /// Whether a case is built or refused
    Outcome,
    /// The words with which it is refused
    Reason,
    /// A measure that both programs give by name
    Value,
    /// A list of facts about the finished files
    Facts,
}

impl What {
    /// Its name in the text
    pub fn name(self) -> &'static str {
        match self {
            Self::There => "there",
            Self::Readable => "readable",
            Self::Sound => "sound",
            Self::Triangles => "triangles",
            Self::Solids => "solids",
            Self::Hollows => "hollows",
            Self::Tunnels => "tunnels",
            Self::SurfaceThere => "surface there",
            Self::SurfaceBack => "surface back",
            Self::Bounds => "bounds",
            Self::Center => "center",
            Self::Volume => "volume",
            Self::Area => "area",
            Self::Pose => "pose",
            Self::Setting => "setting",
            Self::Kind => "kind",
            Self::Material => "material",
            Self::Painted => "painted",
            Self::Colored => "colored",
            Self::OnPlate => "on the plate",
            Self::Faces => "faces",
            Self::Colors => "colors",
            Self::LengthUnit => "length unit",
            Self::Bytes => "bytes",
            Self::Outcome => "outcome",
            Self::Reason => "reason",
            Self::Value => "value",
            Self::Facts => "facts",
        }
    }
}

/// What a side has
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Value {
    /// Nothing, as it is not there
    Missing,
    /// So many
    Count(u64),
    /// A measure
    Number(f64),
    /// Words
    Text(String),
    /// A place
    Place(Point),
    /// The lowest and the highest corner of a box
    Box([Point; 2]),
}

/// What a difference is measured in
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Unit {
    /// Millimeters
    #[serde(rename = "mm")]
    Millimeters,
    /// Percent of the first side
    #[serde(rename = "%")]
    Percent,
    /// Degrees
    #[serde(rename = "degrees")]
    Degrees,
}

/// A difference that has a size
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Apart {
    /// How large it is, which is infinite beside a first side of nothing
    pub by: f64,
    /// What it is proven not to be above, where it was not found exactly
    pub at_most: Option<f64>,
    /// In which unit
    pub unit: Unit,
    /// Where it is, if it has a place
    pub at: Option<Point>,
    /// At how many places it was measured, if it is the largest of many
    pub places: Option<u64>,
}

impl Apart {
    pub(crate) fn millimeters(by: f64) -> Self {
        Self {
            by,
            at_most: None,
            unit: Unit::Millimeters,
            at: None,
            places: None,
        }
    }
}

/// The verdict on one property
#[derive(Clone, Debug, PartialEq)]
pub enum Held {
    /// It was judged, and it is the same or close enough
    Holds,
    /// It was judged, and it is not
    Fails,
    /// It should be judged and cannot be, for this reason. It counts like a failure
    Undecided(String),
    /// Only the second side has it, as the first one refuses to make it. A refusal is no proof that it cannot be made, so
    /// this is no difference, and no agreement either: something else has to prove the second side
    Unproven,
    /// The caller said that it does not matter, or it needs files that are not there
    NotJudged,
    /// It is only told, as nobody can ask for it to be the same
    Told,
}

impl Held {
    /// Its name in the output
    pub fn name(&self) -> &'static str {
        match self {
            Self::Holds => "holds",
            Self::Fails => "fails",
            Self::Undecided(_) => "undecided",
            Self::Unproven => "unproven",
            Self::NotJudged => "not judged",
            Self::Told => "told",
        }
    }
}

/// One property of both sides and the verdict on it
#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    /// What was compared
    pub what: What,
    /// Which one of several, such as the name of a setting
    pub key: Option<String>,
    /// What the first and the second side have. Nothing for a distance, which belongs to both
    pub sides: Option<[Value; 2]>,
    /// The size of the difference, if it has one
    pub apart: Option<Apart>,
    /// The limit it was judged by, if it has one
    pub limit: Option<f64>,
    /// The verdict
    pub held: Held,
}

impl Finding {
    /// Two values that are the same or not
    pub(crate) fn same(what: What, first: Value, second: Value, asked: Sameness) -> Self {
        let held = match asked {
            Sameness::Any => Held::NotJudged,
            Sameness::Same if first == second => Held::Holds,
            Sameness::Same => Held::Fails,
        };
        Self {
            what,
            key: None,
            sides: Some([first, second]),
            apart: None,
            limit: None,
            held,
        }
    }

    /// Two values with a measured difference
    pub(crate) fn near(what: What, sides: Option<[Value; 2]>, apart: Apart, limit: Limit) -> Self {
        let (held, limit) = match limit {
            Limit::Any => (Held::NotJudged, None),
            // a difference that is no number is not below any limit
            Limit::Most(most) if apart.at_most.unwrap_or(apart.by) <= most => {
                (Held::Holds, Some(most))
            }
            Limit::Most(most) if apart.by <= most => {
                let why = "the limit is between what was measured and what is proven, so it takes a \
                           finer precision";
                (Held::Undecided(why.to_owned()), Some(most))
            }
            Limit::Most(most) => (Held::Fails, Some(most)),
        };
        Self {
            what,
            key: None,
            sides,
            apart: Some(apart),
            limit,
            held,
        }
    }

    /// Two values whose difference says nothing
    pub(crate) fn undecided(
        what: What,
        sides: Option<[Value; 2]>,
        why: String,
        limit: Limit,
    ) -> Self {
        let (held, limit) = match limit {
            Limit::Any => (Held::NotJudged, None),
            Limit::Most(most) => (Held::Undecided(why), Some(most)),
        };
        Self {
            what,
            key: None,
            sides,
            apart: None,
            limit,
            held,
        }
    }

    /// Two values of which something else than their being the same decides
    pub(crate) fn settled(what: What, first: Value, second: Value, holds: bool) -> Self {
        Self {
            held: if holds { Held::Holds } else { Held::Fails },
            ..Self::same(what, first, second, Sameness::Same)
        }
    }

    /// Something that only the second side made, where the first one refused
    pub(crate) fn unproven(what: What, first: Value, second: Value) -> Self {
        Self {
            held: Held::Unproven,
            ..Self::same(what, first, second, Sameness::Any)
        }
    }

    pub(crate) fn told(what: What, first: Value, second: Value) -> Self {
        Self {
            held: Held::Told,
            ..Self::same(what, first, second, Sameness::Any)
        }
    }

    pub(crate) fn with_key(self, key: impl Into<String>) -> Self {
        Self {
            key: Some(key.into()),
            ..self
        }
    }
}

impl Serialize for Finding {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        let mut out = to.serialize_struct("Finding", 12)?;
        out.serialize_field("what", &self.what)?;
        out.serialize_field("key", &self.key)?;
        out.serialize_field("first", &self.sides.as_ref().map(|s| &s[0]))?;
        out.serialize_field("second", &self.sides.as_ref().map(|s| &s[1]))?;
        out.serialize_field("apart", &self.apart.map(|a| a.by))?;
        out.serialize_field("at_most", &self.apart.and_then(|a| a.at_most))?;
        out.serialize_field("unit", &self.apart.map(|a| a.unit))?;
        out.serialize_field("at", &self.apart.and_then(|a| a.at))?;
        out.serialize_field("places", &self.apart.and_then(|a| a.places))?;
        out.serialize_field("limit", &self.limit)?;
        out.serialize_field("verdict", self.held.name())?;
        let why = match &self.held {
            Held::Undecided(why) => Some(why),
            _ => None,
        };
        out.serialize_field("why", &why)?;
        out.end()
    }
}

/// What a group of findings is about
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Subject {
    /// The parts of both sides as a whole
    Parts,
    /// A body of a part at its place in the finished object
    Body {
        /// The part
        part: String,
        /// The body, which has the name of the part when there is only one
        body: String,
    },
    /// A 3MF file as a whole
    Project {
        /// The file
        file: String,
    },
    /// A part on the plates of a 3MF file
    Item {
        /// The file
        file: String,
        /// The part
        part: String,
    },
    /// A body of such a part
    ItemBody {
        /// The file
        file: String,
        /// The part
        part: String,
        /// The body
        body: String,
    },
    /// A STEP file as a whole
    Step {
        /// The file
        file: String,
    },
    /// A solid of a STEP file
    StepSolid {
        /// The file
        file: String,
        /// The solid
        solid: String,
    },
    /// All files of both folders
    Files,
    /// A case with frozen results as a whole
    Case,
}

/// All findings about one thing
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Group {
    /// What they are about
    pub about: Subject,
    /// The findings
    pub findings: Vec<Finding>,
}

/// What came out of all of it
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "is", rename_all = "kebab-case")]
pub enum Verdict {
    /// Everything that was judged holds
    Agree {
        /// How many findings hold, at least one
        holds: usize,
        /// How many were not judged
        not_judged: usize,
    },
    /// Something does not hold, or could not be decided
    Differ {
        /// How many findings hold
        holds: usize,
        /// How many do not
        fails: usize,
        /// How many could not be decided
        undecided: usize,
        /// How many need another proof
        unproven: usize,
        /// How many were not judged
        not_judged: usize,
    },
    /// Nothing is wrong, but the second side made something that the first one refuses, which needs another proof
    Unproven {
        /// How many findings hold
        holds: usize,
        /// How many need another proof, at least one
        unproven: usize,
        /// How many were not judged
        not_judged: usize,
    },
    /// Nothing was judged, so there is nothing to agree about
    NothingToCompare,
}

impl Verdict {
    /// What findings mean together
    pub(crate) fn of<'a>(findings: impl Iterator<Item = &'a Finding>) -> Self {
        let (mut holds, mut fails, mut undecided) = (0, 0, 0);
        let (mut unproven, mut not_judged) = (0, 0);
        for f in findings {
            match f.held {
                Held::Holds => holds += 1,
                Held::Fails => fails += 1,
                Held::Undecided(_) => undecided += 1,
                Held::Unproven => unproven += 1,
                Held::NotJudged => not_judged += 1,
                Held::Told => {}
            }
        }
        match (holds, fails + undecided, unproven) {
            (0, 0, 0) => Self::NothingToCompare,
            (_, 0, 0) => Self::Agree { holds, not_judged },
            (_, 0, _) => Self::Unproven {
                holds,
                unproven,
                not_judged,
            },
            _ => Self::Differ {
                holds,
                fails,
                undecided,
                unproven,
                not_judged,
            },
        }
    }
}

/// All findings about two files or folders
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Comparison {
    /// What was asked for
    pub asked: Asked,
    /// The findings, in the order of the first side
    pub groups: Vec<Group>,
}

impl Comparison {
    /// Every finding of all groups
    pub fn findings(&self) -> impl Iterator<Item = &Finding> {
        self.groups.iter().flat_map(|g| &g.findings)
    }

    /// What came out of all of it
    pub fn verdict(&self) -> Verdict {
        // files that are the same are no parts that are the same
        if self.groups.iter().all(|g| g.about == Subject::Files) {
            return Verdict::NothingToCompare;
        }
        Verdict::of(self.findings())
    }
}
