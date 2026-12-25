//! The triangles of a body, put together into flat faces

use feruscad_kernel::{Color, Id, PointId, Side, Table, Triangle};

use super::mesh::FlatMesh;
use super::{APART, FLAT, Flat};

/// Triangles in a piece of a face with too many corners. It has about as many corners
const PIECE: usize = 250;

/// How far a triangle may join its neighbors. A face that cannot be written as it is goes one down
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::step) enum Join {
    /// Into one face with all that lie in its plane
    Face,
    /// Into a piece of that face with a plain outline and no holes
    Piece,
    /// Not at all
    Alone,
    /// Into one face with the others of a round surface, whose number this is
    Round(Patch),
}

impl Join {
    pub(in crate::step) fn weaker(self) -> Self {
        match self {
            Self::Face => Self::Piece,
            Self::Round(_) => Self::Face,
            Self::Piece | Self::Alone => Self::Alone,
        }
    }
}

/// The number of a connected piece of a round surface with one color
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::step) struct Patch(u32);

impl Id for Patch {
    fn new(row: usize) -> Self {
        Self(u32::try_from(row).expect("a body has no more pieces than triangles"))
    }

    fn row(self) -> usize {
        self.0 as usize
    }
}

/// The number of a face made of triangles
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(in crate::step) struct Group(u32);

impl Id for Group {
    fn new(row: usize) -> Self {
        Self(u32::try_from(row).expect("a body has no more faces than triangles"))
    }

    fn row(self) -> usize {
        self.0 as usize
    }
}

/// Which face each triangle is part of
pub(in crate::step) struct Groups {
    pub(in crate::step) of: Table<Triangle, Group>,
    /// The plane and the color of each face
    planes: Table<Group, (Flat, Option<Color>)>,
    /// The triangles face by face. Those of a face end where the next one starts
    order: Vec<Triangle>,
    starts: Table<Group, usize>,
}

impl Groups {
    pub(in crate::step) fn len(&self) -> usize {
        self.planes.len()
    }

    pub(in crate::step) fn all(&self) -> impl Iterator<Item = Group> + use<> {
        self.planes.ids()
    }

    pub(in crate::step) fn plane(&self, group: Group) -> Flat {
        self.planes[group].0
    }

    pub(in crate::step) fn color(&self, group: Group) -> Option<Color> {
        self.planes[group].1
    }

    /// The triangles of a face
    pub(in crate::step) fn members(&self, group: Group) -> &[Triangle] {
        let next = self.starts.as_slice().get(group.row() + 1);
        &self.order[self.starts[group]..next.copied().unwrap_or(self.order.len())]
    }

    /// The area of each face, as seen along its plane
    pub(in crate::step) fn areas(&self, mesh: &FlatMesh) -> Table<Group, f64> {
        let mut areas = Table::filled(self.len(), 0.0);
        for (t, &group) in self.of.numbered() {
            areas[group] += mesh.normal(t).dot(self.plane(group).outward) / 2.0;
        }
        areas
    }
}

/// The faces while they grow
struct Growing {
    of: Table<Triangle, Option<Group>>,
    /// The last face that has a point
    last: Table<PointId, Option<Group>>,
}

impl Growing {
    fn take(&mut self, mesh: &FlatMesh, t: Triangle, group: Group) {
        self.of[t] = Some(group);
        for h in t.sides() {
            self.last[mesh.from(h)] = Some(group);
        }
    }

    /// Whether the triangle of `h`, which touches a piece along that side, also touches it at the
    /// corner across but not along a side there. The piece would get a hole or meet itself at that
    /// corner
    fn closes_ring(&self, mesh: &FlatMesh, h: Side, group: Group) -> bool {
        let (a, b) = (h.after(), h.after().after());
        let is_own = |found: Option<Group>| found == Some(group);
        is_own(self.last[mesh.from(b)])
            && !is_own(self.of[mesh.across(a)])
            && !is_own(self.of[mesh.across(b)])
    }
}

impl FlatMesh {
    /// Puts triangles that touch, lie in one plane and have one color into one face, as far as
    /// `join` lets them
    ///
    /// A triangle too thin to be a face goes to a neighbor all the same, as its corners lie along
    /// the side of that one
    pub(in crate::step) fn grouped(&self, join: &Table<Triangle, Join>) -> Groups {
        let thin: Table<Triangle, bool> =
            self.triangles().map(|t| self.height(t) < APART).collect();
        let size = |t: Triangle| if thin[t] { 0.0 } else { self.normal(t).len() };
        let is_round = |t: Triangle| matches!(join[t], Join::Round(_));
        // the largest triangle knows its plane best, and the thin ones find a face before their own
        // turn comes
        let mut seeds: Vec<(f64, Triangle)> = self.triangles().map(|t| (size(t), t)).collect();
        seeds.sort_unstable_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        let mut grown = Growing {
            of: Table::filled(self.count(), None),
            last: Table::filled(self.points.len(), None),
        };
        let mut planes: Table<Group, (Flat, Option<Color>)> = Table::new();
        let mut order: Vec<Triangle> = Vec::with_capacity(self.count());
        let mut starts: Table<Group, usize> = Table::new();
        for (_, first) in seeds {
            if grown.of[first].is_some() {
                continue;
            }
            let plane = self.plane_of(first);
            let group = planes.push((plane, self.colors[first]));
            let start = order.len();
            starts.push(start);
            order.push(first);
            grown.take(self, first, group);
            let mut at = start;
            while let Some(&t) = order.get(at) {
                at += 1;
                for h in t.sides() {
                    let other = self.across(h);
                    if is_round(first) || is_round(other) {
                        if grown.of[other].is_none() && join[other] == join[first] {
                            order.push(other);
                            grown.take(self, other, group);
                        }
                        continue;
                    }
                    let is_free = grown.of[other].is_none()
                        && self.colors[other] == self.colors[first]
                        && self.leaves(other, plane) <= FLAT;
                    let fits = || {
                        join[first] != Join::Alone
                            && join[other] == join[first]
                            && self.normal(other).dot(plane.outward) > 0.0
                            && (join[first] != Join::Piece
                                || order.len() - start < PIECE
                                    && !grown.closes_ring(self, self.pair[h], group))
                    };
                    if is_free && (thin[other] || fits()) {
                        order.push(other);
                        grown.take(self, other, group);
                    }
                }
            }
        }
        // every triangle was a seed, so each has a face
        let of = grown.of.map(|group| group.unwrap_or(Group(0)));
        Groups {
            of,
            planes,
            order,
            starts,
        }
    }

    /// The plane of a triangle. The exact plane of its face keeps parallel faces exactly parallel
    fn plane_of(&self, t: Triangle) -> Flat {
        let [through, ..] = self.triangle(t);
        let outward = self.normal(t).unit();
        let is_same = |known: &Flat| {
            known.outward.dot(outward) > 0.9 && self.leaves(t, *known) <= FLAT / 10.0
        };
        self.known[t]
            .filter(is_same)
            .unwrap_or(Flat { through, outward })
    }
}
