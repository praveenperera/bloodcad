//! Families of parts made in many steps whose faces lie on faces of earlier steps
//!
//! All of them have an exact volume, area and number of shells, taken from the cells of a grid

use feruscad_kernel::{
    Affine, BoxPosition, RoundOptions, ShapeError, ShapeErrorKind, Solid, Tolerance, V3, block,
    cylinder, v3,
};

use crate::cases::block_at;
use crate::dice::Dice;

/// A family of such parts
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Array {
    /// A room cut into a block, and pockets that end at its sides and at its floor
    Pockets,
    /// Posts and ribs that stand in a room and touch its sides
    Bosses,
    /// Round holes that end at the floor of a room and touch its sides
    Bores,
    /// Blocks joined, cut and kept in any order
    Blocks,
}

impl Array {
    /// All of them
    pub const ALL: [Self; 4] = [Self::Pockets, Self::Bosses, Self::Bores, Self::Blocks];

    /// The word for it on the command line
    pub fn name(self) -> &'static str {
        match self {
            Self::Pockets => "pockets",
            Self::Bosses => "bosses",
            Self::Bores => "bores",
            Self::Blocks => "blocks",
        }
    }
}

/// The lines of one axis: a line outside, the low side, start and end of `count` cells, the high
/// side and another line outside
#[derive(Clone, Copy, Debug)]
struct Ruler {
    size: f64,
    wall: f64,
    gap: f64,
    count: usize,
}

/// The three ways to measure a line agree up to rounding, as in models that measure from either
/// side or from the middle
#[derive(Clone, Copy, Debug)]
enum MeasuredFrom {
    Low,
    High,
    Middle,
}

impl MeasuredFrom {
    fn some(d: &mut Dice) -> Self {
        [Self::Low, Self::High, Self::Middle][d.row(3)]
    }
}

impl Ruler {
    fn some(d: &mut Dice, count: usize) -> Self {
        let size = 0.1 * (200 + d.pick(2300)) as f64;
        let wall = (0.1 * (5 + d.pick(60)) as f64).min(size / 5.0);
        let gap = (0.1 * (4 + d.pick(50)) as f64).min(size / (3.0 * count as f64));
        Self {
            size,
            wall,
            gap,
            count,
        }
    }

    fn lines(&self) -> usize {
        2 * self.count + 4
    }

    fn cell(&self) -> f64 {
        (self.size - 2.0 * self.wall - (self.count as f64 - 1.0) * self.gap) / self.count as f64
    }

    /// Where a line lies
    fn at(&self, line: usize, way: MeasuredFrom) -> f64 {
        let last = self.lines() - 1;
        match line {
            0 => return -self.size / 2.0 - 1.0,
            1 => return -self.size / 2.0,
            _ if line == last - 1 => return self.size / 2.0,
            _ if line == last => return self.size / 2.0 + 1.0,
            _ => {}
        }
        let k = (line / 2 - 1) as f64;
        let ends = line % 2 == 1;
        let cell = self.cell();
        let inner = self.size - 2.0 * self.wall;
        let pitch = cell + self.gap;
        let n = self.count as f64;
        match way {
            MeasuredFrom::Low => -inner / 2.0 + k * pitch + if ends { cell } else { 0.0 },
            MeasuredFrom::High => {
                inner / 2.0 - (n - 1.0 - k) * pitch - if ends { 0.0 } else { cell }
            }
            MeasuredFrom::Middle => {
                (k - (n - 1.0) / 2.0) * pitch + if ends { cell / 2.0 } else { -cell / 2.0 }
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Act {
    Add,
    Remove,
    /// Only what lies in the block stays
    Keep,
}

/// A block between lines of the three rulers
#[derive(Clone, Copy, Debug)]
struct Brick {
    low: [usize; 3],
    high: [usize; 3],
}

impl Brick {
    /// Whether it is a round bar in the solid
    fn is_round(&self, family: Array) -> bool {
        family == Array::Bores && self.low[2] == 2
    }
}

/// Blocks that are joined first, and then added to the part, cut from it or kept
#[derive(Clone, Debug)]
struct Step {
    act: Act,
    bricks: Vec<Brick>,
}

/// How to make a part
#[derive(Clone, Debug)]
pub struct Plan {
    rulers: [Ruler; 3],
    steps: Vec<Step>,
    around: Affine,
}

fn shuffle(d: &mut Dice, bricks: &mut [Brick]) {
    for i in 1..bricks.len() {
        bricks.swap(i, d.row(i + 1));
    }
}

/// Takes the first brick, and sometimes some more
fn handful(d: &mut Dice, from: &mut Vec<Brick>) -> Vec<Brick> {
    let some = if d.one_in(2) { 1 } else { 1 + d.row(5) };
    let rest = from.split_off(some.min(from.len()));
    std::mem::replace(from, rest)
}

impl Plan {
    /// The plan of a seed
    pub fn new(family: Array, seed: u64) -> Self {
        let mut d = Dice::new(seed);
        let (nx, ny) = if family == Array::Blocks {
            (2, 2)
        } else {
            let nx = 1 + d.row(6);
            (nx, 1 + d.row(6))
        };
        let rulers = [nx, ny, 2].map(|n| Ruler::some(&mut d, n));
        let around = match d.pick(3) {
            0 => Affine::IDENTITY,
            1 => Affine::turn_z(d.between(0.0, 360.0)),
            _ => d.place(50.0),
        };
        let [x, y, z] = rulers.map(|r| r.lines() - 1);
        let whole = Brick {
            low: [1, 1, 1],
            high: [x - 1, y - 1, z - 1],
        };
        let mut steps = vec![Step {
            act: Act::Add,
            bricks: vec![whole],
        }];
        // the floor of the room lies on one of the lines above the lowest cell
        let floor = 3 + d.row(3);
        let room = Brick {
            low: [2, 2, floor],
            high: [x - 2, y - 2, z],
        };
        let mut parts: Vec<Brick> = Vec::new();
        match family {
            Array::Blocks => {
                for _ in 0..2 + d.pick(6) {
                    let mut b = Brick {
                        low: [0; 3],
                        high: [0; 3],
                    };
                    for (a, r) in rulers.iter().enumerate() {
                        let lines = r.lines();
                        b.low[a] = d.row(lines - 1);
                        b.high[a] = b.low[a] + 1 + d.row(lines - 1 - b.low[a]);
                    }
                    parts.push(b);
                }
                while !parts.is_empty() {
                    let act = match d.pick(9) {
                        0 => Act::Keep,
                        1..=4 => Act::Add,
                        _ => Act::Remove,
                    };
                    steps.push(Step {
                        act,
                        bricks: handful(&mut d, &mut parts),
                    });
                }
            }
            Array::Pockets | Array::Bores => {
                let remove = |bricks| Step {
                    act: Act::Remove,
                    bricks,
                };
                // where the tools end above: at the floor of the room, inside the room, at its top
                // or over it
                let top = floor + d.row(z - floor + 1);
                for i in 0..nx {
                    for j in 0..ny {
                        if !d.one_in(6) {
                            parts.push(Brick {
                                low: [2 + 2 * i, 2 + 2 * j, 2],
                                high: [3 + 2 * i, 3 + 2 * j, top],
                            });
                        }
                    }
                }
                // the room comes first, last or somewhere between
                let first = d.pick(3);
                if first == 2 {
                    parts.push(room);
                }
                shuffle(&mut d, &mut parts);
                if first == 0 {
                    steps.push(remove(vec![room]));
                }
                if first == 1 {
                    parts.push(room);
                }
                if !parts.is_empty() && d.one_in(3) {
                    steps.push(remove(parts));
                } else {
                    while !parts.is_empty() {
                        steps.push(remove(handful(&mut d, &mut parts)));
                    }
                }
            }
            Array::Bosses => {
                steps.push(Step {
                    act: Act::Remove,
                    bricks: vec![room],
                });
                for _ in 0..1 + d.pick(8) {
                    // posts fill cells, ribs go from side to side
                    let i = 2 + d.row(x - 3);
                    let j = 2 + d.row(y - 3);
                    let top = floor + 1 + d.row(z - floor);
                    let (low, high) = match d.pick(3) {
                        0 => ([2, j, floor], [x - 2, j + 1, top]),
                        1 => ([i, 2, floor], [i + 1, y - 2, top]),
                        _ => ([i, j, floor], [i + 1, j + 1, top]),
                    };
                    parts.push(Brick { low, high });
                }
                while !parts.is_empty() {
                    steps.push(Step {
                        act: Act::Add,
                        bricks: handful(&mut d, &mut parts),
                    });
                }
            }
        }
        Self {
            rulers,
            steps,
            around,
        }
    }

    /// How many steps make the part
    pub fn len(&self) -> usize {
        self.steps.len()
    }

    /// Whether there is nothing to do, which no family plans
    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }

    fn shape(&self, b: &Brick, family: Array, d: &mut Dice) -> Result<Solid, ShapeError> {
        let mut low = [0.0; 3];
        let mut high = [0.0; 3];
        for (a, r) in self.rulers.iter().enumerate() {
            low[a] = r.at(b.low[a], MeasuredFrom::some(d));
            high[a] = r.at(b.high[a], MeasuredFrom::some(d));
        }
        let point = |[x, y, z]: [f64; 3]| v3(x, y, z);
        let (from, to) = (point(low), point(high));
        let size: V3 = to - from;
        let middle = (from + to) * 0.5;
        let made = if b.is_round(family) {
            let options = RoundOptions {
                tolerance: Tolerance::new(0.05, 20.0)?,
                ..RoundOptions::default()
            };
            cylinder(size.x.min(size.y) / 2.0, size.z, options)?
                .moved(Affine::shift(v3(middle.x, middle.y, from.z)))?
        } else if d.one_in(2) {
            block_at(size, middle)?
        } else {
            block(size, BoxPosition::Corner(from))?
        };
        made.moved(self.around)
    }

    /// Makes the part. `None` when nothing is left
    pub fn solid(&self, family: Array, seed: u64) -> Result<Option<Solid>, ShapeError> {
        let mut d = Dice::new(seed ^ 0xa11a);
        let mut part: Option<Solid> = None;
        for step in &self.steps {
            let mut row = step
                .bricks
                .iter()
                .map(|b| self.shape(b, family, &mut d))
                .collect::<Result<Vec<_>, _>>()?;
            while row.len() > 1 {
                row = row
                    .chunks(2)
                    .map(|pair| match pair {
                        [a, b] => a.union(b),
                        rest => Ok(rest[0].clone()),
                    })
                    .collect::<Result<_, _>>()?;
            }
            let tool = &row[0];
            part = match (part, step.act) {
                (None, Act::Add) => Some(tool.clone()),
                (None, Act::Remove | Act::Keep) => None,
                (Some(s), Act::Add) => Some(s.union(tool)?),
                (Some(s), Act::Remove) => some_left(s.cut(tool))?,
                (Some(s), Act::Keep) => some_left(s.intersect(tool))?,
            };
        }
        Ok(part)
    }

    fn cells(&self) -> Cells {
        let count = self.rulers.map(|r| r.lines() + 1);
        let mut c = Cells {
            count,
            full: vec![false; count.iter().product()],
        };
        for step in &self.steps {
            for at in c.places() {
                // cell `i` lies between line `i - 1` and line `i`
                let inside = step
                    .bricks
                    .iter()
                    .any(|b| (0..3).all(|a| at[a] > b.low[a] && at[a] <= b.high[a]));
                let i = c.index(at);
                c.full[i] = match step.act {
                    Act::Add => c.full[i] || inside,
                    Act::Remove => c.full[i] && !inside,
                    Act::Keep => c.full[i] && inside,
                };
            }
        }
        c
    }

    fn measure(&self, family: Array) -> Result<Measure, ShapeError> {
        // round holes are added to the measure of the part without them
        let square = Self {
            steps: self
                .steps
                .iter()
                .map(|s| Step {
                    act: s.act,
                    bricks: s
                        .bricks
                        .iter()
                        .filter(|b| !b.is_round(family))
                        .copied()
                        .collect(),
                })
                .filter(|s| !s.bricks.is_empty())
                .collect(),
            ..self.clone()
        };
        let c = square.cells();
        let wide = |a: usize, i: usize| {
            if i == 0 || i == c.count[a] - 1 {
                0.0
            } else {
                let r = &self.rulers[a];
                r.at(i, MeasuredFrom::Low) - r.at(i - 1, MeasuredFrom::Low)
            }
        };
        let mut volume = 0.0;
        let mut area = 0.0;
        let mut clear = true;
        for at in c.places() {
            let size = [0, 1, 2].map(|a| wide(a, at[a]));
            let full = c.full[c.index(at)];
            if full {
                volume += size[0] * size[1] * size[2];
            }
            for a in 0..3 {
                if at[a] + 1 == c.count[a] {
                    continue;
                }
                let mut next = at;
                next[a] += 1;
                if c.full[c.index(next)] != full {
                    area += size[(a + 1) % 3] * size[(a + 2) % 3];
                }
            }
            clear &= !((0..3).all(|a| at[a] + 1 < c.count[a]) && c.is_pinched(at));
        }
        for b in self.steps.iter().flat_map(|s| &s.bricks) {
            if !b.is_round(family) {
                continue;
            }
            let bar = self.shape(b, family, &mut Dice::new(0))?;
            let up = |line: usize| self.rulers[2].at(line, MeasuredFrom::Low);
            let height = up(b.high[2]) - up(b.low[2]);
            let base = bar.volume() / height;
            // the room starts at or below the top of the hole
            let deep = up(square.steps[1].bricks[0].low[2]) - up(b.low[2]);
            volume -= base * deep;
            area += (bar.area() - 2.0 * base) * deep / height;
        }
        Ok(Measure {
            volume,
            area,
            shells: clear.then(|| c.pieces()),
        })
    }
}

fn some_left(made: Result<Solid, ShapeError>) -> Result<Option<Solid>, ShapeError> {
    match made {
        Ok(s) => Ok(Some(s)),
        Err(e) if e.kind == ShapeErrorKind::Nothing => Ok(None),
        Err(e) => Err(e),
    }
}

/// What a part has to measure. `shells` is `None` where cells meet at nothing but an edge or a
/// corner, since both answers are right there
struct Measure {
    volume: f64,
    area: f64,
    shells: Option<usize>,
}

/// The cells of a plan, with a layer outside the rulers so that every surface has two sides
struct Cells {
    count: [usize; 3],
    full: Vec<bool>,
}

impl Cells {
    fn index(&self, at: [usize; 3]) -> usize {
        (at[2] * self.count[1] + at[1]) * self.count[0] + at[0]
    }

    /// The places of all cells in the order of their numbers
    fn places(&self) -> impl Iterator<Item = [usize; 3]> + use<> {
        let [nx, ny, nz] = self.count;
        (0..nz).flat_map(move |z| (0..ny).flat_map(move |y| (0..nx).map(move |x| [x, y, z])))
    }

    /// Whether the 8 cells around the high corner of a cell meet at nothing but an edge or a corner
    fn is_pinched(&self, at: [usize; 3]) -> bool {
        // the 8 cells fall into full and empty groups that share faces. A plain surface has one of
        // each at most
        let full: [bool; 8] = std::array::from_fn(|i| {
            self.full[self.index([at[0] + i % 2, at[1] + i / 2 % 2, at[2] + i / 4])]
        });
        let mut seen = [false; 8];
        let mut groups = [0; 2];
        for i in 0..8 {
            if seen[i] {
                continue;
            }
            groups[usize::from(full[i])] += 1;
            seen[i] = true;
            let mut stack = vec![i];
            while let Some(k) = stack.pop() {
                for n in [k ^ 1, k ^ 2, k ^ 4] {
                    if !seen[n] && full[n] == full[i] {
                        seen[n] = true;
                        stack.push(n);
                    }
                }
            }
        }
        groups.iter().any(|&g| g > 1)
    }

    /// The number of closed surfaces. Every full or empty group of cells but the space around has
    /// one outside
    fn pieces(&self) -> usize {
        let mut seen = vec![false; self.full.len()];
        let mut groups = 0;
        for start in self.places() {
            let first = self.index(start);
            if seen[first] {
                continue;
            }
            groups += 1;
            seen[first] = true;
            let mut stack = vec![start];
            while let Some(at) = stack.pop() {
                for a in 0..3 {
                    for up in [false, true] {
                        let mut next = at;
                        next[a] = match up {
                            true if at[a] + 1 < self.count[a] => at[a] + 1,
                            false if at[a] > 0 => at[a] - 1,
                            _ => continue,
                        };
                        let i = self.index(next);
                        if !seen[i] && self.full[i] == self.full[first] {
                            seen[i] = true;
                            stack.push(next);
                        }
                    }
                }
            }
        }
        groups - 1
    }
}

/// What is wrong with a part
#[derive(Clone, Debug, Default)]
pub struct ArrayVerdict {
    /// What does not measure up
    pub faults: Vec<String>,
    /// Whether a Boolean refused
    pub refused: bool,
    /// Whether the number of its shells is sure
    pub counted: bool,
    /// How many steps made it
    pub steps: usize,
    /// The error of the area over the size of the part, so about how far its largest face moved
    pub moved: f64,
}

/// How far cleaning may move a corner, in mm. A skin or a missing face is thousands of times more
const SPECK: f64 = 2e-5;

/// Makes the part of a seed and measures it
pub fn array_judge(family: Array, seed: u64) -> ArrayVerdict {
    let plan = Plan::new(family, seed);
    let mut v = ArrayVerdict {
        steps: plan.len(),
        ..ArrayVerdict::default()
    };
    let Ok(want) = plan.measure(family) else {
        v.faults.push("not built".into());
        return v;
    };
    match plan.solid(family, seed) {
        Err(_) => v.refused = true,
        Ok(None) => {
            if want.volume > 0.0 {
                v.faults.push("nothing left".into());
            }
        }
        Ok(Some(s)) => {
            let size = s.bounds().size().len();
            let volume = s.volume() - want.volume;
            let area = s.area() - want.area;
            v.moved = area.abs() / size;
            if volume.abs() > SPECK * size * size {
                v.faults.push(format!("volume {volume}"));
            }
            if v.moved > SPECK {
                v.faults.push(format!("area {area}"));
            }
            if let Some(n) = want.shells {
                v.counted = true;
                let shells = s.shell_count();
                if shells != n {
                    v.faults.push(format!("{shells} shells instead of {n}"));
                }
            }
            if s.to_mesh().to_solid().is_err() {
                v.faults.push("open".into());
            }
        }
    }
    v
}

#[cfg(test)]
mod tests;
