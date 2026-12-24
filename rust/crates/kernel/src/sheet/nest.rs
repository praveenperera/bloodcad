//! Which outlines and holes of one drawing go to which of another

use crate::affine::Affine;
use crate::around::pair_turned;
use crate::budget::step;
use crate::error::ShapeError;
use crate::path::Loop;
use crate::profile::Profile;
use crate::sweep::Placed;
use crate::vector::{V3, v2};

/// How much of the size of a loop counts beside its place
///
/// It only decides between loops around one middle, such as a bracket and a bar in its mouth
const SIZE_SHARE: f64 = 0.005;

/// What an outline or a hole holds, whatever the order. Equal kinds are nested alike
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Kind(Vec<Self>);

impl Kind {
    fn of(mut held: Vec<Self>) -> Self {
        held.sort();
        Self(held)
    }
}

/// A hole of a drawing
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Hole {
    profile: usize,
    /// The loop of the profile. The outline itself is loop 0
    lap: usize,
}

/// What an outline holds
#[derive(Clone, Default)]
struct Held {
    holes: Vec<Kind>,
    /// The outline with all of its holes
    whole: Kind,
}

/// Which outlines of a drawing lie in the holes of others, as an island in a ring does
struct Nest {
    /// The innermost hole around each outline
    homes: Vec<Option<Hole>>,
    held: Vec<Held>,
}

impl Nest {
    fn new(profiles: &[Profile]) -> Result<Self, ShapeError> {
        let n = profiles.len();
        let mut homes = vec![None; n];
        let mut depths = vec![0usize; n];
        let mut least = vec![f64::INFINITY; n];
        for (j, holed) in profiles.iter().enumerate() {
            for (lap, hole) in holed.loops().iter().enumerate().skip(1) {
                step(n)?;
                let bounds = hole.bounds();
                let size = hole.area().abs();
                for (i, p) in profiles.iter().enumerate() {
                    // outlines do not touch, so any point tells where all of it lies
                    let p = p.loops()[0].curves()[0].from_point();
                    if i == j || !bounds.holds(p) || hole.winds_around(p)? == 0 {
                        continue;
                    }
                    depths[i] += 1;
                    if size < least[i] {
                        least[i] = size;
                        homes[i] = Some(Hole { profile: j, lap });
                    }
                }
            }
        }
        // from the innermost outlines outward
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_by_key(|&i| std::cmp::Reverse(depths[i]));
        let mut inside: Vec<Vec<Vec<Kind>>> = profiles
            .iter()
            .map(|p| vec![Vec::new(); p.loops().len() - 1])
            .collect();
        let mut held = vec![Held::default(); n];
        for i in order {
            let holes: Vec<Kind> = std::mem::take(&mut inside[i])
                .into_iter()
                .map(Kind::of)
                .collect();
            let whole = Kind::of(holes.clone());
            if let Some(Hole { profile, lap }) = homes[i] {
                inside[profile][lap - 1].push(whole.clone());
            }
            held[i] = Held { holes, whole };
        }
        Ok(Self { homes, held })
    }

    /// The outlines right inside a hole, or those in none
    fn outlines_in(&self, home: Option<Hole>) -> Vec<usize> {
        (0..self.homes.len())
            .filter(|&i| self.homes[i] == home)
            .collect()
    }
}

/// Outlines in one hole each of two drawings, which can only go to each other. No hole for those in
/// none
#[derive(Clone, Copy)]
struct Group {
    hole: Option<Hole>,
    next: Option<Hole>,
    /// How far the walls around them turn, in radians
    turn: f64,
}

/// The place of a loop in its drawing, turned as `place` says, with a little of its size as the
/// third measure
fn loop_mark(l: &Loop, place: Affine) -> V3 {
    let b = l.bounds();
    // both drawings lie along one plane by now, so its normal is free for the size
    place.along(b.center()) + place.normal() * (SIZE_SHARE * v2(b.width(), b.height()).len())
}

/// Two drawings with the places of their sketch planes
pub(super) struct Pairing<'a> {
    pub(super) first: &'a [Profile],
    pub(super) place: Affine,
    pub(super) next: &'a [Profile],
    pub(super) next_place: Affine,
}

impl Pairing<'_> {
    /// The outlines of the next drawing in the order of the first one, and their holes in the order
    /// of its holes. None if they do not come out even
    ///
    /// Each goes to the one at the same place. What lies in a hole stays in it, however its size
    /// changes, and only outlines that hold the same go together
    pub(super) fn paired(&self) -> Result<Option<Vec<Profile>>, ShapeError> {
        let Self { first, next, .. } = *self;
        if first.len() != next.len() {
            return Ok(None);
        }
        let (place, up) = (self.place, self.place.normal());
        let carry = self.next_place.carried(place);
        let (a, b) = (Nest::new(first)?, Nest::new(next)?);
        let marks = |loops: &[&Loop], place| -> Vec<V3> {
            loops.iter().map(|l| loop_mark(l, place)).collect()
        };
        let mut out: Vec<Option<Profile>> = vec![None; first.len()];
        // from the outside in, so that the partners of the holes around an outline are known
        let mut groups = vec![Group {
            hole: None,
            next: None,
            turn: 0.0,
        }];
        while let Some(group) = groups.pop() {
            let (here, there) = (a.outlines_in(group.hole), b.outlines_in(group.next));
            let outlines = |all: &'_ [Profile], own: &[usize], place| {
                let loops: Vec<&Loop> = own.iter().map(|&i| &all[i].loops()[0]).collect();
                marks(&loops, place)
            };
            let order = pair_turned(
                &outlines(first, &here, place),
                &outlines(next, &there, carry),
                up,
                group.turn,
                |x, y| a.held[here[x]].whole == b.held[there[y]].whole,
            )?;
            let Some(order) = order else {
                return Ok(None);
            };
            for (&i, y) in here.iter().zip(order) {
                let j = there[y];
                let (own, other) = (first[i].loops(), next[j].loops());
                let mut loops = vec![other[0].clone()];
                if own.len() > 1 {
                    let turn = Placed {
                        outline: &other[0],
                        place: self.next_place,
                    }
                    .turn_from(Placed {
                        outline: &own[0],
                        place,
                    })?;
                    let holes = |loops: &[Loop], place| {
                        let loops: Vec<&Loop> = loops[1..].iter().collect();
                        marks(&loops, place)
                    };
                    let within = pair_turned(
                        &holes(own, place),
                        &holes(other, carry),
                        up,
                        turn,
                        |k, l| a.held[i].holes[k] == b.held[j].holes[l],
                    )?;
                    let Some(within) = within else {
                        return Ok(None);
                    };
                    for (k, l) in within.into_iter().enumerate() {
                        loops.push(other[l + 1].clone());
                        let hole = |profile, lap| {
                            Some(Hole {
                                profile,
                                lap: lap + 1,
                            })
                        };
                        groups.push(Group {
                            hole: hole(i, k),
                            next: hole(j, l),
                            turn,
                        });
                    }
                }
                out[i] = Some(Profile::of_loops(loops));
            }
        }
        Ok(out.into_iter().collect())
    }
}
