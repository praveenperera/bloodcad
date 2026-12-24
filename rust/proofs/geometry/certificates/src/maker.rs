//! Makes certificates from finished parts. Nothing here has to be right for a yes to be right

use bloodcad_kernel::{V3, v3};

use crate::checker::read::{More, Step};
use crate::checker::{Certificate, Mesh, steps_of};
use crate::hull::{Hulls, parted};
use crate::space::{Piece, STEPS, Space};
use crate::ways::{steps_near, surfaces, way_out};
use crate::write::bytes;

/// Pieces with so many corners together are looked at closely. Larger ones are only parted by their boxes
const CLOSE_LOOK: usize = 96;

/// After so many lies a forged certificate has one for whole pieces, as parts deep in each other need a lie for nearly each
/// pair of triangles
const FORGED: usize = 2000;

/// Why there is no certificate. This is no verdict about the parts
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NotMade {
    /// These two triangles are about so far apart, which is less than asked for
    TooClose {
        /// Numbers of the triangles in either part
        facets: [usize; 2],
        /// In mm
        gap: f64,
    },
    /// A surface around this place is closed in by the other part, or its way out was not found
    NoWayOut(V3),
    /// A part has nothing in it, or a corner is no number or too far away
    BadPart,
}

/// A certificate that the parts are at least so many mm apart
///
/// # Errors
///
/// When none was found
pub fn apart(a: &Mesh, b: &Mesh, gap: f64) -> Result<Vec<u8>, NotMade> {
    make(a, b, [0; 3], steps_for(gap), Honesty::Strict).map(|c| bytes(&c))
}

/// The checker rounds the gap up to the step after it
fn steps_for(gap: f64) -> i64 {
    (gap * STEPS).floor() as i64 + 1
}

/// Whether the maker stops where it cannot show something
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Honesty {
    Strict,
    /// Writes down a direction or a way that is wrong, and goes on
    Forging,
}

/// A certificate for a claim that may be false. All in it is right but for the places where nothing right is to be had
#[must_use]
pub fn forged(a: &Mesh, b: &Mesh, gap: f64, by: [i64; 3]) -> Option<Certificate> {
    make(a, b, by, steps_for(gap), Honesty::Forging).ok()
}

/// A certificate that no ball of this width fits into both parts, so that they only touch. It moves the first part by nearly
/// the width in one of 26 directions
///
/// # Errors
///
/// When no such move frees it, with what was in the way of the last one
pub fn touch(a: &Mesh, b: &Mesh, width: f64) -> Result<Vec<u8>, NotMade> {
    let mut last = NotMade::BadPart;
    for z in [1.0, -1.0, 0.0] {
        for x in [0.0, 1.0, -1.0] {
            for y in [0.0, 1.0, -1.0] {
                let way = v3(x, y, z);
                if way.len() == 0.0 {
                    continue;
                }
                let by = steps_near(way * (width * (1.0 - 1e-6) / way.len()));
                match make(a, b, by, 1, Honesty::Strict) {
                    Ok(c) => return Ok(bytes(&c)),
                    Err(no) => last = no,
                }
            }
        }
    }
    Err(last)
}

/// Corners and triangles as the checker sees them
type Steps = (Vec<[i64; 3]>, Vec<[u32; 3]>);

fn in_steps(mesh: &Mesh, by: [i64; 3]) -> Option<Steps> {
    let corners = mesh
        .corners
        .iter()
        .map(|&[x, y, z]| {
            let [x, y, z] = [steps_of(x)?, steps_of(y)?, steps_of(z)?];
            Some([x + by[0], y + by[1], z + by[2]])
        })
        .collect::<Option<Vec<_>>>()?;
    let is_there = |k: &u32| (*k as usize) < corners.len();
    let is_whole = !mesh.facets.is_empty() && mesh.facets.iter().flatten().all(is_there);
    is_whole.then(|| (corners, mesh.facets.clone()))
}

fn make(
    a: &Mesh,
    b: &Mesh,
    by: [i64; 3],
    gap: i64,
    honesty: Honesty,
) -> Result<Certificate, NotMade> {
    let bad = NotMade::BadPart;
    let (first, second) = (in_steps(a, by).ok_or(bad)?, in_steps(b, [0; 3]).ok_or(bad)?);
    // a little more than asked for, as directions are rounded
    let need = (gap as f64 + 8.0) / STEPS;
    let (tops, whole) = ([top_of(&first.0), top_of(&second.0)], [&first, &second]);
    let sizes = whole.map(|(corners, facets)| (corners.len(), facets.len()));
    let other = Space::new(second.0.clone(), second.1.clone());
    let first = with_ways(first, &other, tops[1], need, honesty)?;
    let (first, first_order) = (Space::new(first.0, first.1), sizes[0]);
    let second = with_ways(second, &first, tops[0], need, honesty)?;
    let second = Space::new(second.0, second.1);
    let mut walk = Walk {
        first: &first,
        second: &second,
        gap,
        need,
        honesty,
        steps: Vec::new(),
        lies: 0,
    };
    walk.go(first.whole(), second.whole())?;
    let steps = walk.steps;
    let more = |space: Space, (corners, facets): (usize, usize), top: i64| More {
        order: order_of(&space, top),
        corners: space.steps[corners..].to_vec(),
        facets: space.facets[facets..].to_vec(),
        row: space.row,
    };
    Ok(Certificate {
        by,
        first: more(first, first_order, tops[1]),
        second: more(second, sizes[1], tops[0]),
        steps,
    })
}

fn top_of(corners: &[[i64; 3]]) -> i64 {
    corners.iter().map(|c| c[2]).max().unwrap_or(i64::MIN)
}

/// Adds a way out for each surface that does not reach above the other part
fn with_ways(
    (mut corners, mut facets): Steps,
    other: &Space,
    top: i64,
    need: f64,
    honesty: Honesty,
) -> Result<Steps, NotMade> {
    let places: Vec<V3> = corners
        .iter()
        .map(|&[x, y, z]| v3(x as f64, y as f64, z as f64) * (1.0 / STEPS))
        .collect();
    for surface in surfaces(corners.len(), &facets) {
        if surface.iter().any(|&k| corners[k as usize][2] > top) {
            continue;
        }
        let some = places[surface[0] as usize];
        let high = top as f64 / STEPS;
        let way = way_out(
            &places,
            &surface,
            other,
            high,
            need,
            honesty == Honesty::Strict,
        );
        let (mut from, way) = match honesty {
            Honesty::Strict => way.ok_or(NotMade::NoWayOut(some))?,
            Honesty::Forging => {
                way.unwrap_or_else(|| (surface[0], vec![v3(some.x, some.y, high + 1.0)]))
            }
        };
        for p in way {
            let to = corners.len() as u32;
            corners.push(steps_near(p));
            facets.push([from, to, to]);
            from = to;
        }
    }
    Ok((corners, facets))
}

/// The triangles from those above `top` on, neighbor by neighbor
fn order_of(space: &Space, top: i64) -> Vec<u32> {
    let mut at: Vec<Vec<u32>> = vec![Vec::new(); space.steps.len()];
    for (t, f) in space.facets.iter().enumerate() {
        for &k in f {
            at[k as usize].push(t as u32);
        }
    }
    let mut next: Vec<u32> = (0..space.steps.len() as u32)
        .filter(|&k| space.steps[k as usize][2] > top)
        .collect();
    let mut is_done = vec![false; space.facets.len()];
    let mut order = Vec::with_capacity(space.facets.len());
    while let Some(k) = next.pop() {
        for t in std::mem::take(&mut at[k as usize]) {
            if !std::mem::replace(&mut is_done[t as usize], true) {
                order.push(t);
                next.extend(space.facets[t as usize]);
            }
        }
    }
    order
}

/// Makes the steps that the checker follows
struct Walk<'a> {
    first: &'a Space,
    second: &'a Space,
    gap: i64,
    need: f64,
    honesty: Honesty,
    steps: Vec<Step>,
    lies: usize,
}

impl Walk<'_> {
    fn go(&mut self, a: Piece, b: Piece) -> Result<(), NotMade> {
        let (around, other) = (self.first.boxes[a.number], self.second.boxes[b.number]);
        let way = around.way_to(other);
        if way.len() >= self.need && self.part(a, b, way) {
            return Ok(());
        }
        if self.honesty == Honesty::Forging && self.lies > FORGED {
            self.lie();
            return Ok(());
        }
        let is_last = a.count() == 1 && b.count() == 1;
        if is_last || 3 * (a.count() + b.count()) <= CLOSE_LOOK {
            let corners = |s: &Space, p: Piece| s.corners(p).collect::<Vec<_>>();
            let found = parted(&corners(self.first, a), &corners(self.second, b), self.need);
            if let Hulls::Parted(way) = found
                && self.part(a, b, way)
            {
                return Ok(());
            }
            if is_last && self.part(a, b, self.best_axis(a, b)) {
                return Ok(());
            }
            if is_last && self.honesty == Honesty::Forging {
                self.lie();
                return Ok(());
            }
            if is_last {
                return Err(NotMade::TooClose {
                    facets: [
                        self.first.row[a.first] as usize,
                        self.second.row[b.first] as usize,
                    ],
                    gap: match found {
                        Hulls::TooClose(gap) => gap,
                        Hulls::Parted(_) => self.need,
                    },
                });
            }
        }
        // the checker goes on with the later half
        if b.count() == 1 || (a.count() > 1 && around.size() >= other.size()) {
            self.steps.push(Step::HalveFirst);
            let [early, late] = a.halves();
            self.go(late, b)?;
            self.go(early, b)
        } else {
            self.steps.push(Step::HalveSecond);
            let [early, late] = b.halves();
            self.go(a, late)?;
            self.go(a, early)
        }
    }

    /// The direction across a side, or across a pair of edges, in which two triangles are farthest apart. The search of the
    /// hulls takes a bad one now and then where faces are nearly parallel
    fn best_axis(&self, a: Piece, b: Piece) -> V3 {
        let [p, q] = [(self.first, a), (self.second, b)]
            .map(|(s, piece)| s.corners(piece).collect::<Vec<V3>>());
        let edges = |t: &[V3]| [t[1] - t[0], t[2] - t[1], t[0] - t[2]];
        let (e, f) = (edges(&p), edges(&q));
        let crossed = e.iter().flat_map(|e| f.iter().map(|f| e.cross(*f)));
        let sides = [e[0].cross(e[1]), f[0].cross(f[1])];
        let reach = |way: V3| {
            let far = |t: &[V3]| t.iter().map(|c| c.dot(way)).fold(f64::MIN, f64::max);
            let near = q.iter().map(|c| c.dot(way)).fold(f64::MAX, f64::min);
            near - far(&p)
        };
        sides
            .into_iter()
            .chain(crossed)
            .filter(|n| n.len() > 0.0)
            .flat_map(|n| [n.unit(), n.unit() * -1.0])
            .max_by(|a, b| reach(*a).total_cmp(&reach(*b)))
            .unwrap_or(v3(0.0, 0.0, 1.0))
    }

    fn lie(&mut self) {
        self.lies += 1;
        self.steps.push(Step::Parted {
            way: [0, 0, i64::from(i16::MAX)],
            long: i64::from(i16::MAX),
        });
    }

    /// Adds a direction when it shows enough, in the numbers of the checker. A short one when that will do
    fn part(&mut self, a: Piece, b: Piece, way: V3) -> bool {
        let most = way.x.abs().max(way.y.abs()).max(way.z.abs());
        for size in [f64::from(i16::MAX), f64::from(i32::MAX)] {
            let n = [way.x, way.y, way.z].map(|x| (x * (size / most)).round() as i64);
            let squares: u128 = n.iter().map(|&x| u128::from(x.unsigned_abs()).pow(2)).sum();
            let floor = squares.isqrt();
            let long = i64::try_from(floor + u128::from(floor * floor < squares))
                .expect("a length has 32 bits");
            let blur: i128 = n.iter().map(|&x| i128::from(x.abs())).sum();
            let near = reach(self.first, a, n).max();
            let far = reach(self.second, b, n).min();
            let (Some(near), Some(far)) = (near, far) else {
                return false;
            };
            if far - near >= i128::from(self.gap) * i128::from(long) + blur {
                self.steps.push(Step::Parted { way: n, long });
                return true;
            }
        }
        false
    }
}

fn reach(space: &Space, piece: Piece, n: [i64; 3]) -> impl Iterator<Item = i128> + '_ {
    space.numbers(piece).map(move |k| {
        let c = space.steps[k];
        (0..3).map(|i| i128::from(n[i]) * i128::from(c[i])).sum()
    })
}
