//! Names of faces, and what is left of them after an edit

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use super::{FaceNumber, root_of};
use crate::ids::{Id, Table, Triangle, id};
use crate::solid::Solid;
use crate::surface::Surface;
use crate::tolerance::SPECK;
use crate::vector::V3;

/// Which faces of a feature a name stands for
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum FacePart {
    /// Every face, or in a row a face that has no part
    All,
    Start,
    End,
    /// Wall `n` of an outline with `of` sides
    Side {
        n: usize,
        of: usize,
    },
}

/// Where the face behind a name is now
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum NamePlace {
    /// All triangles with this number
    Whole(FaceNumber),
    /// A part of this face. The line between that part and the rest is gone
    ///
    /// When such a face is split, nothing tells which piece has the part. The rows of a name for
    /// these pieces have the same `group`, a number of one of them, and `area` is what all of them
    /// had together
    Within {
        face: FaceNumber,
        area: f64,
        group: FaceNumber,
    },
    /// A part of this face, unless it was that part that went away when the face lost some of its
    /// area
    Unsure(FaceNumber),
    /// No triangle is left. The number that the face had still tells which surface it was on, unless
    /// all faces were made anew since
    Gone(Option<FaceNumber>),
}

impl NamePlace {
    /// The number where the face is, if it is anywhere
    pub(crate) fn number(self) -> Option<FaceNumber> {
        match self {
            Self::Whole(n) | Self::Unsure(n) | Self::Within { face: n, .. } => Some(n),
            Self::Gone(_) => None,
        }
    }

    /// The place after its last triangle went away
    fn emptied(self) -> Self {
        match self {
            Self::Whole(n) | Self::Unsure(n) | Self::Within { face: n, .. } => Self::Gone(Some(n)),
            Self::Gone(_) => self,
        }
    }

    /// The same place on another piece of the face, with the number of that piece
    pub(crate) fn on(self, n: FaceNumber) -> Self {
        match self {
            Self::Whole(_) => Self::Whole(n),
            Self::Within { area, group, .. } => Self::Within {
                face: n,
                area,
                group,
            },
            Self::Unsure(_) => Self::Unsure(n),
            Self::Gone(_) => self,
        }
    }

    /// The same place in a solid that has `by` other face numbers before its own
    pub(crate) fn behind(self, by: usize) -> Self {
        match self {
            Self::Whole(n) => Self::Whole(n.later(by)),
            Self::Within { face, area, group } => Self::Within {
                face: face.later(by),
                area,
                group: group.later(by),
            },
            Self::Unsure(n) => Self::Unsure(n.later(by)),
            Self::Gone(was) => Self::Gone(was.map(|n| n.later(by))),
        }
    }
}

/// One face with a name. A name has one row for each of its faces
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct NameRow {
    pub(crate) feature: Arc<str>,
    pub(crate) part: FacePart,
    pub(crate) place: NamePlace,
}

/// Tells rows with different names or parts apart
type RowKey<'a> = (FacePart, &'a str);
/// Tells rows of different groups apart
type GroupKey<'a> = (FaceNumber, RowKey<'a>);

impl NameRow {
    pub(crate) fn at(&self, place: NamePlace) -> Self {
        Self {
            place,
            ..self.clone()
        }
    }

    fn key(&self) -> RowKey<'_> {
        (self.part, &self.feature)
    }

    /// The group, if the name covers only a part of the face
    fn group_key(&self) -> Option<GroupKey<'_>> {
        if let NamePlace::Within { group, .. } = self.place {
            Some((group, self.key()))
        } else {
            None
        }
    }

    /// The group and the face, if the name covers only a part of it
    fn part_of(&self) -> Option<(GroupKey<'_>, FaceNumber)> {
        self.group_key().zip(self.place.number())
    }
}

/// The sum of a number of each face over the rows of each group
fn group_sums<'a>(
    rows: &'a [NameRow],
    of_faces: &Table<FaceNumber, f64>,
) -> HashMap<GroupKey<'a>, f64> {
    let mut out = HashMap::new();
    for (key, n) in rows.iter().filter_map(NameRow::part_of) {
        *out.entry(key).or_insert(0.0) += of_faces[n];
    }
    out
}

/// Which of `count` numbers have triangles
pub(crate) fn numbers_in_use(
    of: &Table<Triangle, FaceNumber>,
    count: usize,
) -> Table<FaceNumber, bool> {
    let mut used = Table::filled(count, false);
    for &f in of {
        used[f] = true;
    }
    used
}

/// The rows, with those of vanished faces marked as gone. Many copies of one vanished face leave
/// one row
pub(crate) fn rows_in_use(rows: &[NameRow], used: &Table<FaceNumber, bool>) -> Vec<NameRow> {
    let mut gone = HashSet::new();
    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        if r.place.number().is_some_and(|n| used[n]) {
            out.push(r.clone());
        } else if gone.insert(r.key()) {
            out.push(r.at(r.place.emptied()));
        }
    }
    out
}

/// One face that went into another: the number it had and the one that its triangles have now
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct FaceLink {
    pub(crate) from: FaceNumber,
    pub(crate) to: FaceNumber,
}

/// The area of the triangles with each number of `of`
pub(crate) fn face_areas(
    s: &Solid,
    of: &Table<Triangle, FaceNumber>,
    count: usize,
) -> Table<FaceNumber, f64> {
    let mut out = Table::filled(count, 0.0);
    for (t, &f) in of.numbered() {
        out[f] += s.normal(t).len() / 2.0;
    }
    out
}

id! {
    /// A row of the names that a join makes
    RowId
}

/// The rows after faces became one. `links` has every face with triangles, each pair once, and
/// `areas` those of the new faces
///
/// A name that all faces of a new one had stays whole, also when each had it for another part of
/// the feature. Any other covers only a part from now on. Faces from number `filler` on have no
/// say, as they only fill a gap between the others
pub(crate) fn rows_joined(
    rows: &[NameRow],
    links: &[FaceLink],
    areas: &Table<FaceNumber, f64>,
    filler: usize,
) -> Vec<NameRow> {
    let count = areas.len();
    let counts = |f: FaceNumber| f.row() < filler;
    let mut used = Table::filled(count, false);
    let mut members = Table::filled(count, 0usize);
    let mut targets: Table<FaceNumber, Vec<FaceNumber>> = Table::filled(count, Vec::new());
    for l in links {
        used[l.from] = true;
        targets[l.from].push(l.to);
        if counts(l.from) {
            members[l.to] += 1;
        }
    }
    let rows = rows_in_use(rows, &used);
    // how many of the faces behind each new one have the row, and where the row stands in the
    // result
    let mut places: HashMap<(FaceNumber, RowKey), RowId> = HashMap::new();
    let mut out: Table<RowId, NameRow> = Table::new();
    let mut whole: Table<RowId, usize> = Table::new();
    // rows for pieces that one part of a feature may be on, as a forest over the result
    let mut parent: Table<RowId, RowId> = Table::new();
    let mut groups: HashMap<GroupKey, RowId> = HashMap::new();
    // the features that cover a face behind each new one, and how many of those faces
    let mut seen: HashSet<(FaceLink, &str)> = HashSet::new();
    let mut covered: HashMap<(FaceNumber, &str), usize> = HashMap::new();
    let mut features: Vec<(FaceNumber, &Arc<str>)> = Vec::new();
    for r in &rows {
        let Some(old) = r.place.number() else {
            let at = out.push(r.clone());
            parent.push(at);
            whole.push(0);
            continue;
        };
        let is_whole = matches!(r.place, NamePlace::Whole(_));
        for &to in &targets[old] {
            if is_whole && counts(old) && seen.insert((FaceLink { from: old, to }, &r.feature)) {
                let faces = covered.entry((to, &r.feature)).or_insert(0);
                if *faces == 0 {
                    features.push((to, &r.feature));
                }
                *faces += 1;
            }
            let at = *places.entry((to, r.key())).or_insert_with(|| {
                let at = out.push(r.at(NamePlace::Unsure(to)));
                parent.push(at);
                whole.push(0);
                at
            });
            // one part that is surely there is enough
            if !matches!(r.place, NamePlace::Unsure(_)) {
                out[at].place = NamePlace::Within {
                    face: to,
                    area: areas[to],
                    group: to,
                };
            }
            if let Some(group) = r.group_key() {
                let first = *groups.entry(group).or_insert(at);
                let (low, high) = (root_of(&parent, at), root_of(&parent, first));
                parent[low] = high;
            }
            if is_whole {
                whole[at] += 1;
            }
        }
    }
    let root: Table<RowId, RowId> = parent.ids().map(|i| root_of(&parent, i)).collect();
    let mut has: HashSet<(FaceNumber, Arc<str>)> = HashSet::new();
    let mut covers = Table::filled(out.len(), false);
    let mut total = Table::filled(out.len(), 0.0);
    for i in out.ids() {
        let Some(n) = out[i].place.number() else {
            continue;
        };
        total[root[i]] += areas[n];
        if whole[i] >= members[n] {
            out[i].place = NamePlace::Whole(n);
            covers[root[i]] = true;
            has.insert((n, out[i].feature.clone()));
        }
    }
    for i in out.ids() {
        let NamePlace::Within { face, .. } = out[i].place else {
            continue;
        };
        // the part may be on the piece that the name covers now, and then the others have nothing
        // of it
        out[i].place = if covers[root[i]] {
            NamePlace::Unsure(face)
        } else {
            NamePlace::Within {
                face,
                area: total[root[i]],
                group: out[root[i]].place.number().unwrap_or(face),
            }
        };
    }
    let mut out = out.into_vec();
    for (to, feature) in features {
        if covered[&(to, &**feature)] >= members[to] && !has.contains(&(to, feature.clone())) {
            out.push(NameRow {
                feature: feature.clone(),
                part: FacePart::All,
                place: NamePlace::Whole(to),
            });
        }
    }
    out
}

impl Solid {
    fn has_part_names(&self) -> bool {
        self.faces()
            .names
            .iter()
            .any(|r| matches!(r.place, NamePlace::Within { .. }))
    }

    /// The rows as they are now. Names on a part of a face are `Unsure` once the face, or all
    /// pieces of it together, are smaller than they were, as nothing tells which part went away
    ///
    /// An edit that can make a face larger, by a larger scale as well, has to begin with these rows
    /// and end with `with_names_measured`. When it can take a part of the same face away, it needs
    /// `rows_without` too, as both can add up to nothing
    pub(crate) fn rows_now(&self) -> Vec<NameRow> {
        let faces = self.faces();
        if !self.has_part_names() {
            return faces.names.clone();
        }
        let areas = face_areas(self, &faces.of, self.face_count());
        // cleaning moves a rim by a speck at most
        let mut slack = areas.map(|a| 1e-9 * a);
        for (h, &other) in self.pair().numbered() {
            let f = faces.of[h.triangle()];
            if faces.of[other.triangle()] != f {
                slack[f] += SPECK * (self.corner(h) - self.corner(h.after())).len();
            }
        }
        let (left, allowed) = (
            group_sums(&faces.names, &areas),
            group_sums(&faces.names, &slack),
        );
        let now = |r: &NameRow| match (r.place, r.group_key()) {
            (NamePlace::Within { face, area, .. }, Some(key))
                if area - left[&key] > allowed[&key] =>
            {
                r.at(NamePlace::Unsure(face))
            }
            _ => r.clone(),
        };
        faces.names.iter().map(now).collect()
    }

    /// The rows after an edit took a part of some faces away. Names on a part of these are `Unsure`
    #[expect(
        dead_code,
        reason = "rounds and shells need it, which are not here yet"
    )]
    pub(crate) fn rows_without(&self, lost: &Table<FaceNumber, bool>) -> Vec<NameRow> {
        let rows = self.rows_now();
        let hit: HashSet<GroupKey> = rows
            .iter()
            .filter_map(NameRow::part_of)
            .filter(|&(_, n)| lost[n])
            .map(|p| p.0)
            .collect();
        let without = |r: &NameRow| match r.part_of() {
            Some((key, n)) if hit.contains(&key) => r.at(NamePlace::Unsure(n)),
            _ => r.clone(),
        };
        rows.iter().map(without).collect()
    }

    /// Which faces lose something when every point goes to its place in `points`, as their rim
    /// moves inward somewhere
    #[expect(
        dead_code,
        reason = "rounds and shells need it, which are not here yet"
    )]
    pub(crate) fn faces_cut_back(
        &self,
        points: &Table<crate::PointId, V3>,
    ) -> Table<FaceNumber, bool> {
        let faces = self.faces();
        let mut out = Table::filled(self.face_count(), false);
        for (h, &other) in self.pair().numbered() {
            let f = faces.of[h.triangle()];
            if faces.of[other.triangle()] == f {
                continue;
            }
            let normal = match faces.surfaces[f] {
                Surface::Flat { outward, .. } => outward.vector(),
                _ => self.normal(h.triangle()).unit(),
            };
            let ends = [self.corners()[h], self.corners()[h.after()]];
            let old = |v| self.points()[v];
            let outward = (old(ends[1]) - old(ends[0])).cross(normal).unit();
            if ends
                .iter()
                .any(|&v| (points[v] - old(v)).dot(outward) < -SPECK)
            {
                out[f] = true;
            }
        }
        out
    }

    /// The same solid, where names on a part of a face count from its area of now. For after an
    /// edit that began with `rows_now`
    pub(crate) fn with_names_measured(self) -> Self {
        if !self.has_part_names() {
            return self;
        }
        let areas = face_areas(&self, &self.faces().of, self.face_count());
        let now = group_sums(&self.faces().names, &areas);
        let measured = |r: &NameRow| match (r.place, r.group_key()) {
            (NamePlace::Within { face, group, .. }, Some(key)) => r.at(NamePlace::Within {
                face,
                area: now[&key],
                group,
            }),
            _ => r.clone(),
        };
        let names = self.faces().names.iter().map(measured).collect();
        self.with_names(names)
    }
}
