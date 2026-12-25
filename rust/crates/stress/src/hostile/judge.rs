//! What a run of Booleans has to give, from nothing but the solids that went in

use feruscad_check::{Fault, Limits, read_bytes};
use feruscad_files::{PartName, RoundFaces, StepChild, StepGroup, StepPart, write_step};
use feruscad_kernel::{
    FileError, FileMesh, Mesh, Placement, ShapeErrorKind, Solid, Triangle, V3, point_in_file,
};

use super::recipes::Recipe;
use super::{Crossing, deepest_crossing, winding, winding_of};
use crate::dice::Dice;
use crate::judge::gap_to_triangle;

/// How far from its place a surface may end up without counting as wrong, in mm. Walls and tips of a
/// few specks can go
pub const MOST_ASTRAY: f64 = 5e-5;

/// The deepest crossing that the kernel does not look for, in mm
pub const MOST_CROSSED: f64 = 2.2e-5;

/// A place on the wrong side of a result
#[derive(Clone, Copy, Debug)]
pub struct Astray {
    /// The place
    pub at: V3,
    /// How far it is from the nearest surface of all solids that went in, in mm
    pub deep: f64,
    /// How often the result goes around it
    pub found: i32,
    /// Whether it should lie inside
    pub wanted: bool,
}

/// What came of one recipe
#[derive(Clone, Debug, Default)]
pub struct HostileVerdict {
    /// How many Booleans there were
    pub steps: usize,
    /// The step that was refused, and why. Nothing after it was made
    pub refused: Option<(usize, ShapeErrorKind)>,
    /// How many places were compared
    pub places: usize,
    /// The place that lies deepest on the wrong side
    pub astray: Option<Astray>,
    /// The deepest place where a side goes through a triangle
    pub crossing: Option<Crossing>,
    /// Whether the search of the kernel for crossings finds one
    pub is_crossing_known: bool,
    /// An edge that does not join two triangles in opposite directions
    pub open: bool,
    /// An edge whose two ends sit at the exact same point
    pub zero_edge: bool,
    /// The volume less what it should be, where that is known
    pub volume_off: Option<f64>,
    /// How much of that sheets can explain that are too thin to count
    pub volume_allowed: f64,
    /// How many triangles were compared with the face that they name
    pub named: usize,
    /// The farthest that the middle of a triangle lies from its face, and the area of that triangle
    pub misnamed: Option<(f64, f64)>,
    /// The farthest that a corner lies from every surface that went in
    pub stray_corner: f64,
    /// The most volume that one step gained or lost, from what joining, cutting and sharing give
    /// together
    pub books_off: f64,
    /// The most volume between a join or a share and the same with the solids swapped
    pub swapped_off: f64,
    /// Whether one of the two orders was refused and the other was not
    pub swapped_refused: bool,
    /// Whether a join, a share or a cut that only the volumes needed was refused
    pub books_refused: bool,
    /// Why no STL file can hold the result, though one can hold each solid that went in
    pub unfiled: Option<FileError>,
    /// Whether the kernel writes such a result as a STEP file all the same
    pub is_step_alone: bool,
    /// What the judge that shares nothing with the kernel finds in an STL file that the kernel wrote
    pub faults: Vec<Fault>,
    /// Why the triangles of that file make no solid
    pub unsolid: Option<ShapeErrorKind>,
    /// The deepest place that the triangles in the file go around another time than once or not at
    /// all, though the kernel lets the file pass
    pub folded_in_file: f64,
}

impl HostileVerdict {
    /// Compares the volumes of all that two solids can give
    fn keep_books(&mut self, p: &Solid, q: &Solid) {
        use feruscad_kernel::Operation::{Cut, Intersect, Union};
        let volume =
            |a: &Solid, b: &Solid, op| match a.combine(b, op, feruscad_kernel::Look::Changed) {
                Ok(s) => Some(s.volume()),
                Err(e) if e.kind == ShapeErrorKind::Nothing => Some(0.0),
                Err(_) => None,
            };
        let (both, shared, left) = (
            volume(p, q, Union),
            volume(p, q, Intersect),
            volume(p, q, Cut),
        );
        self.books_refused |= both.is_none() || shared.is_none() || left.is_none();
        let (first, second) = (p.volume(), q.volume());
        if let (Some(both), Some(shared)) = (both, shared) {
            self.books_off = self.books_off.max((both + shared - first - second).abs());
        }
        if let (Some(left), Some(shared)) = (left, shared) {
            self.books_off = self.books_off.max((left + shared - first).abs());
        }
        for (one, other) in [
            (both, volume(q, p, Union)),
            (shared, volume(q, p, Intersect)),
        ] {
            match (one, other) {
                (Some(one), Some(other)) => {
                    self.swapped_off = self.swapped_off.max((one - other).abs());
                }
                (None, None) => {}
                _ => self.swapped_refused = true,
            }
        }
    }

    /// Whether the surface is none that a solid can have, or its file holds another one
    ///
    /// A result that is too thin for a file is none of these, as the writer tells
    pub fn is_unsound(&self) -> bool {
        self.open
            || self.zero_edge
            || self.is_crossing_known
            || self.crossed_by() > MOST_CROSSED
            || !self.faults.is_empty()
            || self.unsolid.is_some()
            || self.folded_in_file > MOST_ASTRAY
    }

    /// Whether more volume is lost or gained than sheets hold that are too thin to count
    pub fn is_volume_wrong(&self) -> bool {
        self.volume_off
            .is_some_and(|off| off.abs() > self.volume_allowed + 1e-9)
    }

    /// Whether the kernel handed back something else than what was asked for, without a word
    pub fn is_wrong(&self) -> bool {
        self.is_unsound()
            || self.astray_by() > MOST_ASTRAY
            || self.is_volume_wrong()
            || self.misnamed.is_some_and(|(off, _)| off > MOST_ASTRAY)
    }

    /// Whether some Boolean was refused though something should be left
    pub fn is_unanswered(&self) -> bool {
        self.refused.is_some() || self.swapped_refused || self.books_refused
    }

    /// Whether a wall, a gap or an edge is too thin for an STL file
    pub fn is_too_thin(&self) -> bool {
        matches!(
            self.unfiled,
            Some(FileError::FlatTriangle | FileError::FoldedTriangles)
        )
    }

    /// How deep the worst wrong place is, or zero
    pub fn astray_by(&self) -> f64 {
        self.astray.map_or(0.0, |a| a.deep)
    }

    /// How deep the worst crossing is, or zero
    pub fn crossed_by(&self) -> f64 {
        self.crossing.map_or(0.0, |c| c.deep)
    }
}

/// The distance from a point to the nearest triangle of a solid
fn gap(s: &Solid, p: V3) -> f64 {
    s.places()
        .map(|t| gap_to_triangle(p, t))
        // a triangle without area has no direction, and its neighbors cover it
        .filter(|gap| gap.is_finite())
        .fold(f64::INFINITY, f64::min)
}

/// Whether some edge does not join exactly two triangles in opposite directions
///
/// This only reads the lists of the solid. Points that belong to several fans count as open too
fn is_open(s: &Solid) -> bool {
    let (corners, pair) = (s.corners(), s.pair());
    let is_paired = corners.numbered().all(|(h, &from)| {
        let g = pair[h];
        pair[g] == h
            && g != h
            && corners[g] == corners[h.after()]
            && corners[g.after()] == from
            && from != corners[h.after()]
    });
    if !is_paired {
        return true;
    }
    // each point has one fan, so going around it meets all of its sides
    let mut sides = vec![0usize; s.points().len()];
    let mut first = vec![None; s.points().len()];
    for (h, &p) in corners.numbered() {
        use feruscad_kernel::Id;
        sides[p.row()] += 1;
        first[p.row()].get_or_insert(h);
    }
    first.iter().zip(sides).any(|(first, count)| {
        let Some(start) = *first else {
            return count != 0;
        };
        let mut seen = 0;
        let mut h = start;
        loop {
            seen += 1;
            h = pair[h].after();
            if h == start || seen > count {
                break;
            }
        }
        seen != count
    })
}

/// Whether any side starts and ends at the exact same coordinates
fn has_zero_edge(s: &Solid) -> bool {
    let (points, corners) = (s.points(), s.corners());
    corners
        .ids()
        .any(|h| points[corners[h]] == points[corners[h.after()]])
}

impl Recipe {
    /// Whether a place should lie inside after the first `steps` steps. Nothing where a line up
    /// from it meets an edge
    fn wants(&self, p: V3, steps: usize) -> Option<bool> {
        use feruscad_kernel::Operation::{Cut, Intersect, Union};
        let mut is_inside = winding(&self.first, p)? > 0;
        for (op, tool) in &self.steps[..steps] {
            let is_in_tool = winding(tool, p)? > 0;
            is_inside = match op {
                Union => is_inside || is_in_tool,
                Cut => is_inside && !is_in_tool,
                Intersect => is_inside && is_in_tool,
            };
        }
        Some(is_inside)
    }

    /// The solids that went in, up to a step
    fn inputs(&self, steps: usize) -> impl Iterator<Item = &Solid> {
        std::iter::once(&self.first).chain(self.steps[..steps].iter().map(|(_, s)| s))
    }

    fn gap(&self, p: V3, steps: usize) -> f64 {
        self.inputs(steps)
            .map(|s| gap(s, p))
            .fold(f64::INFINITY, f64::min)
    }

    /// Compares one place. Nothing where it says nothing
    fn astray_at(&self, made: Option<&Solid>, steps: usize, p: V3) -> Option<Option<Astray>> {
        let wanted = self.wants(p, steps)?;
        let found = match made {
            Some(s) => winding(s, p)?,
            None => 0,
        };
        if found == i32::from(wanted) {
            return Some(None);
        }
        Some(Some(Astray {
            at: p,
            deep: self.gap(p, steps),
            found,
            wanted,
        }))
    }

    /// Does all steps and judges what comes out
    pub fn judged(&self, seed: u64, tries: usize) -> HostileVerdict {
        let mut v = HostileVerdict::default();
        if self.together {
            return self.judged_together(seed, tries);
        }
        let mut part = Some(self.first.clone());
        for (i, (op, tool)) in self.steps.iter().enumerate() {
            let Some(now) = &part else { break };
            v.steps += 1;
            v.keep_books(now, tool);
            match now.combine(tool, *op, feruscad_kernel::Look::Changed) {
                Ok(s) => {
                    v.open |= is_open(&s);
                    part = Some(s);
                }
                // with no material left, only a union could bring some back
                Err(e) if e.kind == ShapeErrorKind::Nothing => part = None,
                Err(e) => {
                    v.refused = Some((i, e.kind));
                    return v;
                }
            }
        }
        self.finish(v, part.as_ref(), seed, tries)
    }

    /// The same with one call for all tools
    fn judged_together(&self, seed: u64, tries: usize) -> HostileVerdict {
        use feruscad_kernel::Operation::Cut;
        let mut v = HostileVerdict {
            steps: self.steps.len(),
            ..HostileVerdict::default()
        };
        let made = if self.steps[0].0 == Cut {
            let tools: Vec<&Solid> = self.steps.iter().map(|(_, s)| s).collect();
            self.first.cut_all(&tools)
        } else {
            Solid::join_all(&self.inputs(v.steps).collect::<Vec<_>>())
        };
        let part = match made {
            Ok(s) => Some(s),
            Err(e) if e.kind == ShapeErrorKind::Nothing => None,
            Err(e) => {
                v.refused = Some((0, e.kind));
                return v;
            }
        };
        v.open = part.as_ref().is_some_and(is_open);
        self.finish(v, part.as_ref(), seed, tries)
    }

    /// Judges what is there after all steps
    fn finish(
        &self,
        mut v: HostileVerdict,
        part: Option<&Solid>,
        seed: u64,
        tries: usize,
    ) -> HostileVerdict {
        self.judge_places(&mut v, part, seed, tries);
        if let Some(s) = part {
            self.judge_file(&mut v, s, seed, tries);
        }
        if let Some(s) = part {
            v.zero_edge = has_zero_edge(s);
            v.crossing = deepest_crossing(s);
            v.is_crossing_known = !matches!(s.self_crossing(), Ok(None));
            self.judge_names(&mut v, s);
            v.stray_corner = s
                .points()
                .iter()
                .map(|&p| self.gap(p, v.steps))
                .fold(0.0, f64::max);
        }
        if let Some(wanted) = self.volume.filter(|_| v.steps == self.steps.len()) {
            v.volume_off = Some(part.map_or(0.0, Solid::volume) - wanted.whole);
            v.volume_allowed = wanted.thin;
        }
        v
    }

    fn judge_places(&self, v: &mut HostileVerdict, made: Option<&Solid>, seed: u64, tries: usize) {
        let mut d = Dice::new(seed ^ 0xe8ac7);
        let mut hosts: Vec<&Solid> = self.inputs(v.steps).collect();
        hosts.extend(made);
        let near = (0..tries).map(|_| {
            // mostly beside the result, as an input can lie far away from what is left
            let host = match made {
                Some(s) if d.one_in(2) => s,
                _ => hosts[d.row(hosts.len())],
            };
            place_beside(host, &mut d)
        });
        let places: Vec<V3> = self.spots.iter().copied().chain(near).collect();
        for p in places {
            let Some(found) = self.astray_at(made, v.steps, p) else {
                continue;
            };
            v.places += 1;
            if let Some(a) = found
                && v.astray.is_none_or(|worst| a.deep > worst.deep)
            {
                v.astray = Some(a);
            }
        }
        // from the worst place on, small steps lead to a deeper one
        let Some(mut worst) = v.astray else { return };
        let mut reach = worst.deep.max(1e-9);
        for _ in 0..200 {
            let p = worst.at + d.shift(2.0 * reach);
            match self.astray_at(made, v.steps, p) {
                Some(Some(a)) if a.deep > worst.deep => {
                    worst = a;
                    reach = a.deep;
                }
                _ => reach = (reach * 0.95).max(1e-9),
            }
        }
        v.astray = Some(worst);
    }

    /// Rounds the result as a file does, and looks for places that it surrounds twice or inside out
    fn judge_file(&self, v: &mut HostileVerdict, s: &Solid, seed: u64, tries: usize) {
        if !self.inputs(v.steps).all(|i| FileMesh::new([i]).is_ok()) {
            return;
        }
        let file = match FileMesh::new([s]) {
            Ok(file) => file,
            Err(e) => {
                v.unfiled = Some(e);
                v.is_step_alone = has_step(s);
                return;
            }
        };
        v.faults = read_bytes(&file.to_stl(), "part.stl", &Limits::USUAL)
            .expect("the kernel wrote the file")
            .iter()
            .flat_map(|m| m.mesh.report().faults())
            .collect();
        let rounded: Vec<[V3; 3]> = s.places().map(|t| t.map(point_in_file)).collect();
        v.unsolid = Mesh::from_places(&rounded)
            .and_then(|m| m.to_solid())
            .err()
            .map(|e| e.kind);
        let mut d = Dice::new(seed ^ 0xf11e);
        for _ in 0..tries {
            let p = place_beside(s, &mut d);
            let found = winding_of(rounded.iter().copied(), p);
            if found.is_none_or(|n| n == 0 || n == 1) {
                continue;
            }
            let deep = rounded
                .iter()
                .map(|&t| gap_to_triangle(p, t))
                .filter(|gap| gap.is_finite())
                .fold(f64::INFINITY, f64::min);
            v.folded_in_file = v.folded_in_file.max(deep);
        }
    }

    /// Compares each triangle with the face that it names, in the order in which they went in
    fn judge_names(&self, v: &mut HostileVerdict, s: &Solid) {
        let mut faces: Vec<Vec<[V3; 3]>> = Vec::new();
        for input in self.inputs(v.steps) {
            let first = faces.len();
            faces.resize(first + input.face_count(), Vec::new());
            for (t, f) in input.places().zip(input.face_numbers()) {
                faces[first + f.index()].push(t);
            }
        }
        for (t, f) in s.places().zip(s.face_numbers()) {
            let [a, b, c] = t;
            let middle = (a + b + c) * (1.0 / 3.0);
            let off = faces[f.index()]
                .iter()
                .map(|&own| gap_to_triangle(middle, own))
                .filter(|gap| gap.is_finite())
                .fold(f64::INFINITY, f64::min);
            v.named += 1;
            if v.misnamed.is_none_or(|(worst, _)| off > worst) {
                v.misnamed = Some((off, (b - a).cross(c - a).len() / 2.0));
            }
        }
    }
}

/// Whether the kernel writes the solid as a STEP file
fn has_step(s: &Solid) -> bool {
    let shape = s.painted();
    let part = StepPart {
        name: PartName::default(),
        shape: &shape,
        places: vec![Placement::STILL],
    };
    let group = StepGroup {
        name: PartName::default(),
        children: vec![StepChild::Part(part)],
    };
    write_step(&group, RoundFaces::default()).is_ok()
}

/// A place close to a corner, an edge or a triangle of a solid
fn place_beside(s: &Solid, d: &mut Dice) -> V3 {
    use feruscad_kernel::Id;
    let [a, b, c] = s.triangle(Triangle::new(d.row(s.triangle_count())));
    let on = match d.pick(4) {
        0 => a,
        1 => a + (b - a) * d.between(0.0, 1.0),
        2 => a + (b - a) * d.tiny(-6.0, 0.0),
        _ => {
            let u = d.between(0.0, 1.0);
            a + (b - a) * u + (c - a) * d.between(0.0, 1.0 - u)
        }
    };
    let reach = d.tiny(-6.5, 0.0);
    on + d.shift(reach)
}
