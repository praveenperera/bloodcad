//! What CalculiX gets and what it gives back

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fmt::Write;

use crate::Trouble;
use crate::case::{Case, Grip, Push};
use crate::mesh::{Mesh, Reader};
use crate::patch::Patch;
use crate::point::Point;
use crate::skin::{STEPS, Skin};
use crate::tensor::{Stuff, Tensor};
use crate::words::{digits, of_point, short};

/// The input of CalculiX for a mesh with its holds and loads
///
/// The loads become forces on points here and not in CalculiX, so the sum of them can be checked against what the holds
/// push back
pub struct Deck {
    /// The input itself
    pub text: String,
    /// The sum of the loads on all points that no hold has
    pushed: Point,
    forces: BTreeMap<usize, Point>,
    leans: bool,
    /// The face that is held only on average, if one is
    mean: Option<Mean>,
}

/// A number for CalculiX, which reads 20 characters and no more
fn card(x: f64) -> String {
    digits(x, 12)
}
fn axis_of(way: Point) -> Option<usize> {
    way.array().iter().position(|x| x.abs() > 0.99999)
}

/// Shares of a triangle with six points at which a sum is exact for the square of the shapes: a place and its weight
const SPOTS: [(f64, f64, f64); 6] = [
    (
        0.445_948_490_915_965,
        0.445_948_490_915_965,
        0.223_381_589_678_011,
    ),
    (
        0.445_948_490_915_965,
        0.108_103_018_168_070,
        0.223_381_589_678_011,
    ),
    (
        0.108_103_018_168_070,
        0.445_948_490_915_965,
        0.223_381_589_678_011,
    ),
    (
        0.091_576_213_509_771,
        0.091_576_213_509_771,
        0.109_951_743_655_322,
    ),
    (
        0.091_576_213_509_771,
        0.816_847_572_980_459,
        0.109_951_743_655_322,
    ),
    (
        0.816_847_572_980_459,
        0.091_576_213_509_771,
        0.109_951_743_655_322,
    ),
];
/// How much each of the six points has to say at a place
fn shapes(b: f64, c: f64) -> [f64; 6] {
    let a = 1.0 - b - c;
    let corner = |x: f64| x * (2.0 * x - 1.0);
    [
        corner(a),
        corner(b),
        corner(c),
        4.0 * a * b,
        4.0 * b * c,
        4.0 * c * a,
    ]
}

impl Mesh {
    /// The pieces of the surface with this label
    pub fn skins_of(&self, label: usize) -> impl Iterator<Item = &[usize; 6]> {
        self.skins
            .iter()
            .filter(move |one| one.1 == label)
            .map(|one| &one.0)
    }

    /// The points that may lean on something, with the way into it. Only the middles of edges, since a corner feels
    /// nothing of an even push
    pub fn leaning(&self, case: &Case) -> BTreeMap<usize, Point> {
        let leans = case
            .holds
            .iter()
            .enumerate()
            .filter(|(_, hold)| hold.1 == Grip::Leans);
        let skins = leans.flat_map(|(label, _)| self.skins_of(label));
        skins
            .flat_map(|six| six[3..].iter().map(|a| (*a, self.skin(six).unit())))
            .collect()
    }

    /// Writes the input. `touching` are the points that lean on something now
    pub fn deck(
        &self,
        case: &Case,
        skin: &Skin,
        touching: &BTreeSet<usize>,
    ) -> Result<Deck, Trouble> {
        let mut out = String::with_capacity(self.points.len() * 64 + self.bricks.len() * 80);
        out += "*NODE, NSET=ALL\n";
        for (i, a) in self.points.iter().enumerate() {
            let _ = writeln!(out, "{},{},{},{}", i + 1, card(a.x), card(a.y), card(a.z));
        }
        out += "*ELEMENT, TYPE=C3D10, ELSET=BODY\n";
        for (i, ten) in self.bricks.iter().enumerate() {
            let _ = write!(out, "{}", i + 1);
            for a in ten {
                let _ = write!(out, ",{}", a + 1);
            }
            out.push('\n');
        }
        self.stuffs(&mut out, case, skin);
        let mut fixed: BTreeSet<(usize, usize)> = BTreeSet::new();
        let mut mean: Option<Mean> = None;
        for (label, (patch, grip)) in case.holds.iter().enumerate() {
            let along = |axis: Point| {
                let why = "a hold that slides, leans or pins has to lie along x, y or z";
                axis_of(axis).ok_or_else(|| Trouble::Unreadable(why.into()))
            };
            let axes: Vec<usize> = match (grip, patch) {
                (Grip::Fixed, _) => vec![0, 1, 2],
                (Grip::Slides | Grip::Leans, Patch::Flat { facing, .. }) => vec![along(*facing)?],
                (Grip::Pinned, Patch::Round { axis, .. }) => {
                    let own = along(*axis)?;
                    (0..3).filter(|k| *k != own).collect()
                }
                (Grip::Average, _) if case.holds.len() == 1 => {
                    mean = Some(Mean::of(self, label));
                    continue;
                }
                (Grip::Average, _) => {
                    let why = "a hold on average has to be the only one";
                    return Err(Trouble::Unreadable(why.into()));
                }
                _ => {
                    let why =
                        "only a flat face can slide or lean, and only a round one can have a pin";
                    return Err(Trouble::Unreadable(why.into()));
                }
            };
            for a in self.skins_of(label).flatten() {
                if *grip != Grip::Leans || touching.contains(a) {
                    fixed.extend(axes.iter().map(|axis| (*a, *axis)));
                }
            }
        }
        let mut forces = BTreeMap::new();
        for (i, (_, push)) in case.loads.iter().enumerate() {
            self.push_on(i + case.holds.len(), *push, &mut forces)?;
        }
        if let Some(mean) = &mean {
            fixed.extend(mean.supports(self));
            mean.push_back(self, &mut forces);
        }
        if fixed.is_empty() {
            return Err(Trouble::Contradiction("the mesh lost its holds".into()));
        }
        let held: BTreeSet<usize> = fixed.iter().map(|(a, _)| *a).collect();
        if !held.is_empty() {
            out += "*BOUNDARY\n";
            for (a, k) in &fixed {
                let _ = writeln!(out, "{},{},{}", a + 1, k + 1, k + 1);
            }
            out += "*NSET, NSET=HELD\n";
            for a in &held {
                let _ = writeln!(out, "{}", a + 1);
            }
        }
        out += "*STEP\n*STATIC\n*CLOAD\n";
        let mut pushed = Point::default();
        for (a, way) in &forces {
            // CalculiX counts a load on a held point with what that point pushes back
            if !held.contains(a) {
                pushed = pushed + *way;
            }
            for (k, x) in way
                .array()
                .iter()
                .enumerate()
                .filter(|(_, x)| x.abs() > 1e-12)
            {
                let _ = writeln!(out, "{},{},{}", a + 1, k + 1, card(*x));
            }
        }
        out += "*NODE PRINT, NSET=ALL\nU\n";
        if !held.is_empty() {
            out += "*NODE PRINT, NSET=HELD, TOTALS=ONLY\nRF\n";
        }
        if !touching.is_empty() {
            out += "*NODE PRINT, NSET=HELD\nRF\n";
        }
        out += "*EL PRINT, ELSET=BODY, GLOBAL=YES\nE\n*END STEP\n";
        let leans = !touching.is_empty();
        Ok(Deck {
            text: out,
            pushed,
            forces,
            leans,
            mean,
        })
    }

    fn stuffs(&self, out: &mut String, case: &Case, skin: &Skin) {
        let side = case.up.square_to();
        let front = case.up.cross(side);
        let ways: Vec<String> = side
            .array()
            .iter()
            .chain(&front.array())
            .map(|x| card(*x))
            .collect();
        let _ = writeln!(out, "*ORIENTATION, NAME=LAYERS\n{}", ways.join(","));
        for step in 0..=STEPS {
            let own: Vec<usize> = (0..self.bricks.len())
                .filter(|i| skin.steps[*i] == step)
                .collect();
            if own.is_empty() {
                continue;
            }
            let _ = writeln!(out, "*ELSET, ELSET=STEP{step}");
            for i in own {
                let _ = writeln!(out, "{}", i + 1);
            }
            let _ = writeln!(out, "*MATERIAL, NAME=STUFF{step}");
            let stuff = case.stuff_at(step);
            let Stuff {
                stiffness: e,
                ratio: r,
                across,
            } = stuff;
            if stuff.is_even() {
                let _ = writeln!(
                    out,
                    "*ELASTIC\n{e},{r}\n*SOLID SECTION, ELSET=STEP{step}, MATERIAL=STUFF{step}"
                );
            } else {
                let [flat, tall] = [e, across].map(|x| card(x / (2.0 * (1.0 + r))));
                let _ = writeln!(
                    out,
                    "*ELASTIC, TYPE=ENGINEERING CONSTANTS\n{e},{e},{across},{r},{r},{r},{flat},{tall}\n{tall}\n\
                     *SOLID SECTION, ELSET=STEP{step}, MATERIAL=STUFF{step}, ORIENTATION=LAYERS"
                );
            }
        }
    }

    /// Spreads a load over the points of its patch, so that it does the same work as on the surface
    fn push_on(
        &self,
        label: usize,
        push: Push,
        forces: &mut BTreeMap<usize, Point>,
    ) -> Result<(), Trouble> {
        let (mut area, mut turned) = (0.0, 0.0);
        for six in self.skins_of(label) {
            let size = self.skin(six).len() / 2.0;
            area += size;
            if let Push::Twist { at, axis, .. } = push {
                for (b, c, w) in SPOTS {
                    let to = self.within(six, b, c) - at;
                    let far = (to - axis * to.dot(axis)).len();
                    turned += w * size * far * far;
                }
            }
        }
        if area.is_nan() || area <= 0.0 {
            return Err(Trouble::Contradiction("the mesh lost a load".into()));
        }
        self.spread(label, forces, |at, facing| match push {
            Push::Force(way) => way * (1.0 / area),
            Push::Pressure(size) => facing * -size,
            Push::Twist {
                at: from,
                axis,
                moment,
            } => axis.cross(at - from) * (moment / turned),
        });
        Ok(())
    }

    /// Spreads a pull in MPa, which may change from place to place, over the points of a label
    fn spread(
        &self,
        label: usize,
        forces: &mut BTreeMap<usize, Point>,
        pull: impl Fn(Point, Point) -> Point,
    ) {
        for six in self.skins_of(label) {
            let around = self.skin(six);
            for (b, c, w) in SPOTS {
                let own = pull(self.within(six, b, c), around.unit());
                for (a, shape) in six.iter().zip(shapes(b, c)) {
                    let sum = forces.entry(*a).or_default();
                    *sum = *sum + own * (w * around.len() / 2.0 * shape);
                }
            }
        }
    }
}

/// A face that stands still only as a mean: neither its middle moves nor does it turn as a whole
///
/// What such a hold pushes back changes evenly over the face, and the loads alone say how much. So the face gets that
/// push as a load, three points keep the part from drifting, and the drift of the face is taken out again
struct Mean {
    label: usize,
    middle: Point,
    /// The area around the middle, as it stands against a turn around each axis
    turning: Tensor,
    area: f64,
}

impl Mean {
    fn of(mesh: &Mesh, label: usize) -> Self {
        let spots = || {
            mesh.skins_of(label).flat_map(move |six| {
                let size = mesh.skin(six).len() / 2.0;
                SPOTS.map(|(b, c, w)| (mesh.within(six, b, c), w * size))
            })
        };
        let (area, sum) = spots().fold((0.0, Point::default()), |(area, sum), (at, w)| {
            (area + w, sum + at * w)
        });
        let middle = sum * (1.0 / area);
        let turning = spots().fold(Tensor::default(), |sum, (at, w)| {
            let r = at - middle;
            let own = Tensor {
                xx: r.y * r.y + r.z * r.z,
                yy: r.x * r.x + r.z * r.z,
                zz: r.x * r.x + r.y * r.y,
                xy: -r.x * r.y,
                yz: -r.y * r.z,
                zx: -r.z * r.x,
            };
            sum.plus(own, w)
        });
        Self {
            label,
            middle,
            turning,
            area,
        }
    }

    /// The turn that a moment around the middle belongs to
    fn turn(&self, moment: Point) -> Point {
        let [a, b, c] = Point::AXES.map(|axis| self.turning.on(axis));
        let whole = a.dot(b.cross(c));
        (b.cross(c) * moment.x + c.cross(a) * moment.y + a.cross(b) * moment.z) * (1.0 / whole)
    }

    fn push_back(&self, mesh: &Mesh, forces: &mut BTreeMap<usize, Point>) {
        let none = (Point::default(), Point::default());
        let (force, moment) = forces.iter().fold(none, |(force, moment), (a, way)| {
            let own = (mesh.points[*a] - self.middle).cross(*way);
            (force + *way, moment + own)
        });
        let (even, turn) = (force * (-1.0 / self.area), self.turn(moment) * -1.0);
        mesh.spread(self.label, forces, |at, _| {
            even + turn.cross(at - self.middle)
        });
    }

    /// Three points of the face that together keep it from drifting, and push nothing
    fn supports(&self, mesh: &Mesh) -> Vec<(usize, usize)> {
        let corners: Vec<usize> = (mesh.skins_of(self.label))
            .flat_map(|six| six[..3].iter().copied())
            .collect();
        let farthest = |far: &dyn Fn(Point) -> f64| {
            let to = |a: &usize| far(mesh.points[*a]);
            corners
                .iter()
                .copied()
                .max_by(|a, b| to(a).total_cmp(&to(b)))
                .unwrap_or_default()
        };
        let first = farthest(&|at| (at - self.middle).len());
        let from = mesh.points[first];
        let second = farthest(&|at| (at - from).len());
        let way = mesh.points[second] - from;
        let third = farthest(&|at| way.cross(at - from).len());
        let most = |v: Point| {
            let each = v.array().map(f64::abs);
            (0..3)
                .max_by(|a, b| each[*a].total_cmp(&each[*b]))
                .unwrap_or_default()
        };
        let long = most(way);
        let mut out: Vec<(usize, usize)> = (0..3).map(|k| (first, k)).collect();
        out.extend((0..3).filter(|k| *k != long).map(|k| (second, k)));
        out.push((
            third,
            most(Point::AXES[long].cross(mesh.points[third] - from)),
        ));
        out
    }

    /// Moves the whole part so that the face stands still as a mean
    fn stand_still(&self, mesh: &Mesh, moved: &mut [Point]) {
        let mean = |of: &dyn Fn(usize) -> Point| {
            let mut sum = Point::default();
            for six in mesh.skins_of(self.label) {
                // over a triangle, the shapes of the corners add up to nothing
                let share = mesh.skin(six).len() / 6.0 / self.area;
                sum = six[3..].iter().fold(sum, |sum, a| sum + of(*a) * share);
            }
            sum
        };
        let drift = mean(&|a| moved[a]);
        let around = mean(&|a| (mesh.points[a] - self.middle).cross(moved[a] - drift));
        let turn = self.turn(around * self.area);
        for (way, at) in moved.iter_mut().zip(&mesh.points) {
            *way = *way - drift - turn.cross(*at - self.middle);
        }
    }
}

/// What CalculiX found
pub struct Solved {
    /// The way of each point
    pub moved: Vec<Point>,
    /// The strain at four places inside of each piece
    strain: Vec<[Tensor; 4]>,
    /// What the holds push back at each point, when some of them lean
    pub back: BTreeMap<usize, Point>,
}

impl Solved {
    /// Reads the file that CalculiX prints, and refuses it when the holds do not push back what the loads push
    pub fn read(
        bytes: &[u8],
        mesh: &Mesh,
        deck: &Deck,
        case: &Case,
        skin: &Skin,
    ) -> Result<Self, Trouble> {
        let mut r = Reader::new(bytes);
        r.skip_to("displacements", "CalculiX found no solution")?;
        r.line_end();
        let mut moved = Vec::with_capacity(mesh.points.len());
        for i in 0..mesh.points.len() {
            if r.whole()? != i + 1 {
                return Err(Trouble::Tool("CalculiX left out a point".into()));
            }
            moved.push(r.place()?);
        }
        r.skip_to(
            "total force",
            "CalculiX did not say what the holds push back",
        )?;
        r.line_end();
        let back = r.place()?;
        let all: f64 = deck.forces.values().map(|way| way.len()).sum();
        let slack = 1e-4 * (deck.pushed.len() + back.len()) + 1e-6 * (1.0 + all);
        // loads that add up to nothing leave nothing to compare with
        if (back + deck.pushed).len() > slack {
            let (back, pushed) = (of_point(back), of_point(deck.pushed));
            let why = format!("the holds push back {back} N against loads of {pushed} N");
            return Err(Trouble::Contradiction(why));
        }
        let mut back = BTreeMap::new();
        if deck.leans {
            let why = "CalculiX did not say what each hold pushes back";
            r.skip_to("forces (fx,fy,fz) for set HELD", why)?;
            r.line_end();
            // the title of the next table ends this one
            while r.has_number() {
                back.insert(r.whole()? - 1, r.place()?);
            }
        }
        r.skip_to("strains", "CalculiX printed no strain")?;
        r.line_end();
        let mut strain = vec![[Tensor::default(); 4]; mesh.bricks.len()];
        for (i, four) in strain.iter_mut().enumerate() {
            for (k, own) in four.iter_mut().enumerate() {
                if (r.whole()?, r.whole()?) != (i + 1, k + 1) {
                    return Err(Trouble::Tool("CalculiX left out a piece".into()));
                }
                let (
                    Point {
                        x: xx,
                        y: yy,
                        z: zz,
                    },
                    Point {
                        x: xy,
                        y: zx,
                        z: yz,
                    },
                ) = (r.place()?, r.place()?);
                *own = Tensor {
                    xx,
                    yy,
                    zz,
                    xy,
                    yz,
                    zx,
                };
            }
        }
        let mut out = Self {
            moved,
            strain,
            back,
        };
        out.must_keep_energy(mesh, deck, case, skin)?;
        if let Some(mean) = &deck.mean {
            mean.stand_still(mesh, &mut out.moved);
        }
        Ok(out)
    }

    /// The strain at the four corners of a piece. It changes evenly inside of a piece with straight sides, so the four
    /// places that CalculiX prints say it exactly. Those lie at 0.5854 of one corner and 0.1382 of the others
    pub fn at_corners(&self, brick: usize) -> [Tensor; 4] {
        let (near, far) = (0.585_410_196_624_968_5, 0.138_196_601_125_010_5);
        let four = self.strain[brick];
        // the place number k + 1 of CalculiX is the one next to corner number k + 1
        std::array::from_fn(|corner| {
            four.iter()
                .enumerate()
                .fold(Tensor::default(), |sum, (k, own)| {
                    let share = if k == corner { 1.0 - far } else { -far };
                    sum.plus(*own, share / (near - far))
                })
        })
    }

    /// Refuses a strain that does not hold the work that the loads have done. This also proves that points, pieces and
    /// places were read in the right order
    fn must_keep_energy(
        &self,
        mesh: &Mesh,
        deck: &Deck,
        case: &Case,
        skin: &Skin,
    ) -> Result<(), Trouble> {
        let mut kept = 0.0;
        for (i, four) in self.strain.iter().enumerate() {
            let stuff = case.stuff_at(skin.steps[i]);
            let size = mesh.size_of(i) / 4.0;
            kept += four
                .iter()
                .map(|e| size * stuff.stress(*e, case.up).with(*e))
                .sum::<f64>();
        }
        let done: f64 = deck
            .forces
            .iter()
            .map(|(a, way)| way.dot(self.moved[*a]))
            .sum();
        if (kept - done).abs() < 0.001 * done {
            return Ok(());
        }
        let why = format!(
            "the strain holds {} N mm, but the loads did {}",
            short(kept),
            short(done)
        );
        Err(Trouble::Contradiction(why))
    }

    /// How far any point moves
    pub fn farthest(&self) -> f64 {
        self.moved.iter().map(|way| way.len()).fold(0.0, f64::max)
    }
}

/// The points that lean and those that let go, until neither changes any more
pub struct Contact {
    may: BTreeMap<usize, Point>,
    /// Those that touch now
    pub touching: BTreeSet<usize>,
    rounds: usize,
}

impl Contact {
    /// At first all that may touch do
    pub fn new(may: BTreeMap<usize, Point>) -> Self {
        let touching = may.keys().copied().collect();
        Self {
            may,
            touching,
            rounds: 0,
        }
    }
    /// What pulls at a wall lets go of it, and what would go into it touches it. Says whether anything changed
    pub fn change(&mut self, solved: &Solved, case: &Case) -> Result<bool, Trouble> {
        let (weak, close) = (1e-7 * (1.0 + case.force().len()), 1e-7 * solved.farthest());
        let is_wrong = |(a, into): &(&usize, &Point)| match solved.back.get(a) {
            Some(back) if self.touching.contains(a) => back.dot(**into) > weak,
            _ => !self.touching.contains(a) && solved.moved[**a].dot(**into) > close,
        };
        let changes: HashSet<usize> = self.may.iter().filter(is_wrong).map(|one| *one.0).collect();
        for a in &changes {
            if !self.touching.remove(a) {
                self.touching.insert(*a);
            }
        }
        self.rounds += 1;
        if self.rounds == 40 && !changes.is_empty() {
            let why = "it is not clear where the part touches what it leans on";
            return Err(Trouble::Contradiction(why.into()));
        }
        Ok(!changes.is_empty())
    }
}
