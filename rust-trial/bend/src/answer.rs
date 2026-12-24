//! What a load does to a part, from two sizes of cubes

use crate::bend::{Bent, Case, Trouble, bend};
use crate::cubes::Cubes;
use crate::fronts::Plan;
use crate::lines::{Skin, V3, unit};

/// How many multiplications and numbers one answer may take: about two seconds and 400 MB
pub const MOST_WORK: f64 = 16e9;
const MOST_ROOM: f64 = 45e6;
/// Cubes across the usual wall of a part, for a start, and the smallest cubes, in mm
const ACROSS: f64 = 2.5;
const LEAST: f64 = 0.3;
/// With fewer cubes than this across the wall that matters, nothing is said
const FEWEST: f64 = 0.45;
/// A slot narrower than this share of a cube may be closed. Seen at a slant it looks up to 1.7 times as wide
const SHUT: f64 = 0.2;
/// Below this share, what lies behind the skin does not matter
const HOLLOW: f64 = 0.02;
/// The arms beside a slot narrower than a cube hang together for up to a cube more than they do, so they move too little.
/// Hairpins with such slots move up to this much farther than the other margins allow for
const PINCHED: f64 = 1.25;

/// How far off the strain and the movement are at worst, as measured on bars, rods, tubes, rings and disks with known answers.
/// Fewer cubes across the wall that matters tell less
fn off(cubes: f64) -> (f64, f64) {
    if cubes >= 1.5 {
        (1.15, 1.1)
    } else if cubes >= 0.9 {
        (1.35, 1.15)
    } else {
        (1.5, 1.3)
    }
}

/// How a part bends under its load at two sizes of cubes, for 1 N and plastic of stiffness 1
#[derive(Debug)]
pub struct Answer {
    pub fine: Bent,
    pub rough: Bent,
    /// What is at the worst place along the layers, and at that between them
    pub near: (Near, Near),
}

/// What is at the place that is used the most, if that has a remedy of its own
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Near {
    Nothing,
    /// Behind the skin, in what is only partly filled
    Inside,
    SharpCorner,
    Load,
    Hold,
}

/// A number that lies somewhere between two others
#[derive(Debug, Clone, Copy)]
pub struct Between {
    pub low: f64,
    pub high: f64,
}

impl Between {
    pub fn has(self, x: f64) -> bool {
        self.low <= x && x <= self.high
    }
}

/// What a load of 1 N does to a part of a plastic with stiffness 1 that takes a strain of 1
#[derive(Debug, Clone, Copy)]
pub struct Told {
    /// The share of what the material takes that is used. Above 1, it is too much
    pub uses: Between,
    /// Whether the pull between layers decides, and not all stress together
    pub layers: bool,
    pub near: Near,
    /// How far the loaded places move, in mm
    pub moves: Between,
}

impl Skin {
    /// How a part bends, with no more than so much work
    pub fn bends(&self, k: &Case, most: f64) -> Result<Answer, Trouble> {
        let mut start = 2.0 * self.volume / self.area / ACROSS;
        // behind the skin, strain changes over a much shorter way than the part is thick
        if k.print.share() < 1.0 {
            start = start.min(k.print.skin());
        }
        let (size, c, p) = self.laid_open(start.max(LEAST), most)?;
        let mut fine = bend(self, c, p, k)?;
        // the place that matters may lie in a thinner wall than most of the part
        let need = (fine.wall() / 2.0).max(LEAST);
        let mut rough = None;
        if need < 0.8 * size {
            let (closer, c, p) = self.laid_open(need, most)?;
            if closer < 0.8 * size {
                rough = Some(std::mem::replace(&mut fine, bend(self, c, p, k)?));
            }
        }
        let cubes = fine.wall() / fine.size;
        if cubes < FEWEST {
            return Err(Trouble::TooThin { wall: fine.wall(), size: fine.size });
        }
        let rough = match rough {
            Some(b) => b,
            None => {
                let (_, c, p) = self.laid(fine.size * if cubes > 1.5 { 1.4 } else { 1.2 }, most)?;
                bend(self, c, p, k)?
            }
        };
        if let Some(slot) = rough.slot
            && slot < SHUT
        {
            return Err(Trouble::Slot { wide: slot * rough.size, size: rough.size });
        }
        let near = (self.near(fine.along.at, k), self.near(fine.across.at, k));
        Ok(Answer { fine, rough, near })
    }

    fn near(&self, at: V3, k: &Case) -> Near {
        if k.print.share() < 1.0 {
            let (t, far) = self.nearest(at);
            if far > k.print.depth(unit(self.out(t))) {
                return Near::Inside;
            }
        }
        if self.is_sharp_at(at) {
            Near::SharpCorner
        } else if k.pushes.iter().any(|p| self.touches(p.spot, at)) {
            Near::Load
        } else if k.holds.iter().any(|&h| self.touches(h, at)) {
            Near::Hold
        } else {
            Near::Nothing
        }
    }

    /// The same with cubes small enough to see every slot
    fn laid_open(&self, size: f64, most: f64) -> Result<(f64, Cubes, Plan), Trouble> {
        let (own, c, p) = self.laid(size, most)?;
        // the larger cubes of the second look have to see it as well
        let Some(slot) = c.slot.filter(|slot| !(*slot >= 1.5 * SHUT)) else {
            return Ok((own, c, p));
        };
        let (own, c, p) = self.laid((slot * own / (1.6 * SHUT)).max(LEAST), most)?;
        if let Some(slot) = c.slot
            && slot < SHUT
        {
            return Err(Trouble::Slot { wide: slot * own, size: own });
        }
        Ok((own, c, p))
    }

    /// The part in cubes of about this size, or of the smallest one above it that is not too much work
    ///
    /// Starts with large cubes, which cost next to nothing, and goes on to smaller ones for as long as there is work left
    pub fn laid(&self, size: f64, most: f64) -> Result<(f64, Cubes, Plan), Trouble> {
        let wall = 2.0 * self.volume / self.area;
        // more cubes than this are too much work in any shape
        let least = size.max((self.volume / 60000.0).powf(1.0 / 3.0));
        let mut own = least.max((self.volume / 2500.0).powf(1.0 / 3.0));
        let mut best: Option<(f64, Cubes, Plan)> = None;
        // the largest size that was too much work, and the smallest one that was not, or that lost some of the part
        let (mut dear, mut cheap) = (0.0f64, f64::INFINITY);
        for _ in 0..12 {
            let c = Cubes::new(self, own);
            let mut filled = 0.0;
            for b in &c.bits {
                filled += b.share;
            }
            let mut next;
            if (filled * own.powf(3.0) / self.volume - 1.0).abs() > 0.05 {
                // cubes larger than most walls lose some of them, and smaller ones only what is not clear
                if own <= wall {
                    return Err(Trouble::Open);
                }
                cheap = own;
                next = 0.6 * own;
            } else {
                let p = Plan::new(&c);
                let much = (p.work() / most).max(p.room() as f64 / MOST_ROOM);
                if much <= 1.0 {
                    best = Some((own, c, p));
                    cheap = own;
                    next = own * much.powf(0.22);
                } else {
                    dear = own;
                    next = own * much.powf(0.22).max(1.05);
                }
            }
            if own == least && dear < own {
                break;
            }
            if next <= dear || next >= cheap {
                next = (dear.max(least) * cheap.min(4.0 * own)).sqrt();
            }
            next = next.max(least);
            // a few percent are not worth another look
            if best.is_some() && next > 0.96 * cheap {
                break;
            }
            own = next;
        }
        best.ok_or(Trouble::TooThin { wall, size: own })
    }
}

impl Bent {
    /// The thinnest wall that one of the two worst places lies in
    pub fn wall(&self) -> f64 {
        self.along.wall.min(self.across.wall)
    }
}

impl Answer {
    /// What the load of the case does to the part. The answer has to be the one to the same case
    pub fn told(&self, k: &Case) -> Told {
        let (fine, rough) = (&self.fine, &self.rough);
        // a skin around a softer inside is a thin wall too, but the cubes hold its two sides apart whatever their size
        let mut cubes = fine.wall() / fine.size;
        if fine.inside >= HOLLOW {
            cubes = cubes.min(3.0 * k.print.skin() / fine.size);
        }
        let (off, loose) = off(cubes);
        // the way that the finer cubes find worse
        let layers = fine.across.much > fine.along.much;
        let one = fine.along.much.max(fine.across.much);
        let two = rough.along.much.max(rough.across.much);
        let pinched = match fine.slot {
            None => 1.0,
            Some(wide) if wide < 0.5 => 2.0 * PINCHED,
            Some(_) => PINCHED,
        };
        let soft = fine.gives.max(rough.gives) * loose * pinched;
        let hard = fine.gives.min(rough.gives) / loose;
        Told {
            uses: Between { low: one.min(two) / off, high: one.max(two) * off },
            layers,
            near: if layers { self.near.1 } else { self.near.0 },
            moves: Between { low: hard, high: soft },
        }
    }
}
