//! Whether solids share material

use std::sync::Arc;

use rayon::prelude::*;
use rustc_hash::FxHashMap;

use crate::contact::{Budget, Groups, Spent};
use crate::mesh::{Mesh, Triangle};
use crate::point::{Bounds, Point};
use crate::read::NamedMesh;
use crate::tree::Tree;

/// How far rounding to 32 bits may move a finished measure
pub(crate) const ROUNDING: f64 = 1e-4;

/// The least radius of the balls that the overlap test tries, in mm. None fits where parts only touch, also after rounding,
/// and thinner overlaps stay unseen
const BELOW: f64 = 2.0 * ROUNDING;

/// How thick an overlap of two bodies in one part has to be, in mm. A slicer decides about less, and docs/printing.md allows
/// it
pub(crate) const SHARED: f64 = 0.001;

/// Where on a triangle the overlap test looks: the middle, near each corner and near each edge
pub(crate) const SPOTS: [[f64; 3]; 7] = [
    [0.34, 0.33, 0.33],
    [0.98, 0.01, 0.01],
    [0.01, 0.98, 0.01],
    [0.01, 0.01, 0.98],
    [0.495, 0.495, 0.01],
    [0.01, 0.495, 0.495],
    [0.495, 0.01, 0.495],
];

/// How much smaller than asked for a ball may be that still counts as fitting, for rounding
pub(crate) const SNUG: f64 = 0.99;

/// The most of the line between two of [`STOPS`]
pub(crate) const APART: f64 = 0.1;

/// Where on the line in which two triangles cross the overlap test looks
///
/// The largest ball that touches both triangles gets no smaller, on the way to an end of the line, than in proportion to
/// what is left of it. So at one of the two stops beside the largest one there is still 1 - [`APART`] of it
const STOPS: [f64; 11] = [
    0.5, 0.212, 0.788, 0.02, 0.98, 0.404, 0.596, 0.308, 0.692, 0.116, 0.884,
];

/// Whom a solid belongs to, which decides whether it may touch another one
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Owner {
    /// It is looked at alone
    Nobody,
    /// One of several parts
    Part(usize),
}

/// A mesh at its place, ready for many questions
#[derive(Clone)]
pub(crate) struct Solid {
    pub mesh: Mesh,
    pub tree: Tree,
    pub owner: Owner,
    /// How far rounding can have moved the corners in the file
    rounding: f64,
}

impl Solid {
    pub(crate) fn new(mesh: Mesh, owner: Owner) -> Self {
        let tree = Tree::new(&mesh);
        let rounding = tree.bounds().rounding();
        Self {
            mesh,
            tree,
            owner,
            rounding,
        }
    }

    /// The solid of a file somewhere else. Its corners were rounded where the file has them, which may be far away
    pub(crate) fn moved(file: &Mesh, to: impl Fn(Point) -> Point, owner: Owner) -> Self {
        Self {
            rounding: file.bounds().rounding(),
            ..Self::new(file.moved(to), owner)
        }
    }

    pub(crate) fn bounds(&self) -> Bounds {
        self.tree.bounds()
    }

    /// Whether a triangle goes through one of `other`, next to a place where both are `least` mm thick
    ///
    /// How far an edge runs beyond a face tells nothing about that. The edges of a slightly tilted peg run far through the
    /// sides of its hole, in a gap much thinner than their length
    fn cuts(&self, other: &Self, least: f64) -> bool {
        // long parts that lie turned on the bed are rounded there, so back in place their flush faces cross a little
        let shallow = if least == 0.0 { 2.0 * BELOW } else { 0.0 };
        let near = |t: &&Triangle| t.bounds.meets(other.bounds());
        let moved = self.rounding + other.rounding;
        let radius = radius_of(least);
        self.mesh.triangles().iter().filter(near).any(|t| {
            other.tree.meeting(t.bounds).into_iter().any(|j| {
                let u = &other.tree.triangles[j as usize];
                // where rounding may have made the crossing, material that both have next to it still tells
                let is_deep =
                    least == 0.0 && t.crossing_with(u, t.grain(u).max(shallow), moved).is_some();
                // edges that run exactly through each other are no crossing, so each line that both share is looked at
                is_deep
                    || corner_spots(t, u, radius)
                        .into_iter()
                        .any(|p| self.holds_ball(other, p, radius))
            })
        })
    }

    /// Whether a ball fits into both solids, but for a hundredth of its radius
    fn holds_ball(&self, other: &Self, p: Point, radius: f64) -> bool {
        let clear = SNUG * SNUG * radius * radius;
        other.tree.has_inside(p)
            && self.tree.has_inside(p)
            && self.tree.distance2(p, clear) >= clear
            && other.tree.distance2(p, clear) >= clear
    }

    /// Whether a ball just below a face fits into both
    ///
    /// Crossing triangles miss overlaps along shared planes. This does not. A spot alone could lie in a much thinner
    /// overlap, right below a face that runs across it
    fn digs_into(&self, other: &Self, radius: f64) -> bool {
        let near = |t: &&Triangle| t.bounds.meets(other.bounds());
        self.mesh.triangles().iter().filter(near).any(|t| {
            let n = t.normal();
            SPOTS.iter().any(|w| {
                let on = (0..3).fold(Point::ORIGIN, |on, k| on.along(t.at[k], w[k]));
                self.holds_ball(other, on.along(n, -radius), radius)
            })
        })
    }
}

/// The radius of the ball that tells whether solids share material that is `least` mm thick
fn radius_of(least: f64) -> f64 {
    BELOW.max(least / 2.0)
}

/// The pairs of solids that share material at least `least` mm thick, except two of one part. A `least` of zero stands for
/// as little as can be told from rounding
pub(crate) fn clashes(all: &[Solid], least: f64) -> Vec<(usize, usize)> {
    let mut near = Vec::new();
    for (i, a) in all.iter().enumerate() {
        for (j, b) in all.iter().enumerate().skip(i + 1) {
            let is_one = a.owner == b.owner && a.owner != Owner::Nobody;
            if !is_one && a.bounds().meets(b.bounds()) {
                near.push((i, j));
            }
        }
    }
    let radius = radius_of(least);
    near.into_par_iter()
        .filter(|&(i, j)| {
            let (a, b) = (&all[i], &all[j]);
            a.cuts(b, least) || a.digs_into(b, radius) || b.digs_into(a, radius)
        })
        .collect()
}

/// The pairs of meshes of a file that share material
///
/// Bodies of one item may reach into each other by as little as a slicer decides about
pub fn overlapping(all: &[NamedMesh]) -> Vec<(usize, usize)> {
    let solids: Vec<Solid> = all
        .iter()
        .map(|m| Solid::new(m.mesh.clone(), Owner::Part(m.item)))
        .collect();
    let mut out = clashes(&solids, 0.0);
    let alone: Vec<Solid> = solids
        .into_iter()
        .map(|s| Solid {
            owner: Owner::Nobody,
            ..s
        })
        .collect();
    out.extend(
        clashes(&alone, SHARED)
            .into_iter()
            .filter(|&(i, j)| all[i].item == all[j].item),
    );
    out.sort_unstable();
    out
}

/// A place that two bodies of one closed mesh both have, with a ball around it as in [`clashes`]
///
/// `surface` has the group of each triangle, and `volumes` the volume of each group. A surface that crosses itself closes
/// twice around a place too, but has a crossing that is found without this
pub(crate) fn shared_place(
    tree: &Tree,
    surface: &[u32],
    volumes: &[f64],
    budget: &Budget,
) -> Result<Option<Point>, Spent> {
    let mut bodies: FxHashMap<u32, Bounds> = FxHashMap::default();
    for (t, own) in tree.triangles.iter().zip(surface) {
        if volumes[*own as usize] > 0.0 {
            let around = bodies.entry(*own).or_insert(Bounds::NOTHING);
            *around = around.join(t.bounds);
        }
    }
    if bodies.len() < 2 {
        return Ok(None);
    }
    // a triangle from corner to corner has the box of a body, so the boxes can be searched like a surface
    let boxes: Vec<Triangle> = bodies
        .values()
        .map(|b| Triangle::new([b.low, b.high, b.high], [0; 3]))
        .collect();
    let both = Both {
        tree,
        surface,
        bodies: Tree::of(Arc::from(boxes)),
        // two bodies that touch are rounded into each other by up to twice that
        radius: BELOW.max(2.0 * tree.bounds().rounding()),
        budget,
    };
    let found = tree
        .order
        .par_iter()
        .find_map_first(|&i| both.beside(i as usize).transpose());
    found.transpose()
}

/// Looks for a ball that fits into two bodies of one mesh
struct Both<'a> {
    tree: &'a Tree,
    surface: &'a [u32],
    /// The box of each body
    bodies: Tree,
    radius: f64,
    budget: &'a Budget,
}

impl Both<'_> {
    /// The middle of such a ball right below a triangle, or beside a line in which it crosses another one
    fn beside(&self, i: usize) -> Result<Option<Point>, Spent> {
        let t = &self.tree.triangles[i];
        let mut around = 0;
        self.bodies.search(
            |b| b.meets(t.bounds),
            |_, b| around += u32::from(b.bounds.meets(t.bounds)),
        );
        let Some(n) = t.unit_normal().filter(|_| around > 1) else {
            return Ok(None);
        };
        let near = t.bounds.grown(2.0 * self.radius);
        let (mut is_alone, mut beside_lines) = (true, Vec::new());
        let mut looks = 1;
        self.tree.search(
            |b| b.meets(near),
            |j, u| {
                looks += 1;
                if self.surface[i] == self.surface[j] || !u.bounds.meets(near) {
                    return;
                }
                is_alone = false;
                // with one of the pair both are looked at
                if i < j {
                    beside_lines.append(&mut corner_spots(t, u, self.radius));
                }
            },
        );
        self.budget.take(looks)?;
        for p in beside_lines {
            if self.is_free(p) && self.is_in_both(p)? {
                return Ok(Some(p));
            }
        }
        for w in SPOTS {
            let on = (0..3).fold(Point::ORIGIN, |on, k| on.along(t.at[k], w[k]));
            let p = on.along(n, -self.radius);
            if !self.is_free(p) {
                continue;
            }
            if self.is_in_both(p)? {
                return Ok(Some(p));
            }
            if is_alone {
                // no other surface comes between the spots, so what holds for one holds for all
                break;
            }
        }
        Ok(None)
    }

    /// Whether no surface comes into the ball, but for a hundredth of its radius
    fn is_free(&self, p: Point) -> bool {
        let clear = SNUG * SNUG * self.radius * self.radius;
        self.tree.distance2(p, clear) >= clear
    }

    fn is_in_both(&self, p: Point) -> Result<bool, Spent> {
        let mut looks = 0;
        let turns = self.tree.turns_counted(p, &mut looks).unwrap_or_else(|| {
            looks += self.tree.triangles.len() as u64;
            self.tree.turns(p)
        });
        self.budget.take(looks)?;
        Ok(turns > 1)
    }
}

/// The middles of balls that touch two crossing triangles from inside, along the line that both share
pub(crate) fn corner_spots(t: &Triangle, u: &Triangle, radius: f64) -> Vec<Point> {
    let (m, n) = (t.normal(), u.normal());
    let line = m.cross(n);
    // back from both planes. Between faces that nearly oppose each other no ball is near the line
    let open = 1.0 + m.dot(n);
    if line.len() < 1e-9 || open < 1e-9 {
        return Vec::new();
    }
    let way = line * (1.0 / line.len());
    let (p, q) = (Slice::of(t, u.at[0], n, way), Slice::of(u, t.at[0], m, way));
    let (from, to) = (p.low.max(q.low), p.high.min(q.high));
    if from >= to || (to - from).is_nan() {
        return Vec::new();
    }
    let back =
        p.on.along(way, -p.on.dot(way))
            .along(m, -radius / open)
            .along(n, -radius / open);
    STOPS
        .iter()
        .map(|s| back.along(way, from + (to - from) * s))
        .collect()
}

/// Where a plane cuts a triangle: a point on the line, and the ends along it
struct Slice {
    on: Point,
    low: f64,
    high: f64,
}

impl Slice {
    fn of(t: &Triangle, base: Point, normal: Point, way: Point) -> Self {
        let mut cut = Self {
            on: base,
            low: f64::INFINITY,
            high: f64::NEG_INFINITY,
        };
        for k in 0..3 {
            let (p, q) = (t.at[k], t.at[(k + 1) % 3]);
            let (dp, dq) = ((p - base).dot(normal), (q - base).dot(normal));
            if (dp > 0.0) == (dq > 0.0) {
                continue;
            }
            let x = p.along(q - p, dp / (dp - dq));
            cut = Self {
                on: x,
                low: cut.low.min(x.dot(way)),
                high: cut.high.max(x.dot(way)),
            };
        }
        cut
    }
}

/// Whether solids of two parts have a corner at one place
pub(crate) fn touching(all: &[Solid]) -> bool {
    let mut seen: FxHashMap<[u64; 3], Owner> = FxHashMap::default();
    all.iter().any(|s| {
        s.mesh
            .triangles()
            .iter()
            .flat_map(|t| t.at)
            .any(|p| *seen.entry(p.key()).or_insert(s.owner) != s.owner)
    })
}

impl Mesh {
    /// Whether every piece of a clean mesh has material on its inner side and none on its outer one
    ///
    /// Nothing crosses in a clean mesh, so one look at a piece tells it for all of it, at a place where no other piece
    /// touches it. A piece without such a place fills a hollow, and counts as one inside another
    pub(crate) fn is_nested(&self) -> bool {
        let triangles = self.triangles();
        let mut sides: FxHashMap<(u32, u32), u32> = FxHashMap::default();
        let mut piece = Groups::new(triangles.len());
        for (i, t) in triangles.iter().enumerate() {
            for k in 0..3 {
                let (a, b) = (t.ids[k], t.ids[(k + 1) % 3]);
                if let Some(&j) = sides.get(&(b, a)) {
                    piece.join(i as u32, j);
                }
                sides.insert((a, b), i as u32);
            }
        }
        let pieces = piece.finish();
        // the largest triangle has the least rounding, so a look very close to it is safe. A longer step could leave a
        // thin body
        let mut order: Vec<(f64, usize)> = triangles
            .iter()
            .enumerate()
            .map(|(i, t)| (t.cross().len(), i))
            .collect();
        order.sort_unstable_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        let tree = Tree::new(self);
        let mut seen = vec![false; triangles.len()];
        for (size, i) in order {
            let own = pieces[i];
            if seen[own as usize] {
                continue;
            }
            let t = &triangles[i];
            let (u, v) = t.sides();
            let n = t.cross();
            let middle = t.at[0].along(u, 1.0 / 3.0).along(v, 1.0 / 3.0);
            if tree.has_other_near(middle, ROUNDING, &pieces, own) {
                continue;
            }
            let step = 1e-7 / size;
            if tree.turns(middle.along(n, -step)) != 1 || tree.turns(middle.along(n, step)) != 0 {
                return false;
            }
            seen[own as usize] = true;
        }
        pieces.iter().all(|&p| seen[p as usize])
    }
}

#[cfg(test)]
#[expect(clippy::disallowed_methods, reason = "a test needs no last bit")]
mod tests {
    use std::f64::consts::PI;

    use super::*;
    use crate::report::Answer;
    use crate::test_support::dents::{Deep, wrong};
    use crate::test_support::{Dice, brick, in_file, mesh};

    fn share(a: &[[Point; 3]], b: &[[Point; 3]]) -> bool {
        let solids = [a, b].map(mesh);
        let [a, b] = solids;
        let all = [Solid::new(a, Owner::Part(1)), Solid::new(b, Owner::Part(2))];
        !clashes(&all, 0.0).is_empty()
    }

    #[test]
    fn thin_overlaps_along_shared_planes_are_found_and_contact_is_not_one() {
        let cube = brick([0.0; 3], [10.0; 3]);
        let cases = [
            (9.999, 0.0, true),
            (9.0, 9.0, true),
            (0.0, 0.0, true),
            (5.0, 9.999, true),
            (10.0, 0.0, false),
            (10.0, 10.0, false),
            (12.0, 0.0, false),
            (10.000_05, 3.0, false),
        ];
        for (x, y, want) in cases {
            let copy = brick([x, y, 0.0], [x + 10.0, y + 10.0, 10.0]);
            assert_eq!(share(&cube, &copy), want, "{x}, {y}");
        }
    }

    /// A square post, whose lower end can lean
    fn post(wide: f64, low: impl Fn(f64) -> f64, high: f64) -> Vec<[Point; 3]> {
        let around = [(0.0, 0.0), (wide, 0.0), (wide, wide), (0.0, wide)];
        let a = around.map(|(x, y)| Point::new(x, y, low(x)));
        let b = around.map(|(x, y)| Point::new(x, y, high));
        let mut out = vec![
            [a[0], a[2], a[1]],
            [a[0], a[3], a[2]],
            [b[0], b[1], b[2]],
            [b[0], b[2], b[3]],
        ];
        for k in 0..4 {
            let l = (k + 1) % 4;
            out.extend([[a[k], a[l], b[l]], [a[k], b[l], b[k]]]);
        }
        out
    }

    #[test]
    fn posts_with_one_outline_are_found_in_each_other_by_a_leaning_end() {
        // no edge goes through a face, as all of them lie in each other or cross. The two share a wedge at one side, and the
        // ball in it is 2 - sqrt(2) times as wide as the wedge is deep
        for wide in [0.1, 0.4, 2.0, 10.0, 60.0] {
            for (deep, parts, bodies) in [
                (-0.01, false, false),
                (0.0, false, false),
                (0.0005, false, false),
                (0.0008, true, false),
                (0.0016, true, false),
                (0.0019, true, true),
                (0.01, true, true),
                (0.04, true, true),
                (0.09, true, true),
            ] {
                let lower = post(wide, |_| 0.0, 5.0);
                let upper = post(wide, |x| 5.0 - deep + x, 6.0 + 2.0 * wide);
                assert_eq!(share(&lower, &upper), parts, "{wide} {deep}");
                let own = [&lower, &upper].map(|s| Solid::new(mesh(s), Owner::Nobody));
                assert_eq!(!clashes(&own, SHARED).is_empty(), bodies, "{wide} {deep}");
                // and as two bodies of one file
                let both = mesh(&[lower, upper].concat()).report().shared;
                assert!(
                    !parts || matches!(both, Answer::Found(_)),
                    "{wide} {deep}: {both:?}"
                );
            }
        }
    }

    /// The place that a file gives a block that lies turned and `away` from the origin: rounded there, and then moved back
    fn filed(shape: Vec<[Point; 3]>, degrees: f64, away: f64) -> Vec<[Point; 3]> {
        let (sin, cos) = (degrees * PI / 180.0).sin_cos();
        let round = |x: f64| f64::from(x as f32);
        let place = |p: Point| {
            let x = round(p.x * cos + p.y * sin + away) - away;
            let y = round(p.y * cos - p.x * sin);
            Point::new(x * cos - y * sin, x * sin + y * cos, round(p.z))
        };
        shape.into_iter().map(|t| t.map(place)).collect()
    }

    #[test]
    fn long_parts_that_lie_turned_on_the_bed_may_touch_though_their_files_are_rounded() {
        for i in 0..60 {
            let degrees = 3.7 + f64::from(i) * 1.3;
            let first = brick([0.0, -300.0, 0.0], [10.0, 300.0, 35.0]);
            let first = filed(first, degrees, 700.0);
            let across = PI * f64::from(i) / 60.0;
            // beside it without a gap, and then 0.001 mm too close
            for (x, want) in [(10.0, false), (9.999, true)] {
                let second = brick([x, -299.0, 0.0], [x + 10.0, 301.0 - across, 35.0]);
                let second = filed(second, -degrees, -700.0);
                assert_eq!(share(&first, &second), want, "at {degrees} degrees and {x}");
            }
        }
    }

    /// A block on one side of a plane that stands turned by 22.5 degrees, far from the origin, as a file has it. The face on
    /// the plane has a corner in it at `x` and `z`. Close to the lower edge it makes a very thin triangle
    fn beside_a_cut(side: f64, [x, z]: [f64; 2], low: f64, into: f64) -> Vec<[Point; 3]> {
        let (sin, cos) = (-22.5 * PI / 180.0).sin_cos();
        let place = |p: [f64; 3]| {
            let (along, across) = (440.0 + p[0], p[1] * side - into * side);
            in_file(Point::new(
                along * cos - across * sin,
                along * sin + across * cos,
                low + p[2],
            ))
        };
        let corner = |k: usize| {
            let part = |axis: usize, far: f64| if k >> axis & 1 == 0 { 0.0 } else { far };
            place([part(0, 12.0), part(1, 5.0), part(2, 9.0)])
        };
        let on = place([x, 0.0, z]);
        // the face on the plane goes around the corner in it
        let mut out: Vec<[Point; 3]> = [[0, 1], [1, 5], [5, 4], [4, 0]]
            .iter()
            .map(|&[a, b]| [corner(a), corner(b), on])
            .collect();
        for s in [
            [2, 6, 7, 3],
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ] {
            out.push([corner(s[0]), corner(s[1]), corner(s[2])]);
            out.push([corner(s[0]), corner(s[2]), corner(s[3])]);
        }
        if side < 0.0 {
            out.iter_mut().for_each(|t| t.swap(0, 1));
        }
        out
    }

    /// Whether a triangle of a mesh goes through this one, or this one through it, by more than rounding
    fn is_cut(t: &Triangle, by: &Tree) -> bool {
        by.meeting(t.bounds).into_iter().any(|j| {
            let u = &by.triangles[j as usize];
            t.crossing_with(u, t.grain(u).max(2.0 * BELOW), 0.0)
                .is_some()
        })
    }

    #[test]
    fn a_thin_triangle_on_a_shared_plane_does_not_make_an_overlap() {
        let mut dice = Dice(3);
        let mut tilted = 0;
        for _ in 0..400 {
            let thin = [dice.between(2.0, 10.0), dice.between(0.002, 0.004)];
            let first = beside_a_cut(1.0, thin, 0.0, 0.0);
            // the other one reaches lower, so its edges run across the thin triangle
            let on = [dice.between(1.0, 11.0), dice.between(1.0, 8.0)];
            let second = beside_a_cut(-1.0, on, -4.5, 0.0);
            let [a, b] = [&first, &second].map(|s| Solid::new(mesh(s), Owner::Nobody));
            assert!(a.mesh.report().is_clean() && b.mesh.report().is_clean());
            // rounding tilts the thin triangle so much that an edge of the other body seems to go through
            let goes_through = |t: &Triangle| is_cut(t, &b.tree);
            tilted += u32::from(a.mesh.triangles().iter().any(goes_through));
            assert!(!share(&first, &second), "{thin:?} {on:?}");
            // and with 0.0005 mm of both in one place there is an overlap, with the same thin triangle
            let deeper = beside_a_cut(-1.0, on, -4.5, 0.0005);
            assert!(share(&first, &deeper), "{thin:?} {on:?}");
        }
        assert!(tilted > 10, "{tilted}");
    }

    #[test]
    fn a_rod_through_nothing_but_a_thin_triangle_is_found() {
        // a block with a corner in its lower face 0.003 mm from the edge, and a rod that goes in between
        let block = beside_a_cut(1.0, [6.0, 0.003], 0.0, 0.0);
        let (sin, cos) = (-22.5 * PI / 180.0).sin_cos();
        let rod = |deep: f64| -> Vec<[Point; 3]> {
            let turn = |p: Point| {
                let along = 440.0 + p.x;
                in_file(Point::new(
                    along * cos - p.y * sin,
                    along * sin + p.y * cos,
                    p.z,
                ))
            };
            brick([5.999, -3.0, 0.0006], [6.001, deep, 0.0022])
                .into_iter()
                .map(|t| t.map(turn))
                .collect()
        };
        let [a, b] = [&block, &rod(1.0)].map(|s| Solid::new(mesh(s), Owner::Nobody));
        let pierced: Vec<f64> = a
            .mesh
            .triangles()
            .iter()
            .filter(|t| is_cut(t, &b.tree))
            .map(Triangle::height)
            .collect();
        assert!(
            matches!(pierced[..], [height] if height < 0.0031),
            "{pierced:?}"
        );
        assert!(share(&block, &rod(1.0)) && share(&block, &rod(0.001)));
        assert!(!share(&block, &rod(-0.0001)));
    }

    /// A round or square bar that is cut along a tilted plane
    struct Bar {
        slope: [f64; 2],
        wide: f64,
        turn: f64,
        at: Point,
    }

    impl Bar {
        /// One half as a file has it, moved into the other half by `into`. Its first corner is `first` of the way to the next
        /// one
        fn half(&self, side: f64, (corners, first): (usize, f64), into: f64) -> Vec<[Point; 3]> {
            let [a, b] = self.slope;
            // along the bar, so that the sides of both halves stay in line and no edge goes through a face
            let along = side * into * Point::new(a, b, 1.0).len();
            let (sin, cos) = self.turn.sin_cos();
            let place = |p: Point| {
                let p = Point::new(p.x, p.y, p.z - along);
                // turned around two axes, and away from the origin
                let q = Point::new(p.x * cos - p.y * sin, p.x * sin + p.y * cos, p.z);
                let q = Point::new(q.x, q.y * cos - q.z * sin, q.y * sin + q.z * cos);
                in_file(q + self.at)
            };
            let spot = |k: usize| {
                let part = ((k % corners) as f64 + first) / corners as f64;
                let (y, x) = (2.0 * PI * part).sin_cos();
                (x * self.wide, y * self.wide)
            };
            let cut = |k: usize| {
                let (x, y) = spot(k);
                place(Point::new(x, y, a * x + b * y))
            };
            let end = |k: usize| {
                let (x, y) = spot(k);
                place(Point::new(x, y, side * 30.0))
            };
            let far = place(Point::new(0.0, 0.0, side * 30.0));
            let round = (0..corners).flat_map(|k| {
                [
                    [cut(k), cut(k + 1), end(k)],
                    [cut(k + 1), end(k + 1), end(k)],
                    [end(k), end(k + 1), far],
                ]
            });
            // the cut has no corner but those of its outline, so few edges can go through it
            let face = (2..corners).map(|k| [cut(k), cut(k - 1), cut(0)]);
            // the half on the other side is a mirrored one
            round
                .chain(face)
                .map(|[p, q, r]| if side > 0.0 { [p, q, r] } else { [q, p, r] })
                .collect()
        }
    }

    #[test]
    fn two_bodies_of_one_file_may_touch_and_every_overlap_that_can_be_told_is_found() {
        let mut dice = Dice(11);
        let mut unsure = 0;
        for i in 0..300 {
            let bar = Bar {
                slope: [0, 1].map(|_| dice.between(-0.7, 0.7)),
                wide: dice.between(3.0, 20.0),
                turn: dice.between(0.0, 6.0),
                at: Point::new(
                    dice.between(-200.0, 200.0),
                    dice.between(-200.0, 200.0),
                    dice.between(0.0, 100.0),
                ),
            };
            let corners = 4 + i % 40;
            let report = |others: (usize, f64), into: f64| {
                let halves = [
                    bar.half(1.0, (corners, 0.0), 0.0),
                    bar.half(-1.0, others, into),
                ];
                mesh(&halves.concat()).report()
            };
            // with the same corners the two would share edges, which is another fault
            let touching = report((corners + 3, 0.3137), 0.0);
            assert!(touching.is_clean(), "{i}: {touching:?}");
            for into in [0.0005, 0.001, 0.01] {
                let found = report((corners, 0.0), into);
                assert!(
                    matches!(found.shared, Answer::Found(_)),
                    "{i} by {into}: {found:?}"
                );
                unsure += u32::from(found.crossing.has_passed());
            }
        }
        // up to 0.001 mm deep, no triangle is sure to go through another one
        assert!(unsure > 500, "{unsure}");
    }

    /// How much wider than the least ball one has to be for no place to be missed. At 1.1 times, which the places along a line
    /// alone would allow, 1 of 700 pairs was
    const SURE: f64 = 1.2;

    #[test]
    fn overlaps_of_parts_with_dents_are_found_and_contact_is_not_one() {
        let least = 2.0 * BELOW;
        let asked = [
            Deep::Touch,
            Deep::Ball(least * SURE),
            Deep::Ball(0.01),
            Deep::Ball(0.1),
            Deep::Far,
        ];
        let wrong = wrong(&asked, |pair, far| {
            let [a, b] = pair.faces(far);
            share(&a, &b)
        });
        assert!(wrong.is_empty(), "{}: {wrong:?}", wrong.len());
    }

    #[test]
    fn overlaps_of_bodies_with_dents_are_found_and_contact_is_not_one() {
        let asked = [
            Deep::Touch,
            Deep::Ball(SHARED * SURE),
            Deep::Ball(0.01),
            Deep::Ball(0.1),
            Deep::Far,
        ];
        // in a folder of parts, and in one file as a slicer reads it
        let apart = wrong(&asked, |pair, far| {
            let own = pair.faces(far).map(|s| Solid::new(mesh(&s), Owner::Nobody));
            !clashes(&own, SHARED).is_empty()
        });
        assert!(apart.is_empty(), "{}: {apart:?}", apart.len());
        let together = wrong(&asked, |pair, far| {
            let report = mesh(&pair.faces(far).concat()).report();
            // two that are the same have each edge twice, which is told first
            let has_twins = report.edges.found().is_some();
            has_twins || report.shared.found().is_some() || report.crossing.found().is_some()
        });
        assert!(together.is_empty(), "{}: {together:?}", together.len());
    }
}
