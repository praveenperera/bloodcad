//! Runs of Booleans on one part
//!
//! The kernel leaves out what cannot meet a tool, and what it knows to be clean from the Boolean
//! before. Here each step runs a second time without any of that, and both have to give the very
//! same solid

use bloodcad_kernel::{BoxPosition, Look, Mesh, Operation, ShapeError, Side, Solid, block, v3};

use crate::answer::Answer;
use crate::cases::{Case, Family};
use crate::dice::Dice;

/// What came out of a chain of Booleans
#[derive(Clone, Debug, Default)]
pub struct ChainVerdict {
    /// Where the two ways differ
    pub faults: Vec<String>,
    /// How many Booleans ran
    pub steps: usize,
    /// How many of them left a part to go on with
    pub kept: usize,
    /// How many of them refused both ways
    pub refused: usize,
}

/// Where two solids differ first
fn difference(a: &Solid, b: &Solid) -> Option<String> {
    if a.triangle_count() != b.triangle_count() {
        return Some(format!(
            "{} triangles instead of {}",
            a.triangle_count(),
            b.triangle_count()
        ));
    }
    if a.corners() != b.corners() {
        return Some("other corners".into());
    }
    if let Some(i) = a.points().iter().zip(b.points()).position(|(p, q)| p != q) {
        return Some(format!("point {i} is off"));
    }
    (a.face_numbers() != b.face_numbers()).then(|| "other faces".into())
}

impl ChainVerdict {
    /// Makes one Boolean both ways, and gives back the part that it left
    pub fn step(
        &mut self,
        name: impl FnOnce() -> String,
        part: &Solid,
        tool: &Solid,
        op: Operation,
    ) -> Option<Solid> {
        let quick = Answer::from(part.combine(tool, op, Look::Changed));
        let slow = Answer::from(part.combine(tool, op, Look::All));
        self.steps += 1;
        let what = match (&quick, &slow) {
            (Answer::Solid(a), Answer::Solid(b)) => difference(a, b),
            (Answer::Nothing, Answer::Nothing) | (Answer::Refused(_), Answer::Refused(_)) => None,
            _ => Some("another answer".into()),
        };
        if let Some(what) = what {
            self.faults.push(format!("{}: {what}", name()));
        }
        match quick {
            Answer::Solid(s) => {
                self.kept += 1;
                Some(s)
            }
            Answer::Nothing => None,
            Answer::Refused(_) => {
                self.refused += 1;
                None
            }
        }
    }

    /// Adds what another chain found
    pub fn add(&mut self, other: Self) {
        self.faults.extend(other.faults);
        self.steps += other.steps;
        self.kept += other.kept;
        self.refused += other.refused;
    }
}

/// A part, and the tools that come at it
pub struct Chain {
    /// The first case of the chain
    pub first: Case,
    tools: Vec<Solid>,
    dice: Dice,
}

impl Chain {
    /// The first solid of a hard case with the tools of a few such cases. The same tools come back,
    /// so their faces meet those that they left before
    pub fn new(family: Family, seed: u64) -> Result<Self, ShapeError> {
        let first = Case::build(family, seed)?;
        let mut tools = vec![first.q.clone()];
        tools.extend((1..4).filter_map(|i| Some(Case::build(family, seed + 7919 * i).ok()?.q)));
        Ok(Self {
            first,
            tools,
            dice: Dice::new(seed),
        })
    }

    /// The next tool and what it does
    pub fn next_step(&mut self) -> (&Solid, Operation) {
        let tool = self.dice.row(self.tools.len());
        // most of what a part goes through is cutting, and an intersection takes nearly everything
        // away
        let op = match self.dice.pick(8) {
            0..4 => Operation::Cut,
            4..7 => Operation::Union,
            _ => Operation::Intersect,
        };
        (&self.tools[tool], op)
    }
}

/// How many Booleans a chain has
pub const CHAIN: usize = 8;

/// Makes the three Booleans of a hard case, and then joins, cuts and intersects the first solid
/// with the tools of a few such cases
pub fn chain_judge(family: Family, seed: u64) -> ChainVerdict {
    let mut v = ChainVerdict::default();
    let Ok(mut chain) = Chain::new(family, seed) else {
        return v;
    };
    for op in [Operation::Union, Operation::Cut, Operation::Intersect] {
        v.step(
            || format!("pair {op:?}"),
            &chain.first.p,
            &chain.first.q,
            op,
        );
    }
    let mut part = chain.first.p.clone();
    for i in 0..CHAIN {
        if !v.faults.is_empty() {
            break;
        }
        let (tool, op) = chain.next_step();
        if let Some(s) = v.step(|| format!("step {i} {op:?}"), &part, tool, op) {
            part = s;
        }
    }
    v
}

/// The same solid with a few triangles whose corners all lie on one line, as a gap closed in a file
/// leaves them
fn with_lines(s: &Solid, d: &mut Dice, count: u64) -> Option<Solid> {
    let mesh = s.to_mesh();
    let mut points = mesh.points().clone().into_vec();
    let mut triangles: Vec<[u32; 3]> = s
        .triangles()
        .map(|t| t.sides().map(|h| point_number(s, h)))
        .collect();
    for _ in 0..count {
        // a point on a side splits the triangle there in two. The neighbor keeps its long side, and
        // a triangle without height fills the gap
        let t = d.row(triangles.len());
        let k = d.row(3);
        let [a, b, c] = [0, 1, 2].map(|i| triangles[t][(k + i) % 3]);
        let (from, to) = (points[a as usize], points[b as usize]);
        let middle = u32::try_from(points.len()).ok()?;
        points.push(from + (to - from) * d.between(0.1, 0.9));
        triangles[t][(k + 1) % 3] = middle;
        let (half, line) = (d.row(3), d.row(3));
        triangles.push([0, 1, 2].map(|i| [middle, b, c][(i + half) % 3]));
        triangles.push([0, 1, 2].map(|i| [a, b, middle][(i + line) % 3]));
    }
    Mesh::new(points, triangles).ok()?.to_solid().ok()
}

fn point_number(s: &Solid, h: Side) -> u32 {
    use bloodcad_kernel::Id;
    s.corners()[h].row() as u32
}

/// A part with triangles that have no height, and small blocks at three of its corners
pub struct Lined {
    /// The part
    pub part: Solid,
    /// The blocks
    pub blocks: Vec<Solid>,
}

impl Lined {
    /// The part of a seed. Nothing where it cannot be made
    pub fn new(first: &Case, seed: u64) -> Option<Self> {
        let mut d = Dice::new(seed);
        let count = 1 + d.pick(12);
        let part = with_lines(&first.p, &mut d, count)?;
        let size = part.bounds().size().len();
        let blocks = (0..3)
            .map(|_| {
                let at = part.points().as_slice()[d.row(part.points().len())];
                let size = v3(0.1 * size, 0.13 * size, 0.09 * size);
                block(size, BoxPosition::Center(at)).ok()
            })
            .collect::<Option<_>>()?;
        Some(Self { part, blocks })
    }
}

/// Cuts and joins such a part with small blocks at its corners, in both orders
pub fn line_judge(family: Family, seed: u64) -> ChainVerdict {
    let mut v = ChainVerdict::default();
    let lined = Case::build(family, seed)
        .ok()
        .and_then(|first| Lined::new(&first, seed));
    let Some(Lined { part, blocks }) = lined else {
        return v;
    };
    for (i, b) in blocks.iter().enumerate() {
        v.step(|| format!("line {i} cut"), &part, b, Operation::Cut);
        v.step(|| format!("line {i} union"), &part, b, Operation::Union);
        v.step(
            || format!("line {i} union to a block"),
            b,
            &part,
            Operation::Union,
        );
    }
    v
}
