//! Families of round bars between random points, joined with balls

use bloodcad_kernel::{
    BarRadius, BoxPosition, FrameBodies, FrameError, FrameErrorKind, FrameOptions, ShapeError,
    Solid, Tolerance, V3, block, frame, v3,
};

use crate::dice::Dice;
use crate::judge::{Filed, in_file};

/// How many places around each bar are compared
const LOOKS: usize = 40;

/// How close to a flat side of the trimming box a place says nothing, in mm
const BESIDE: f64 = 0.001;

/// A family of frames
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Framed {
    /// Points anywhere in a box
    Loose,
    /// Points on a coarse grid, where many bars lie in one plane, meet at right angles or cross in
    /// the middle
    Grid,
}

/// A frame to build
struct Net {
    points: Vec<V3>,
    bars: Vec<(usize, usize)>,
    radii: Vec<f64>,
    ball: Option<f64>,
    trim: Option<Room>,
    bodies: FrameBodies,
}

/// The box that trims a frame
struct Room {
    middle: V3,
    size: V3,
    solid: Solid,
}

/// Where a place lies
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Where {
    Inside,
    Outside,
    /// As close to the surface as facets may be, which says nothing
    Beside,
}

impl Framed {
    /// All families
    pub const ALL: [Self; 2] = [Self::Loose, Self::Grid];

    /// The name on the command line
    pub fn name(self) -> &'static str {
        match self {
            Self::Loose => "loose",
            Self::Grid => "grid",
        }
    }

    fn net(self, seed: u64) -> Result<Net, ShapeError> {
        let d = &mut Dice::new(seed);
        let mut points: Vec<V3> = Vec::new();
        let count = 4 + d.row(6);
        while points.len() < count {
            let mut one = || match self {
                Self::Loose => d.between(0.0, 20.0),
                Self::Grid => 8.0 * d.pick(3) as f64,
            };
            let p = v3(one(), one(), one());
            if points.iter().all(|&q| (q - p).len() > 0.5) {
                points.push(p);
            }
        }
        let mut bars: Vec<(usize, usize)> = Vec::new();
        for i in 1..count {
            // a bar to an earlier point, so the frame is one body, and perhaps a second one
            for _ in 0..2 {
                let bar = (i, d.row(i));
                if !bars.contains(&bar) {
                    bars.push(bar);
                }
            }
        }
        let is_even = d.one_in(2);
        let mut radius = |_: &(usize, usize)| {
            if is_even { 0.8 } else { d.between(0.3, 1.5) }
        };
        let mut radii: Vec<f64> = bars.iter().map(&mut radius).collect();
        // without some bars it may fall apart, or leave a point alone
        if d.one_in(4) {
            let gone = d.row(bars.len());
            bars.remove(gone);
            radii.remove(gone);
        }
        let ball = d.one_in(4).then(|| d.between(1.0, 2.5));
        let bodies = if d.one_in(2) {
            FrameBodies::One
        } else {
            FrameBodies::Several
        };
        let trim = if d.one_in(3) {
            let middle = v3(8.0, 8.0, 8.0);
            let size = match self {
                Self::Loose => v3(
                    d.between(6.0, 20.0),
                    d.between(6.0, 20.0),
                    d.between(6.0, 20.0),
                ),
                // its sides cut along the middle of bars
                Self::Grid => v3(16.0, 16.0, 16.0),
            };
            let solid = block(size, BoxPosition::Center(middle))?;
            Some(Room {
                middle,
                size,
                solid,
            })
        } else {
            None
        };
        Ok(Net {
            points,
            bars,
            radii,
            ball,
            trim,
            bodies,
        })
    }
}

impl Net {
    fn build(&self) -> Result<Solid, FrameError> {
        let options = FrameOptions {
            ball: self.ball,
            trim: self.trim.as_ref().map(|r| &r.solid),
            bodies: self.bodies,
            tolerance: Tolerance::new(0.05, 15.0)?,
        };
        frame(
            &self.points,
            &self.bars,
            BarRadius::Each(&self.radii),
            &options,
        )
    }

    fn ends(&self, bar: usize) -> [V3; 2] {
        let (from, to) = self.bars[bar];
        [self.points[from], self.points[to]]
    }

    /// How far a place is from the middle line of a bar
    fn off_bar(&self, bar: usize, p: V3) -> f64 {
        let [from, to] = self.ends(bar);
        let way = to - from;
        let share = ((p - from).dot(way) / way.dot(way)).clamp(0.0, 1.0);
        (p - (from + way * share)).len()
    }

    /// The thickest bar at a point
    fn thickest(&self, point: usize) -> f64 {
        self.bars
            .iter()
            .zip(&self.radii)
            .filter(|((a, b), _)| *a == point || *b == point)
            .fold(0.0, |most, (_, &r)| most.max(r))
    }

    fn place_of(&self, p: V3) -> Where {
        let bars = (0..self.bars.len()).map(|b| {
            let share = self.off_bar(b, p) / self.radii[b];
            band(share, 0.96, 1.001)
        });
        let balls = (0..self.points.len()).map(|k| {
            let off = (p - self.points[k]).len();
            match self.ball {
                Some(size) => band(off / size, 0.95, 1.001),
                None => band(off / self.thickest(k), 1.14, 1.25),
            }
        });
        let in_frame = bars.chain(balls).fold(Where::Outside, |all, w| match all {
            Where::Inside => all,
            Where::Beside if w == Where::Outside => all,
            _ => w,
        });
        let in_room = self.trim.as_ref().map_or(Where::Inside, |r| {
            let off = p - r.middle;
            let over = [(off.x, r.size.x), (off.y, r.size.y), (off.z, r.size.z)]
                .map(|(off, size)| off.abs() - 0.5 * size)
                .into_iter()
                .fold(f64::NEG_INFINITY, f64::max);
            band(over, -BESIDE, BESIDE)
        });
        match (in_frame, in_room) {
            (Where::Outside, _) | (_, Where::Outside) => Where::Outside,
            (Where::Inside, Where::Inside) => Where::Inside,
            _ => Where::Beside,
        }
    }

    /// A place near a bar, or a little beyond its ends
    fn look(&self, bar: usize, d: &mut Dice) -> V3 {
        let [from, to] = self.ends(bar);
        from + (to - from) * d.between(-0.1, 1.1) + d.shift(1.5 * self.radii[bar])
    }

    /// Whether the middle lines of all bars surely hang together: they share points, or cross well
    /// inside of each other
    fn hangs_together(&self) -> bool {
        let meets = |a: usize, b: usize| {
            let (i, k) = (self.bars[a], self.bars[b]);
            let shares = i.0 == k.0 || i.0 == k.1 || i.1 == k.0 || i.1 == k.1;
            shares
                || (0..=200).any(|step| {
                    let [from, to] = self.ends(a);
                    let p = from + (to - from) * (f64::from(step) / 200.0);
                    self.off_bar(b, p) < 0.8 * (self.radii[a] + self.radii[b])
                })
        };
        let mut is_reached = vec![false; self.bars.len()];
        is_reached[0] = true;
        let mut work = vec![0];
        while let Some(a) = work.pop() {
            for (b, is_reached) in is_reached.iter_mut().enumerate() {
                if !*is_reached && meets(a, b) {
                    *is_reached = true;
                    work.push(b);
                }
            }
        }
        is_reached.iter().all(|&r| r)
    }

    /// Whether the refusal is true of the frame
    fn allows(&self, e: &FrameError, d: &mut Dice) -> bool {
        match e.kind {
            FrameErrorKind::PassesPoint { bar, point } => {
                self.off_bar(bar, self.points[point]) < 0.01
            }
            FrameErrorKind::UnusedPoint { point } => self.thickest(point) == 0.0,
            FrameErrorKind::SmallBall { point, least } => self
                .ball
                .is_some_and(|size| size < least && least < 1.3 * self.thickest(point)),
            FrameErrorKind::Apart { .. } => {
                self.bodies == FrameBodies::One && !self.hangs_together()
            }
            FrameErrorKind::CutOff => self.bodies == FrameBodies::One && self.trim.is_some(),
            FrameErrorKind::Nothing => {
                self.trim.is_some()
                    && (0..self.bars.len()).all(|b| {
                        (0..LOOKS).all(|_| self.place_of(self.look(b, d)) != Where::Inside)
                    })
            }
            _ => false,
        }
    }
}

fn band(at: f64, inside: f64, outside: f64) -> Where {
    if at < inside {
        Where::Inside
    } else if at < outside {
        Where::Beside
    } else {
        Where::Outside
    }
}

/// The solid of a seed, or why there is none
pub(crate) fn framed(family: Framed, seed: u64) -> Result<Solid, FrameError> {
    family.net(seed)?.build()
}

/// What the judge says about a seed
#[derive(Clone, Debug, Default)]
pub struct FrameVerdict {
    /// What is wrong
    pub faults: Vec<String>,
    /// Whether a solid came out
    pub is_solid: bool,
    /// Whether it was refused for a reason that is true of it
    pub is_refused: bool,
    /// Whether no file can hold it, as bars on a grid can touch in a line
    pub has_no_file: bool,
    /// How many places were compared
    pub samples: usize,
}

/// Builds the frame of a seed and compares places around all of its bars
pub fn frame_judge(family: Framed, seed: u64) -> FrameVerdict {
    let mut v = FrameVerdict::default();
    let n = match family.net(seed) {
        Ok(n) => n,
        Err(e) => {
            v.faults.push(format!("the box was not built: {e}"));
            return v;
        }
    };
    let d = &mut Dice::new(seed ^ 0xf4a3);
    let s = match n.build() {
        Ok(s) => s,
        Err(e) if n.allows(&e, d) => {
            v.is_refused = true;
            return v;
        }
        Err(e) => {
            v.faults.push(format!("refused: {e}"));
            return v;
        }
    };
    v.is_solid = true;
    match in_file(&s) {
        Filed::Sound => {}
        Filed::TouchesItself | Filed::TooThin => v.has_no_file = true,
        Filed::Wrong(faults) => v.faults.push(format!("{faults:?}")),
    }
    if n.bodies == FrameBodies::One && s.bodies().map(|all| all.len()) != Ok(1) {
        v.faults.push("not one body".into());
    }
    for bar in 0..n.bars.len() {
        for _ in 0..LOOKS {
            let p = n.look(bar, d);
            let place = n.place_of(p);
            if place == Where::Beside {
                continue;
            }
            v.samples += 1;
            if s.contains(p) != (place == Where::Inside) {
                v.faults.push(format!("{p:?} is {place:?} the bars"));
                return v;
            }
        }
    }
    v
}
