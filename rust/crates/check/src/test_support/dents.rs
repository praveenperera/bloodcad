//! Bodies with dents, of which it is known how large a ball fits into two of them
//!
//! Each one is made of cells between flat faces. The boxes of cells that have no dent are its rooms, so a ball in a room of
//! one body and in a room of the other is in both. The rooms fill the body, so where no such ball is they share nothing

use std::f64::consts::PI;

use rayon::prelude::*;

use super::Dice;
use crate::place::Place;
use crate::pocket::{Side, largest_ball};
use crate::point::{Bounds, Point};

type Face = [Point; 3];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shape {
    Bar,
    Ell,
    You,
    Comb,
    /// A comb with so many teeth that one look cannot follow all of them
    Rack,
    Frame,
    /// Posts on a plate
    Posts,
    /// Any cells
    Random,
    /// A ring with flat sides
    Ring,
}

impl Shape {
    pub(crate) const ALL: [Self; 9] = [
        Self::Bar,
        Self::Ell,
        Self::You,
        Self::Comb,
        Self::Rack,
        Self::Frame,
        Self::Posts,
        Self::Random,
        Self::Ring,
    ];
}

/// How the second body lies to the first one
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Lie {
    /// Both have one outline and meet at their ends, where each leans in its own way
    Ends,
    /// Both are the same body
    Twins,
    /// As the ends, but the second one is turned a little around the way in which it moves, or by a quarter
    Turned,
    /// The second one is turned in any way
    Any,
}

impl Lie {
    pub(crate) const ALL: [Self; 4] = [Self::Ends, Self::Twins, Self::Turned, Self::Any];
}

#[derive(Clone)]
struct Cells {
    size: [usize; 3],
    is_full: Vec<bool>,
}

impl Cells {
    fn of(size: [usize; 3], is_full: impl Fn([usize; 3]) -> bool) -> Self {
        let all = (0..size[0] * size[1] * size[2])
            .map(|n| is_full([n % size[0], n / size[0] % size[1], n / size[0] / size[1]]))
            .collect();
        Self { size, is_full: all }
    }

    fn has(&self, [i, j, k]: [usize; 3]) -> bool {
        // one step below the first cell is a very large number
        i < self.size[0]
            && j < self.size[1]
            && k < self.size[2]
            && self.is_full[i + self.size[0] * (j + self.size[1] * k)]
    }

    /// Whether two cells share an edge and no other cell is beside it. Four faces then meet in it, which is a fault
    fn touch_at_edges(&self) -> bool {
        let count = self.size.iter().product();
        (0..count).any(|n: usize| {
            let cell = [
                n % self.size[0],
                n / self.size[0] % self.size[1],
                n / self.size[0] / self.size[1],
            ];
            (0..3).any(|axis| {
                let (mut u, mut v) = (cell, cell);
                u[(axis + 1) % 3] += 1;
                v[(axis + 2) % 3] += 1;
                let mut both = u;
                both[(axis + 2) % 3] += 1;
                let [a, b, c, d] = [cell, u, v, both].map(|x| self.has(x));
                (a && d && !b && !c) || (b && c && !a && !d)
            })
        })
    }

    /// The boxes of full cells that are in no larger one, from the first cell to behind the last
    fn boxes(&self) -> Vec<[[usize; 2]; 3]> {
        let ranges = |n: usize| (0..n).flat_map(move |a| (a + 1..=n).map(move |b| [a, b]));
        let mut out: Vec<[[usize; 2]; 3]> = Vec::new();
        for x in ranges(self.size[0]) {
            for y in ranges(self.size[1]) {
                for z in ranges(self.size[2]) {
                    let is_full = (x[0]..x[1])
                        .all(|i| (y[0]..y[1]).all(|j| (z[0]..z[1]).all(|k| self.has([i, j, k]))));
                    if is_full {
                        out.push([x, y, z]);
                    }
                }
            }
        }
        let holds = |a: &[[usize; 2]; 3], b: &[[usize; 2]; 3]| {
            a != b && (0..3).all(|k| a[k][0] <= b[k][0] && b[k][1] <= a[k][1])
        };
        let all = out.clone();
        out.retain(|b| !all.iter().any(|a| holds(a, b)));
        out
    }
}

/// A part of a body without dents
#[derive(Clone)]
struct Room {
    sides: Vec<Side>,
    around: Bounds,
}

impl Room {
    /// The planes and the box around flat faces
    fn new(faces: &[[Point; 4]]) -> Self {
        let sides = faces.iter().map(|&[a, b, c, _]| {
            let n = (b - a).cross(c - a).unit();
            (n, n.dot(a))
        });
        let corners = faces.iter().flatten();
        Self {
            sides: sides.collect(),
            around: corners.fold(Bounds::NOTHING, |all, &p| {
                all.join(Bounds { low: p, high: p })
            }),
        }
    }
}

/// The cells of a body and where their corners are
struct Block {
    cells: Cells,
    corners: Vec<Point>,
    /// Whether the last cell along x is beside the first one
    is_round: bool,
}

impl Block {
    fn new(cells: Cells, is_round: bool, at: impl Fn([usize; 3]) -> Point) -> Self {
        let [a, b, c] = cells.size.map(|n| n + 1);
        let corners = (0..a * b * c)
            .map(|n| at([n % a, n / a % b, n / a / b]))
            .collect();
        Self {
            cells,
            corners,
            is_round,
        }
    }

    fn corner(&self, [i, j, k]: [usize; 3]) -> Point {
        let [a, b, _] = self.cells.size.map(|n| n + 1);
        let i = if self.is_round { i % (a - 1) } else { i };
        self.corners[i + a * (j + b * k)]
    }

    /// The corners around the side of a box of cells, seen from outside
    fn side(&self, room: [[usize; 2]; 3], axis: usize, up: usize) -> [Point; 4] {
        let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
        let around = [(0, 0), (1, 0), (1, 1), (0, 1)].map(|(p, q)| {
            let mut at = [0; 3];
            at[axis] = room[axis][up];
            at[u] = room[u][p];
            at[v] = room[v][q];
            self.corner(at)
        });
        let [a, b, c, d] = around;
        if up == 1 { [a, b, c, d] } else { [a, d, c, b] }
    }

    fn faces(&self, mut is_turned: impl FnMut() -> bool) -> Vec<Face> {
        let size = self.cells.size;
        let mut out = Vec::new();
        for n in 0..size[0] * size[1] * size[2] {
            let cell = [n % size[0], n / size[0] % size[1], n / size[0] / size[1]];
            if !self.cells.has(cell) {
                continue;
            }
            for (axis, up) in (0..3).flat_map(|axis| [(axis, 0), (axis, 1)]) {
                let mut next = cell;
                next[axis] = next[axis].wrapping_add(if up == 1 { 1 } else { usize::MAX });
                if self.is_round && axis == 0 {
                    next[0] = (cell[0] + size[0] + 2 * up - 1) % size[0];
                }
                if self.cells.has(next) {
                    continue;
                }
                let [a, b, c, d] = self.side(cell.map(|i| [i, i + 1]), axis, up);
                out.extend(if is_turned() {
                    [[a, b, d], [b, c, d]]
                } else {
                    [[a, b, c], [a, c, d]]
                });
            }
        }
        out
    }

    /// The faces of each room
    fn rooms(&self) -> Vec<Vec<[Point; 4]>> {
        let boxes = if self.is_round {
            // more than one part of a ring has a dent
            let [n, ..] = self.cells.size;
            (0..n).map(|i| [[i, i + 1], [0, 1], [0, 1]]).collect()
        } else {
            self.cells.boxes()
        };
        let sides = |room| {
            (0..3)
                .flat_map(|axis| [(axis, 0), (axis, 1)])
                .map(|(axis, up)| self.side(room, axis, up))
                .collect()
        };
        boxes.into_iter().map(sides).collect()
    }
}

/// Two bodies, and the way in which the second one moves
pub(crate) struct Pair {
    faces: [Vec<Face>; 2],
    rooms: [Vec<Room>; 2],
    way: Point,
}

fn roll(r: &mut Dice, low: usize, high: usize) -> usize {
    r.between(low as f64, high as f64 + 1.0) as usize
}

fn lines(r: &mut Dice, n: usize, size: f64) -> Vec<f64> {
    let mut at = 0.0;
    let mut out = vec![0.0];
    for _ in 0..n {
        at += size * 10.0_f64.powf(r.between(-0.5, 0.5));
        out.push(at);
    }
    let middle = at / 2.0;
    out.iter().map(|x| x - middle).collect()
}

/// Which cells the lower body has. The upper one has the same, upside down
fn cells(r: &mut Dice, shape: Shape) -> Cells {
    match shape {
        Shape::Bar => Cells::of([1, 1, 1], |_| true),
        Shape::Ell => Cells::of([2, 2, 1], |[i, j, _]| i == 0 || j == 0),
        Shape::You => Cells::of([3, 2, 1], |[i, j, _]| i != 1 || j == 0),
        Shape::Comb => Cells::of([2 * roll(r, 2, 4) + 1, 2, 1], |[i, j, _]| {
            i % 2 == 0 || j == 0
        }),
        Shape::Rack => Cells::of([2 * roll(r, 18, 36) + 1, 2, 1], |[i, j, _]| {
            i % 2 == 0 || j == 0
        }),
        Shape::Frame => Cells::of([3, 3, 1], |[i, j, _]| i != 1 || j != 1),
        Shape::Posts => Cells::of([3, 2 * roll(r, 0, 1) + 1, 2], |[i, j, k]| {
            k == 0 || (i % 2 == 0 && j % 2 == 0)
        }),
        Shape::Random => {
            let mut size = || roll(r, 2, 4);
            let size = [size(), size(), 2];
            loop {
                let all: Vec<bool> = (0..32).map(|_| r.between(0.0, 1.0) < 0.6).collect();
                // the ends that meet are never empty
                let cells = Cells::of(size, |[i, j, k]| all[i + 4 * j + 16 * k] || i + j == 0);
                if !cells.touch_at_edges() {
                    break cells;
                }
            }
        }
        Shape::Ring => Cells::of([roll(r, 3, 24), 1, 1], |_| true),
    }
}

/// How a level leans: how high it is above a place
fn level(r: &mut Dice, up: f64, wide: f64) -> impl Fn(f64, f64) -> f64 + use<> {
    let lean = if r.between(0.0, 1.0) < 0.3 {
        0.0
    } else {
        10.0_f64.powf(r.between(-4.0, 0.0))
    };
    let by = lean * (1.0 / wide).min(1.0);
    let turn = r.between(0.0, 2.0 * PI);
    move |x, y| up + by * (x * turn.cos() + y * turn.sin())
}

fn any_way(r: &mut Dice) -> Point {
    let mut part = || r.between(-1.0, 1.0);
    Point::new(part(), part(), part()).unit()
}

fn turned<const N: usize>(faces: &[[Point; N]], way: Point, degrees: f64) -> Vec<[Point; N]> {
    let place = Place::turn(Point::ORIGIN, way, degrees, Point::ORIGIN);
    faces.iter().map(|f| f.map(|p| place.point(p))).collect()
}

impl Pair {
    pub(crate) fn new(r: &mut Dice, shape: Shape, lie: Lie) -> Self {
        let cells = cells(r, shape);
        let [nx, ny, nz] = cells.size;
        let size = 10.0_f64.powf(r.between(-0.5, 1.2));
        let (xs, ys) = (lines(r, nx, size), lines(r, ny, size));
        let wide = xs[nx].hypot(ys[ny]);
        let (is_round, inner) = (shape == Shape::Ring, r.between(0.3, 0.9));
        let on = |i: usize, j: usize| {
            if is_round {
                let far = if j == 0 { wide } else { inner * wide };
                let (sin, cos) = (2.0 * PI * (i % nx) as f64 / nx as f64).sin_cos();
                (far * cos, far * sin)
            } else {
                (xs[i], ys[j])
            }
        };
        let (mine, yours) = (level(r, 0.0, wide), level(r, -2.0, wide));
        let deep = r.between(3.0, 8.0);
        let lower = Block::new(cells.clone(), is_round, |[i, j, k]| {
            let (x, y) = on(i, j);
            let z = if k == nz {
                mine(x, y)
            } else {
                -deep * (nz - k) as f64
            };
            Point::new(x, y, z)
        });
        let flipped = Cells::of(cells.size, |[i, j, k]| cells.has([i, j, nz - 1 - k]));
        let upper = Block::new(flipped, is_round, |[i, j, k]| {
            let (x, y) = on(i, j);
            let z = if k == 0 {
                yours(x, y)
            } else {
                -2.0 + deep * k as f64
            };
            Point::new(x, y, z)
        });
        let is_mixed = r.between(0.0, 1.0) < 0.5;
        let mut other = Dice(r.between(0.0, 1e15) as u64);
        let first = lower.faces(|| is_mixed && other.between(0.0, 1.0) < 0.5);
        let (mut second, mut rooms) = if lie == Lie::Twins {
            (lower.faces(|| false), lower.rooms())
        } else {
            let faces = upper.faces(|| is_mixed && other.between(0.0, 1.0) < 0.5);
            (faces, upper.rooms())
        };
        let turn = match lie {
            Lie::Ends | Lie::Twins => None,
            Lie::Turned => {
                let is_quarter = r.between(0.0, 1.0) < 0.3;
                let little = 10.0_f64.powf(r.between(-3.0, 1.5));
                let degrees = if is_quarter {
                    90.0 * roll(r, 1, 3) as f64
                } else {
                    little
                };
                Some((Point::new(0.0, 0.0, 1.0), degrees))
            }
            Lie::Any => Some((any_way(r), 10.0_f64.powf(r.between(-3.0, 2.2)))),
        };
        if let Some((way, degrees)) = turn {
            second = turned(&second, way, degrees);
            rooms = rooms.iter().map(|f| turned(f, way, degrees)).collect();
        }
        let mut way = if lie == Lie::Twins {
            let is_plain = r.between(0.0, 1.0) < 0.5;
            if is_plain {
                Point::new(0.0, 0.0, 1.0)
            } else {
                any_way(r)
            }
        } else {
            Point::new(0.0, 0.0, 1.0)
        };
        let mut both = ([first, second], [lower.rooms(), rooms]);
        if r.between(0.0, 1.0) < 0.5 {
            let (around, degrees) = (any_way(r), r.between(0.0, 360.0));
            both.0 = both.0.map(|f| turned(&f, around, degrees));
            both.1 = both
                .1
                .map(|s| s.iter().map(|f| turned(f, around, degrees)).collect());
            way = Place::turn(Point::ORIGIN, around, degrees, Point::ORIGIN).point(way);
        }
        Self {
            faces: both.0,
            rooms: both.1.map(|all| all.iter().map(|f| Room::new(f)).collect()),
            way,
        }
    }

    /// The radius of a ball that is in both when the second one has moved so far. A larger one may fit beside a dent
    pub(crate) fn ball(&self, far: f64) -> f64 {
        let by = self.way * far;
        let [a, b] = &self.rooms;
        let balls = a.iter().flat_map(|p| {
            let near = b.iter().filter(move |q| {
                let (low, high) = (q.around.low + by, q.around.high + by);
                p.around.meets(Bounds { low, high })
            });
            near.map(move |q| {
                let moved = q.sides.iter().map(|&(n, level)| (n, level + n.dot(by)));
                let sides: Vec<Side> = p.sides.iter().copied().chain(moved).collect();
                largest_ball(&sides, 1e3)
                    .expect("closed rooms have a ball")
                    .1
            })
        });
        balls.fold(f64::NEG_INFINITY, f64::max)
    }

    /// How far the second one has to move until just a ball of this radius fits
    pub(crate) fn far_for(&self, radius: f64) -> Option<f64> {
        let (mut low, mut high) = (0.0, 400.0);
        if self.ball(low) < radius {
            return None;
        }
        for _ in 0..45 {
            let middle = (low + high) / 2.0;
            if self.ball(middle) >= radius {
                low = middle;
            } else {
                high = middle;
            }
        }
        Some(low)
    }

    /// The second one's way to there
    pub(crate) fn step(&self, far: f64) -> Point {
        self.way * far
    }

    /// The faces of both after a move
    pub(crate) fn faces(&self, far: f64) -> [Vec<Face>; 2] {
        let by = self.step(far);
        let [a, b] = &self.faces;
        let moved = b.iter().map(|f| f.map(|p| p + by)).collect();
        [a.clone(), moved]
    }
}

/// How far the second body goes into the first one
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Deep {
    /// They only touch
    Touch,
    /// Until a ball so many mm wide fits into both
    Ball(f64),
    /// By several mm, or all the way
    Far,
}

/// The kinds of pairs and their numbers for which something shared is found where nothing is, or not found where it is
///
/// `PAIRS` and `SEED` ask for more pairs of each kind or other ones
pub(crate) fn wrong(
    asked: &[Deep],
    is_seen: impl Fn(&Pair, f64) -> bool + Sync,
) -> Vec<(Shape, Lie, Deep, u64)> {
    let number =
        |name, usual| std::env::var(name).map_or(usual, |x| x.parse().expect("this is a number"));
    let (pairs, seed): (u64, u64) = (number("PAIRS", 8), number("SEED", 0));
    let first = seed * 1_000_000;
    let mut all = Vec::new();
    for shape in Shape::ALL {
        for lie in Lie::ALL {
            all.extend((first..first + pairs).map(|n| (shape, lie, n)));
        }
    }
    let looks: Vec<_> = all
        .into_par_iter()
        .flat_map_iter(|(shape, lie, n)| {
            let mut r = Dice(n.wrapping_mul(0x9e37_79b9_1234_5677));
            let pair = Pair::new(&mut r, shape, lie);
            let look = |&deep: &Deep| {
                let far = match deep {
                    Deep::Touch => pair.far_for(0.0).map(|far| far + 1e-9),
                    Deep::Ball(wide) => pair.far_for(wide / 2.0),
                    Deep::Far => (pair.ball(0.0) > 0.05).then_some(0.0),
                }?;
                let is_right = is_seen(&pair, far) == (deep != Deep::Touch);
                Some(((shape, lie, deep, n), is_right))
            };
            asked.iter().filter_map(look).collect::<Vec<_>>()
        })
        .collect();
    // a few posts that are turned meet nothing
    let most = asked.len() as u64 * pairs * (Shape::ALL.len() * Lie::ALL.len()) as u64;
    assert!(
        looks.len() as u64 * 10 > most * 9,
        "{} of {most}",
        looks.len()
    );
    looks.into_iter().filter(|x| !x.1).map(|x| x.0).collect()
}
