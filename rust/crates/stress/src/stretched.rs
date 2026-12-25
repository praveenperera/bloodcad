//! Families of parts that get longer or shorter where they run straight

use feruscad_kernel::{
    Affine, BoxPosition, Direction, Id, ORIGIN, Plane, RoundOptions, ShapeError, Solid,
    StretchError, StretchErrorKind, Tolerance, Triangle, V3, block, cylinder, v3,
};

use crate::dice::Dice;
use crate::judge::{Filed, in_file, surrounds};

/// How many places in space a part is compared at
const LOOKS: usize = 60;

/// How far those are from a surface at least, in mm
const CLEAR: f64 = 0.01;

/// A family of parts from boxes and rods along one direction
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stretched {
    /// On a grid of half a millimeter, so that ends of pieces lie on the plane and on each other
    Grid,
    /// With random sizes
    Loose,
}

/// A part, and what to do with it
struct StretchCase {
    part: Solid,
    frame: Affine,
    /// Where pieces end along x
    ends: Vec<f64>,
    /// The place of the plane along x
    at: f64,
    /// Whether the plane looks along x and not against it
    is_ahead: bool,
    by: f64,
    /// A triangle whose face is to move
    on: Triangle,
}

/// Both ways to stretch the part of a seed
pub(crate) struct StretchAnswers {
    /// At a plane
    pub(crate) at_plane: Result<Solid, StretchError>,
    /// At a face of the part
    pub(crate) at_face: Result<Solid, StretchError>,
}

impl Stretched {
    /// All of them
    pub const ALL: [Self; 2] = [Self::Grid, Self::Loose];

    /// The word for it on the command line
    pub fn name(self) -> &'static str {
        match self {
            Self::Grid => "grid",
            Self::Loose => "loose",
        }
    }

    /// A number from `low` to `high`
    fn size(self, d: &mut Dice, low: f64, high: f64) -> f64 {
        match self {
            Self::Grid => low + 0.5 * d.pick((2.0 * (high - low)) as u64 + 1) as f64,
            Self::Loose => d.between(low, high),
        }
    }

    fn case(self, seed: u64) -> Result<StretchCase, ShapeError> {
        let d = &mut Dice::new(seed);
        let frame = if d.one_in(2) {
            Affine::shift(ORIGIN)
        } else {
            let turn = d.turn();
            turn.then(Affine::shift(d.shift(20.0)))
        };
        let tolerance = Tolerance::new(0.02, 20.0)?;
        let bar = v3(12.0, 3.0, 3.0);
        let mut part = block(bar, BoxPosition::Corner(v3(0.0, 1.0, 1.0)))?;
        let mut ends = vec![0.0, 12.0];
        for _ in 0..2 + d.pick(5) {
            let low = self.size(d, -2.0, 11.0);
            let long = self.size(d, 0.5, 9.0);
            let (y, z) = (self.size(d, -1.0, 4.0), self.size(d, -1.0, 4.0));
            let piece = if d.one_in(4) {
                let options = RoundOptions {
                    at: v3(low, y, z),
                    axis: Direction::X,
                    tolerance,
                    ..RoundOptions::default()
                };
                cylinder(self.size(d, 0.5, 2.0), long, options)?
            } else {
                let size = v3(long, self.size(d, 0.5, 4.0), self.size(d, 0.5, 4.0));
                block(size, BoxPosition::Corner(v3(low, y, z)))?
            };
            let made = if d.one_in(3) {
                part.cut(&piece)
            } else {
                part.union(&piece)
            };
            if let Ok(s) = made {
                part = s;
                ends.extend([low, low + long]);
            }
        }
        Ok(StretchCase {
            on: Triangle::new(d.row(part.triangle_count())),
            at: self.size(d, 0.5, 11.5),
            is_ahead: d.one_in(2),
            by: self.size(d, 0.5, 4.0) * d.sign(),
            part: part.moved(frame)?,
            frame,
            ends,
        })
    }
}

impl StretchCase {
    fn answers(&self) -> Result<StretchAnswers, ShapeError> {
        let side = if self.is_ahead { 1.0 } else { -1.0 };
        let normal = Direction::new(self.frame.vector(v3(side, 0.0, 0.0)))?;
        let plane = Plane::facing(self.frame.point(v3(self.at, 0.0, 0.0)), normal)?;
        let s = &self.part;
        let [through, _, _] = s.triangle(self.on);
        let normal = s.normal(self.on).unit();
        let is_beside = |t: &Triangle| {
            s.normal(*t).unit().dot(normal) > 0.999_999
                && ((s.triangle(*t)[0] - through).dot(normal)).abs() < 1e-6
        };
        let face: Vec<Triangle> = s.triangles().filter(is_beside).collect();
        Ok(StretchAnswers {
            at_plane: s.stretched(plane, self.by),
            at_face: s.stretched_at(&s.choose_faces(&face)?, self.by),
        })
    }

    /// The slab along x, and beside a gap that gets in the place where that is
    fn slab(&self) -> [f64; 2] {
        let gone = self.by.min(0.0) * if self.is_ahead { 1.0 } else { -1.0 };
        [self.at.min(self.at + gone), self.at.max(self.at + gone)]
    }

    /// Whether a piece ends in the slab or on its sides
    fn bends(&self) -> bool {
        let [low, high] = self.slab();
        self.ends.iter().any(|&x| x > low - 1e-6 && x < high + 1e-6)
    }

    /// The place of the part before that a place of the stretched one comes from
    fn before(&self, p: V3) -> V3 {
        let side = if self.is_ahead { 1.0 } else { -1.0 };
        let over = side * (p.x - self.at);
        // the part is alike all along the gap
        let was = if over > self.by.max(0.0) || self.by < 0.0 && over > self.by {
            over - self.by
        } else {
            over.min(0.0)
        };
        v3(self.at + side * was, p.y, p.z)
    }
}

/// The answers for a seed
pub(crate) fn stretch_answers(family: Stretched, seed: u64) -> Result<StretchAnswers, ShapeError> {
    family.case(seed)?.answers()
}

/// What the judge says about a seed
#[derive(Clone, Debug, Default)]
pub struct StretchVerdict {
    /// What is wrong
    pub faults: Vec<String>,
    /// How many solids came out
    pub solids: usize,
    /// How many were refused for a reason that is true of them
    pub refused: usize,
    /// How many no file can hold, as blocks on a grid meet at bare edges and a slab can leave less
    /// than the digits of a file
    pub no_file: usize,
    /// How many places were compared
    pub samples: usize,
}

/// Stretches the part of a seed and compares it with the part before, place by place
pub fn stretch_judge(family: Stretched, seed: u64) -> StretchVerdict {
    let mut v = StretchVerdict::default();
    let made = family.case(seed).and_then(|c| Ok((c.answers()?, c)));
    let (answers, c) = match made {
        Ok(made) => made,
        Err(e) => {
            v.faults.push(format!("the part was not built: {e}"));
            return v;
        }
    };
    if let Some(s) = v.accepted(answers.at_plane, c.bends()) {
        v.compare(&c, &s, seed);
    }
    // the face can be any, also one with nothing straight behind it
    if let Some(s) = v.accepted(answers.at_face, true)
        && c.by > 0.0
        && s.volume() <= c.part.volume()
    {
        v.faults.push("a moved face added nothing".into());
    }
    v
}

impl StretchVerdict {
    fn accepted(&mut self, made: Result<Solid, StretchError>, bends: bool) -> Option<Solid> {
        let s = match made {
            Ok(s) => s,
            Err(e) => {
                self.refused += 1;
                let is_reason = match e.kind {
                    StretchErrorKind::NotStraight => bends,
                    StretchErrorKind::Missed
                    | StretchErrorKind::TooLarge { .. }
                    | StretchErrorKind::NotFlat => true,
                    StretchErrorKind::BadSize
                    | StretchErrorKind::Faces(_)
                    | StretchErrorKind::Shape(_) => false,
                };
                if !is_reason {
                    self.faults.push(format!("refused: {e}"));
                }
                return None;
            }
        };
        self.solids += 1;
        match in_file(&s) {
            Filed::Sound => {}
            Filed::TouchesItself | Filed::TooThin => self.no_file += 1,
            Filed::Wrong(faults) => self.faults.push(format!("{faults:?}")),
        }
        Some(s)
    }

    fn compare(&mut self, c: &StretchCase, s: &Solid, seed: u64) {
        let d = &mut Dice::new(seed ^ 0x5eed);
        let (low, size) = (v3(-3.0, -2.0, -2.0), v3(26.0, 11.0, 11.0));
        for _ in 0..LOOKS {
            let part = [(); 3].map(|()| d.between(0.0, 1.0));
            let p = low + v3(size.x * part[0], size.y * part[1], size.z * part[2]);
            let (new, old) = (c.frame.point(p), c.frame.point(c.before(p)));
            if s.distance_to(new) < CLEAR || c.part.distance_to(old) < CLEAR {
                continue;
            }
            self.samples += 1;
            let [is, was] = [(s, new), (&c.part, old)].map(|(s, p)| surrounds(s, p));
            if (is - was).abs() > 0.01 {
                self.faults
                    .push(format!("surrounds {p:?} {is} times and not {was}"));
                return;
            }
        }
    }
}
