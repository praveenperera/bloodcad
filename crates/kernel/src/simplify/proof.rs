//! Shows how far a triangle is from a surface, for every point of it and not at samples

use crate::bounds::Bounds;
use crate::budget::{Limit, step};
use crate::facet::Facet;
use crate::gap::point_triangle_gap2;
use crate::ids::{Id, Table, Triangle};
use crate::tolerance::{JOIN, SPECK};
use crate::tree::{BoxTree, TreeKind};
use crate::vector::{ORIGIN, V3};

/// Old and new surface face the same way when their normals differ by less than 80 degrees
pub(super) const ALIKE: f64 = 0.17;

/// Steps that one triangle may take. Most need less than ten
const MOST_CUTS: usize = 200_000;

/// The same for each triangle of the target, as one may lie over all of them
const MOST_CUTS_EACH: usize = 20;

/// A surface to which distances are proven
pub(super) struct Target {
    pub(super) triangles: Table<Triangle, [V3; 3]>,
    pub(super) tree: BoxTree,
    /// Unit normals. Zero for a sliver, whose direction means nothing
    pub(super) normals: Table<Triangle, V3>,
    /// How far the other surface may be from each triangle
    pub(super) limits: Table<Triangle, f64>,
}

/// What a look at a whole triangle tells about its distance from a target
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Reach {
    /// Every point is this close, squared
    Within(f64),
    /// A place that is too far away, or where the look took too long
    TooFar(V3),
}

/// How a triangle is looked at
#[derive(Clone, Copy)]
pub(super) struct Look {
    /// Holds beside the limits of the target
    pub(super) limit: f64,
    /// It is too far away as well after more than this many steps
    pub(super) most_steps: usize,
}

/// Whether two faces look the same way, so that one can stand for the other. A sliver fits
/// everywhere
pub(super) fn are_alike(a: V3, b: V3) -> bool {
    a.dot(b) >= ALIKE || a == ORIGIN
}

impl Target {
    pub(super) fn new(triangles: Table<Triangle, [V3; 3]>, limit: f64) -> Self {
        let normals = triangles.map(|&t| {
            let f = Facet::new(t, 0.0);
            if f.height <= SPECK { ORIGIN } else { f.normal }
        });
        Self {
            tree: BoxTree::new(triangles.iter().map(Bounds::of).collect()),
            limits: Table::filled(triangles.len(), limit),
            normals,
            triangles,
        }
    }

    /// Enough steps for a triangle that lies over all of the target
    pub(super) fn most_steps(&self) -> usize {
        MOST_CUTS.max(MOST_CUTS_EACH * self.triangles.len())
    }

    /// The triangle closest to `p` among those that face the way of `normal`, at most `within` away
    fn below(
        &self,
        p: V3,
        normal: V3,
        within: f64,
        stack: &mut Vec<u32>,
    ) -> Result<Option<Triangle>, Limit> {
        let probe = Bounds::point(p);
        let mut best = within * within;
        let mut out = None;
        stack.clear();
        stack.push(0);
        while let Some(i) = stack.pop() {
            step(1)?;
            let node = &self.tree.nodes[i as usize];
            if node.bounds.gap2(probe) > best {
                continue;
            }
            match node.kind {
                TreeKind::Leaf { first, count } => {
                    for &k in &self.tree.order[TreeKind::leaf(first, count)] {
                        let f = Triangle::new(k as usize);
                        if !are_alike(normal, self.normals[f])
                            || self.tree.boxes[f.row()].gap2(probe) > best
                        {
                            continue;
                        }
                        let d = point_triangle_gap2(p, self.triangles[f]);
                        // of equally near ones the first, whatever the order in the tree
                        if d < best || d == best && out.is_none_or(|o| f < o) {
                            best = d;
                            out = Some(f);
                        }
                    }
                }
                TreeKind::Branch { right } => {
                    let gap = |i: u32| self.tree.nodes[i as usize].bounds.gap2(probe);
                    // the nearer half first
                    stack.extend(if gap(i + 1) <= gap(right) {
                        [right, i + 1]
                    } else {
                        [i + 1, right]
                    });
                }
            }
        }
        Ok(out)
    }

    /// Shows that every point of a triangle is close to the target, and how close
    ///
    /// `known` is a squared distance that the caller has shown to occur, so anything below it needs
    /// no closer look. It grows with what is found here
    pub(super) fn reach_of(
        &self,
        t: [V3; 3],
        normal: V3,
        look: Look,
        known: &mut f64,
        stack: &mut Vec<u32>,
    ) -> Result<Reach, Limit> {
        let mut far = 0f64;
        let mut work = vec![t];
        let (mut inner, mut next): (Vec<[V3; 3]>, Vec<[V3; 3]>) = (Vec::new(), Vec::new());
        let mut steps = 0;
        while let Some(q) = work.pop() {
            let middle = (q[0] + q[1] + q[2]) * (1.0 / 3.0);
            steps += 1;
            if steps > look.most_steps {
                return Ok(Reach::TooFar(middle));
            }
            let Some(f) = self.below(middle, normal, look.limit, stack)? else {
                return Ok(Reach::TooFar(middle));
            };
            let on = self.triangles[f];
            let room = look.limit.min(self.limits[f]);
            // one place that is too far away settles it. Everything else is a matter of finer
            // pieces
            let least = point_triangle_gap2(middle, on);
            if least > room * room {
                return Ok(Reach::TooFar(middle));
            }
            *known = known.max(least);
            let gap = farthest_corner(q, on);
            if gap <= known.min(room * room) {
                far = far.max(gap);
                continue;
            }
            // a large triangle would come apart into splinters, each of which meets many of the
            // target
            if longest_side(q) > 3.0 * longest_side(on) {
                work.extend(halves(q));
                continue;
            }
            // the part right over the other triangle is as far away as its corners, and the rest
            // goes on
            inner.clear();
            inner.push(q);
            let outside = work.len();
            for e in 0..3 {
                let way = (on[(e + 1) % 3] - on[e]).cross(self.normals[f]).unit();
                next.clear();
                for &part in &inner {
                    cut_triangle(part, on[e], way, &mut next, &mut work);
                }
                std::mem::swap(&mut inner, &mut next);
            }
            let is_whole = work.len() == outside + 1 && inner.is_empty()
                || work.len() == outside && inner.len() == 1;
            if is_whole {
                work.truncate(outside);
                if gap <= room * room {
                    far = far.max(gap);
                } else if longest_side(q) < SPECK {
                    return Ok(Reach::TooFar(middle));
                } else {
                    work.extend(halves(q));
                }
                continue;
            }
            for &part in &inner {
                let gap = farthest_corner(part, on);
                // part of it can be closer to the next triangle, as in a corner
                if gap > room * room {
                    work.push(part);
                } else {
                    far = far.max(gap);
                }
            }
        }
        Ok(Reach::Within(far))
    }
}

/// The largest squared distance of a corner from a triangle
fn farthest_corner(piece: [V3; 3], on: [V3; 3]) -> f64 {
    let [a, b, c] = piece.map(|p| point_triangle_gap2(p, on));
    a.max(b).max(c)
}

/// Cuts a triangle along a plane into at most three, behind and in front of it
fn cut_triangle(
    t: [V3; 3],
    on: V3,
    normal: V3,
    behind: &mut Vec<[V3; 3]>,
    front: &mut Vec<[V3; 3]>,
) {
    let h = t.map(|p| (p - on).dot(normal));
    if h.iter().all(|&h| h <= JOIN) {
        behind.push(t);
        return;
    }
    if h.iter().all(|&h| h >= -JOIN) {
        front.push(t);
        return;
    }
    // the corner that lies alone on its side
    let is_front = h.map(|h| h > 0.0);
    let lone = if is_front[0] == is_front[1] {
        2
    } else if is_front[1] == is_front[2] {
        0
    } else {
        1
    };
    let [a, b, c] = [0, 1, 2].map(|k| t[(lone + k) % 3]);
    let [i, j, k] = [0, 1, 2].map(|k| h[(lone + k) % 3]);
    let ab = a + (b - a) * (i / (i - j));
    let ac = a + (c - a) * (i / (i - k));
    let (tips, bases) = if i > 0.0 {
        (front, behind)
    } else {
        (behind, front)
    };
    tips.push([a, ab, ac]);
    bases.extend([[ab, b, c], [ab, c, ac]]);
}

fn longest_side(t: [V3; 3]) -> f64 {
    let [a, b, c] = [t[1] - t[0], t[2] - t[1], t[0] - t[2]].map(V3::len);
    a.max(b).max(c)
}

/// Cuts a triangle in two, across its longest side
fn halves(t: [V3; 3]) -> [[V3; 3]; 2] {
    let longest = longest_side(t);
    let k = if (t[1] - t[0]).len() == longest {
        0
    } else if (t[2] - t[1]).len() == longest {
        1
    } else {
        2
    };
    let [a, b, c] = [0, 1, 2].map(|i| t[(k + i) % 3]);
    let middle = (a + b) * 0.5;
    [[a, middle, c], [middle, b, c]]
}
