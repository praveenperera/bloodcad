//! Rounds and chamfers on edges, and faces that go away again

use bloodcad::{
    Across, Angle, Edge, Edges, Face, Faces, Length, Quantity, RadiusAt, Result, RoundRoom, Solid,
};

use super::{Describe, EdgeFinder, FaceFinder};
use crate::host::{List, Opaque, Registry};

/// The edges that a step works on: those that were found already, or a description of them
#[derive(Clone)]
pub enum EdgeChoice {
    /// They come from the solid itself
    Found(Edges),
    /// The step looks for them, and refuses a description that no edge fits
    Described(EdgeFinder),
}

/// The faces that a step works on: those that were found already, or a description of them
#[derive(Clone)]
pub enum FaceChoice {
    /// They come from the solid itself
    Found(Faces),
    /// The step looks for them, and refuses a description that no face fits
    Described(FaceFinder),
}

/// Edges with the radius of their round
#[derive(Clone)]
pub struct EdgeRound(EdgeChoice, Length);

impl EdgeChoice {
    fn on(self, solid: &Solid) -> Result<Edges> {
        match self {
            Self::Found(edges) => Ok(edges),
            Self::Described(finder) => solid.find_edges(&finder.finder),
        }
    }
}

impl FaceChoice {
    /// The faces themselves
    pub fn on(self, solid: &Solid) -> Result<Faces> {
        match self {
            Self::Found(faces) => Ok(faces),
            Self::Described(finder) => solid.find_faces(&finder.finder),
        }
    }
}

impl Describe for EdgeChoice {
    fn describe(&self) -> String {
        match self {
            Self::Found(edges) => edges.describe(),
            Self::Described(finder) => finder.describe(),
        }
    }
}

impl Describe for FaceChoice {
    fn describe(&self) -> String {
        match self {
            Self::Found(faces) => faces.describe(),
            Self::Described(finder) => finder.describe(),
        }
    }
}

impl Describe for EdgeRound {
    fn describe(&self) -> String {
        let Self(edges, radius) = self;
        format!(
            "EdgeRound({}, radius: {})",
            edges.describe(),
            Quantity::from(*radius)
        )
    }
}

impl Describe for RadiusAt {
    fn describe(&self) -> String {
        format!("RadiusAt({}, {})", self.part, Quantity::from(self.radius))
    }
}

impl Describe for Across {
    fn describe(&self) -> String {
        match self {
            Self::Far(far) => format!("Far({})", Quantity::from(*far)),
            Self::Angle(angle) => format!("Angle({})", Quantity::from(*angle)),
        }
    }
}

impl Opaque for Across {}
impl Opaque for EdgeChoice {}
impl Opaque for FaceChoice {}
impl Opaque for EdgeRound {}
impl Opaque for RadiusAt {}

pub(super) fn register(all: &mut Registry) {
    all.widening(EdgeChoice::Found);
    all.widening(EdgeChoice::Described);
    all.widening(|edge: Edge| EdgeChoice::Found(Edges::from(&edge)));
    all.widening(FaceChoice::Found);
    all.widening(FaceChoice::Described);
    all.widening(|face: Face| FaceChoice::Found(Faces::from(&face)));
    all.open::<RoundRoom>();
    rounds(all);
    chamfers(all);
    all.function(
        "without_faces",
        "takes away holes, pockets, bosses, rounds and chamfers, when all of their faces are chosen. The faces around them grow until they meet, as in `part.without_faces(hole.faces())?`",
        ["solid", "faces"],
        |solid: Solid, faces: FaceChoice| {
            let faces = faces.on(&solid)?;
            solid.without_faces(&faces)
        },
    );
}

fn rounds(all: &mut Registry) {
    all.function(
        "fillet",
        "rounds edges as a ball would that rolls along both faces, as in `part.fillet(edges().along(Z), radius: 5mm)?`. Outward edges lose material and inward ones gain some. An edge that goes on smoothly is one edge. Choose all edges that meet at a corner in one step",
        ["solid", "edges", "radius"],
        |solid: Solid, edges: EdgeChoice, radius: Length| {
            let edges = edges.on(&solid)?;
            solid.fillet(&edges, radius)
        },
    );
    all.function(
        "fillet_each",
        "rounds edges with radii of their own, all at once, as in `part.fillet_each([round_of(a, radius: 1mm), round_of(b, radius: 2mm)])?`",
        ["solid", "rounds"],
        |solid: Solid, rounds: List<EdgeRound>| {
            let rounds = rounds.0.into_iter();
            let rounds = rounds.map(|EdgeRound(edges, radius)| Ok((edges.on(&solid)?, radius)));
            solid.fillet_each(&rounds.collect::<Result<Vec<_>>>()?)
        },
    );
    all.function(
        "round_of",
        "edges with their radius, for `fillet_each`",
        ["edges", "radius"],
        EdgeRound,
    );
    all.function(
        "fillet_varying",
        "rounds edges with a radius that changes evenly along each of them, as in `part.fillet_varying(edge, stops: [radius_at(0, 1mm), radius_at(1, 3mm)])?`. The edge needs two ends",
        ["solid", "edges", "stops"],
        |solid: Solid, edges: EdgeChoice, stops: List<RadiusAt>| {
            let edges = edges.on(&solid)?;
            solid.fillet_varying(&edges, &stops.0)
        },
    );
    all.function(
        "radius_at",
        "the radius of a round at a part of the way along the edge, from 0 to 1. It counts towards greater x, or towards greater y or z where both ends are level",
        ["part", "radius"],
        |part: f64, radius: Length| RadiusAt { part, radius },
    );
    all.function(
        "fillet_room",
        "whether a round of this radius has room on some edges, and the largest one that works if not. It tries many, so it takes about ten times as long as the round",
        ["solid", "edges", "most"],
        |solid: Solid, edges: EdgeChoice, most: Length| {
            let edges = edges.on(&solid)?;
            solid.fillet_room(&edges, most)
        },
    );
}

fn chamfers(all: &mut Registry) {
    all.function(
        "chamfer",
        "cuts edges flat, equally far along both faces, as in `part.chamfer(edges().round().with_radius(6mm), size: 1mm)?`",
        ["solid", "edges", "size"],
        |solid: Solid, edges: EdgeChoice, size: Length| {
            let edges = edges.on(&solid)?;
            solid.chamfer(&edges, size)
        },
    );
    all.function(
        "chamfer_from",
        "cuts edges flat with a size of its own on each side: `on` along the faces that you give, and `across` on the other side, as in `part.chamfer_from(rim, faces: top, on: 1mm, across: .Angle(60deg))?`",
        ["solid", "edges", "!faces", "!on", "!across"],
        |solid: Solid, edges: EdgeChoice, faces: FaceChoice, on: Length, across: Across| {
            let (edges, faces) = (edges.on(&solid)?, faces.on(&solid)?);
            solid.chamfer_from(&edges, &faces, on, across)
        },
    );
    all.case::<Across, _, _>(
        "Far",
        "so far along the other face",
        ["far"],
        |far: Length| Across::Far(far),
    );
    all.case::<Across, _, _>(
        "Angle",
        "as far as this angle between the first face and the chamfer takes it",
        ["angle"],
        |angle: Angle| Across::Angle(angle),
    );
}
