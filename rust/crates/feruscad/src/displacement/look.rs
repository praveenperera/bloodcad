//! The extreme poses of two parts, for which no bound proves that they keep their gap

use feruscad_kernel::V3;

use super::check::{Judged, Near, Open, Scene, in_budget};
use super::envelope::{PlayEnvelope, probes, support};
use super::offset::{Offset, placement, unit};
use crate::fault::{Fault, Result};

/// How often the two take aim at each other again after they went off
const ROUNDS: u32 = 3;

/// What came of all the poses of one pair
pub(super) struct Look<'s, 'a> {
    scene: &'s Scene<'a>,
    pub(super) open: &'s Open,
    gap: f64,
    done: Vec<[Offset; 2]>,
    /// How many of them could be told
    pub(super) poses: usize,
    /// The pose in which the two come nearest
    pub(super) worst: Option<([Offset; 2], Near)>,
    /// The worst pose that does not keep the gap
    pub(super) failed: Option<([Offset; 2], Near)>,
    pub(super) unknown: Option<String>,
}

impl<'s, 'a> Look<'s, 'a> {
    /// Looks at the poses that are likely to be the worst ones
    ///
    /// The two first go straight at each other where they are nearest. Then come the limits of each play
    /// alone, and all of them together toward the faces, edges and corners of a cube. A search over a
    /// whole motion ends at the first pose that fails, since each of them takes long. Of parts that stand
    /// still it is the worst one
    pub(super) fn over(scene: &'s Scene<'a>, open: &'s Open, gap: f64) -> Result<Self> {
        let mut look = Self {
            scene,
            open,
            gap,
            done: vec![[Offset::NONE; 2]],
            poses: 0,
            worst: None,
            failed: None,
            unknown: None,
        };
        look.at_each_other()?;
        for pose in look.others()? {
            if look.is_over() {
                break;
            }
            look.judge(pose)?;
        }
        Ok(look)
    }

    fn is_over(&self) -> bool {
        self.failed.is_some() && self.scene.moves()
    }

    /// The nearest points of the two in a pose, if it is a new one and anybody can tell
    fn judge(&mut self, pose: [Offset; 2]) -> Result<Option<Near>> {
        in_budget()?;
        let is_known = |other: &[Offset; 2]| other[0].is_near(pose[0]) && other[1].is_near(pose[1]);
        if self.done.iter().any(is_known) {
            return Ok(None);
        }
        self.done.push(pose);
        let near = match self.scene.judge(self.open.pair, pose, self.gap)? {
            Judged::Unknown(why) => {
                self.unknown.get_or_insert(why);
                return Ok(None);
            }
            Judged::KeepsSome | Judged::Together => {
                self.poses += 1;
                return Ok(None);
            }
            Judged::Keeps(near) => near,
            Judged::Fails(near) => {
                if self.failed.is_none_or(|(_, worst)| near.is_worse(worst)) {
                    self.failed = Some((pose, near));
                }
                near
            }
        };
        self.poses += 1;
        if self.worst.is_none_or(|(_, worst)| near.is_worse(worst)) {
            self.worst = Some((pose, near));
        }
        Ok(Some(near))
    }

    /// Lets the two go toward each other where they are nearest. Then another place can be the nearest
    /// one, so they take aim again from there
    fn at_each_other(&mut self) -> Result<()> {
        let mut from = self.open.near.map(|near| ([Offset::NONE; 2], near));
        for _ in 0..ROUNDS {
            let Some((pose, near)) = from else { break };
            if self.is_over() || near.gap <= 0.0 {
                break;
            }
            let [a, b] = self.scene.solids(self.open.pair, pose, near.at)?;
            let closest = a
                .closest_points(&b)
                .map_err(|e| Fault::of_shape("play", e.into()))?;
            let way = unit(closest.second - closest.first);
            if way.len() <= 0.0 {
                break;
            }
            let ends = [(closest.first, way), (closest.second, way * -1.0)];
            let mut next = [Offset::NONE; 2];
            for (k, (p, way)) in ends.into_iter().enumerate() {
                let body = self.open.pair[k];
                let place = self.scene.place(body, near.at)?;
                let back = placement(pose[k].around(place))?.inverse();
                next[k] = self.aimed(body, back.point(p), near.at, way)?;
            }
            from = self.judge(next)?.map(|near| (next, near));
        }
        Ok(())
    }

    /// The offset that carries a point of a part as modeled farthest that way
    fn aimed(&self, body: usize, p: V3, at: Option<f64>, way: V3) -> Result<Offset> {
        let Some(own) = self.scene.envelope(body) else {
            return Ok(Offset::NONE);
        };
        let place = self.scene.place(body, at)?;
        let back = placement(place)?.inverse().map();
        Ok(own.aimed(p, place, back, way))
    }

    /// Every other pose to look at
    fn others(&self) -> Result<Vec<[Offset; 2]>> {
        let pair = self.open.pair;
        let singles = pair.map(|i| {
            self.scene
                .envelope(i)
                .map_or_else(Vec::new, PlayEnvelope::singles)
        });
        let [one, other] = singles;
        let mut all: Vec<[Offset; 2]> = one.into_iter().map(|o| [o, Offset::NONE]).collect();
        all.extend(other.into_iter().map(|o| [Offset::NONE, o]));
        let at = self.open.near.map_or(self.scene.start(), |near| near.at);
        for way in probes() {
            let mut pose = [Offset::NONE; 2];
            for (k, way) in [way, way * -1.0].into_iter().enumerate() {
                let back = placement(self.scene.place(pair[k], at)?)?.inverse().map();
                let p = support(self.scene.points(pair[k]), back.vector(way));
                pose[k] = self.aimed(pair[k], p, at, way)?;
            }
            all.push(pose);
        }
        Ok(all)
    }
}
