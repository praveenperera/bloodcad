//! The holes, bosses, slots, pockets, rounded edges and the like of a solid
//!
//! This is the one finder of them, for parts that were built and for parts from a file. It goes by
//! the surfaces of the faces and by how these meet, never by how the part was made

mod again;
mod cones;
mod edit;
mod find;
mod holes;
mod kinds;
mod passage;
mod pockets;
mod remove;
mod rims;
mod rolled;
mod rounds;
mod rows;
mod slots;
mod strips;
mod unround;
mod walls;

use std::fmt;

use crate::chosen::{ChosenFaces, FacesFrom, sorted_once};
use crate::ids::{Id, Table, Triangle, id};
use crate::order::by_key;
use crate::plane::{Axis, Direction};
use crate::topology::{FaceId, Grouping, Topology};
use crate::vector::V3;

use kinds::{Spot, Way};
use passage::Inside;
use rims::Rims;
use rows::Rows;

pub use edit::{EdgeFinish, EditError};
pub use find::{FeatureFinder, FeatureRule, FeatureShape, Features};
pub use kinds::{FeatureKind, HoleEnd, OutlineShape};
pub use rows::{RoundRow, RoundStep, RowEnd, RowLong, ShaftFlat};

/// More than half of a circle is a hole or a boss, and less is a rounded edge or an arc
const WHOLE: f64 = 200.0;

/// Two walls follow each other on one axis when they are this close, in mm
const NEAR: f64 = 1e-3;

id! {
    /// A feature while the search is on, before the list has its order
    FindId
}

/// A hole, boss, rounded edge or the like, as [`Topology::features`] found it
#[derive(Clone, Debug)]
pub struct Feature {
    of: Grouping,
    number: usize,
    kind: FeatureKind,
    at: V3,
    axis: Option<Direction>,
    faces: Vec<FaceId>,
    triangles: Vec<Triangle>,
    row: Option<RoundRow>,
}

impl Feature {
    /// The place in the list, from 1
    ///
    /// The same solid gives the same numbers. After a change to the part they can be others, so
    /// choose anew by place and size
    pub fn number(&self) -> usize {
        self.number
    }

    /// What it is, with its sizes
    pub fn kind(&self) -> FeatureKind {
        self.kind
    }

    /// The middle of the mouth of a hole or pocket, the middle of the foot of a boss or post, the
    /// center of a ball, or a point on a round or chamfer
    pub fn at(&self) -> V3 {
        self.at
    }

    /// The way that a drill goes into a hole, up a boss, or along a straight round. A ball or a
    /// chain of rounds has none
    pub fn axis(&self) -> Option<Direction> {
        self.axis
    }

    /// Its faces, for the operations that take a choice of them: the walls with a flat floor or
    /// top, but not the rounds beside them, which are features of their own
    pub fn faces(&self) -> ChosenFaces {
        let from = FacesFrom::Feature {
            hollow: self.kind.is_hollow(),
        };
        ChosenFaces::new(self.of.solid(), self.triangles.clone(), from)
            .expect("a feature has a face")
    }

    /// The triangles of its faces, in order
    pub fn triangles(&self) -> &[Triangle] {
        &self.triangles
    }

    /// The numbers of its faces in the topology it came from
    pub fn face_ids(&self) -> &[FaceId] {
        &self.faces
    }

    /// The hole or shaft that the feature is a step of. Chamfers and posts have none, and rounds
    /// and pockets only when half of a circle is in them
    pub fn row(&self) -> Option<&RoundRow> {
        self.row.as_ref()
    }

    /// Whether two values are the same feature of equal solids that fall into the same faces
    pub fn is_same(&self, other: &Self) -> bool {
        self.of == other.of && self.number == other.number
    }

    pub(crate) fn grouping(&self) -> Grouping {
        self.of
    }
}

/// The feature in one line, such as `hole, 4.2 mm, through, 12 mm long, at (10, 5, 12) along -z`
impl fmt::Display for Feature {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}, at {}", self.kind, Spot(self.at))?;
        match self.axis {
            Some(axis) => write!(f, " along {}", Way(axis)),
            None => Ok(()),
        }
    }
}

/// A feature before it has a number, with the faces that it takes
struct Find {
    kind: FeatureKind,
    at: V3,
    axis: Option<Direction>,
    /// At least one
    faces: Vec<FaceId>,
}

/// The search for features: what was found, and which find owns a face
struct Search<'t, 's> {
    rims: Rims<'t, 's>,
    owner: Table<FaceId, Option<FindId>>,
    finds: Table<FindId, Find>,
    inside: Inside,
}

impl<'s> Topology<'s> {
    /// The holes, bosses, slots, pockets, rounded edges and the like of the solid, with a number
    /// each
    ///
    /// This is how to see what a part consists of. Each tells itself in a line. The numbers go by
    /// kind in the order of [`FeatureKind`], then by size, then by place
    ///
    /// A flat face alone is no feature. Neither is a curved face whose surface nobody knows: look
    /// for `Free` in [`Topology::faces`]. Two holes on one line with a gap between them are two
    pub fn features(&self) -> Features<'_, 's> {
        let mut s = Search::new(self);
        let walls = self.round_walls();
        // narrow kinds come before wide ones, since a face goes to the first that takes it
        s.add_holes(&walls);
        s.add_slots();
        s.add_bosses(&walls);
        s.add_rounds();
        s.add_chamfers();
        s.add_cones();
        s.add_pockets();
        s.add_arcs(&walls);
        s.add_rest();
        s.add_floors();
        let rows = s.rows(&walls);
        let (all, rows) = self.numbered(s.finds.into_vec(), rows);
        Features { t: self, all, rows }
    }

    /// Puts the finds in order and tells each its row. Gives all rows too
    fn numbered(&self, mut finds: Vec<Find>, rows: Rows) -> (Vec<Feature>, Vec<RoundRow>) {
        let Rows { mut all, homes } = rows;
        finds.sort_by(|a, b| FeatureKind::order((a.kind, a.at), (b.kind, b.at)));
        let home_of = |x: &Find| match x.kind {
            FeatureKind::Chamfer { .. } => None,
            _ => x.faces.iter().find_map(|&f| homes[f]),
        };
        let row_of: Vec<_> = finds.iter().map(home_of).collect();
        for (i, x) in finds.iter().enumerate() {
            // a pocket can have more than one round side
            let own = match x.kind {
                FeatureKind::Pocket { .. } => {
                    sorted_once(x.faces.iter().filter_map(|&f| homes[f]).collect())
                }
                _ => row_of[i].into_iter().collect(),
            };
            for k in own {
                all[k].features.push(i + 1);
            }
        }
        for r in all.iter_mut() {
            // the places of two features can be one point, where a cone goes on from a pin
            let line = Axis {
                through: r.at,
                direction: r.axis,
            };
            let middle = |i: usize| {
                let reach = self.reach_along(&finds[i - 1].faces, line);
                reach.low + reach.high
            };
            let mut along: Vec<(f64, usize)> = r.features.iter().map(|&i| (middle(i), i)).collect();
            along.sort_by(by_key);
            r.features = along.into_iter().map(|(_, i)| i).collect();
        }
        let feature = |(i, x): (usize, Find)| {
            let faces = x.faces.iter();
            let triangles = faces.flat_map(|&f| self.faces()[f].triangles()).copied();
            Feature {
                of: self.grouping(),
                number: i + 1,
                kind: x.kind,
                at: x.at,
                axis: x.axis,
                triangles: sorted_once(triangles.collect()),
                row: row_of[i].map(|k| all[k].clone()),
                faces: x.faces,
            }
        };
        let features = finds.into_iter().enumerate().map(feature).collect();
        (features, all.into_vec())
    }
}

impl<'t, 's> Search<'t, 's> {
    fn new(t: &'t Topology<'s>) -> Self {
        Self {
            rims: Rims::new(t),
            owner: Table::filled(t.faces().len(), None),
            finds: Table::new(),
            inside: Inside::default(),
        }
    }

    fn t(&self) -> &'t Topology<'s> {
        self.rims.t
    }

    fn is_free(&self, f: FaceId) -> bool {
        self.owner[f].is_none()
    }

    /// The kind of the find that took a face
    fn kind_at(&self, f: FaceId) -> Option<FeatureKind> {
        self.owner[f].map(|k| self.finds[k].kind)
    }

    fn add(&mut self, find: Find) {
        let id = FindId::new(self.finds.len());
        for &f in &find.faces {
            self.owner[f].get_or_insert(id);
        }
        self.finds.push(find);
    }

    /// Whether a face rounds an edge or cuts it off
    fn is_softened(&self, f: FaceId) -> bool {
        matches!(
            self.kind_at(f),
            Some(FeatureKind::Round { .. } | FeatureKind::Chamfer { .. })
        )
    }

    /// Whether a face is a wall of a hole, slot, boss, pocket or post that was found before
    fn is_opening(&self, f: FaceId) -> bool {
        self.kind_at(f).is_some_and(FeatureKind::is_opening)
    }
}
