//! Joins, cuts and intersects solids

mod assembly;
mod clean;
mod cross;
mod cutout;
mod doubt;
mod many;
mod seams;
mod thin;
mod which;

pub use doubt::BooleanDoubt;

use crate::bounds::Bounds;
use crate::budget::{Limit, check_budget, check_triangles, step};
use crate::clip::{Clipper, Weave};
use crate::error::{
    ShapeError,
    ShapeErrorKind::{Nothing, Tangled},
};
use crate::facet::DEEP;
use crate::ids::{Table, Triangle};
use crate::in_file::grain;
use crate::solid::{Draft, Solid};
use crate::tangle::FlawLimits;
use crate::tolerance::{FINEST, LEVEL, SPECK};
use crate::vector::ORIGIN;

use assembly::{Assembly, Raw, Remains, Woven};
use cross::{Hair, Nudge, Pairing, Stuck};
use cutout::Cutout;
use seams::{Cutting, Edges, Kept, ResultPoints, Rings, Source, Sources};
use thin::ROOM_TO_MOVE;
use which::{Both, Which};

/// What to do with two solids
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Operation {
    /// Material in either solid
    Union,
    /// Material in the first and not in the second
    Cut,
    /// Material in both
    Intersect,
}

/// The nudges that a Boolean tries, until one gives a result without a blemish. Nearly always the
/// first one does
///
/// A corner without a way outward can leave a film beside a face that nearly lies on its flats, but
/// hardly each way that it can go does. A solid that touches itself along an edge passes through
/// itself there when it grows, and then the other one can move. But where faces are flush, the
/// solid that moves owns them, and that should be the first one
const NUDGES: [Nudge; 9] = {
    const fn nudge(mover: Which, hair: Hair, stuck: Stuck) -> Nudge {
        Nudge { mover, hair, stuck }
    }
    [
        nudge(Which::First, Hair::Fine, Stuck::Forward),
        nudge(Which::First, Hair::Fine, Stuck::Stays),
        nudge(Which::First, Hair::Fine, Stuck::Back),
        nudge(Which::First, Hair::Wide, Stuck::Forward),
        nudge(Which::First, Hair::Wide, Stuck::Stays),
        nudge(Which::Second, Hair::Fine, Stuck::Forward),
        nudge(Which::Second, Hair::Fine, Stuck::Back),
        nudge(Which::Second, Hair::Wide, Stuck::Forward),
        nudge(Which::Second, Hair::Wide, Stuck::Stays),
    ]
};

/// What is wrong with a sound result, the mildest first
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Blemish {
    None,
    /// Triangles pass through each other, but by so little that every file takes them
    Crossed,
    /// Some triangle covers places of two faces and names only one
    Smudged,
    /// A file holds it where it is, but maybe not once it has moved, because rounding then goes
    /// another way
    Tight,
    /// A file cannot hold it. A wall, gap or edge is too thin, or triangles pass through each other
    /// too far
    Unfit,
}

impl Blemish {
    /// Whether a result with this blemish is worth another try with the nudge. Each one takes as
    /// long as the whole Boolean
    fn is_worth(self, n: Nudge) -> bool {
        match self {
            Self::None => false,
            // a file holds these as they are. A wide hair could take away a wall that it holds too,
            // and when the other solid moves, it gets all flush faces. Both are worse
            Self::Crossed | Self::Smudged | Self::Tight => {
                n.mover == Which::First && n.hair == Hair::Fine
            }
            Self::Unfit => true,
        }
    }
}

/// Which sound result a Boolean gives back
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Take {
    /// One that a file holds, if any nudge gives it
    Best,
    /// The one of the first nudge that gives any
    ///
    /// Enough for the pieces of something larger. They do not go into a file themselves, and each
    /// nudge for the sake of a file takes as long as the whole Boolean
    First,
}

/// How much of two solids a Boolean looks at
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    /// Leaves out what cannot meet the other solid and what is known to be clean
    Changed,
    /// Leaves out nothing. Takes much longer on a large part, and has to give the same result
    All,
}

/// What a Boolean does and how
#[derive(Clone, Copy, Debug)]
pub(crate) struct Task {
    pub(crate) op: Operation,
    pub(crate) look: Look,
    pub(crate) take: Take,
}

/// A solid free of tangles
pub(crate) struct Settled {
    pub(crate) solid: Solid,
    /// Whether two of its faces lie on each other with nothing between them
    skin: bool,
    /// The triangles that may be new. One without a mark is one of the inputs as it was, with the
    /// same corners. When an input is not at rest, all of its triangles have a mark
    pub(crate) changed: Table<Triangle, bool>,
    blemish: Blemish,
}

impl Solid {
    /// Material in either solid. brepjs calls this `fuse`
    ///
    /// Solids that stay apart end up as separate surfaces. Like the other two, this fails with
    /// `Nothing` when all that is left is thinner than a speck, and with `Tangled` instead of
    /// returning a damaged surface. Solids thinner than about two specks may count as nothing in
    /// all three, and this can depend on the order of the two
    ///
    /// In all three, a wall thinner than a speck can vanish between two flush faces. Both keep their
    /// numbers, and the border between them stays where it was, give or take two specks. Only where
    /// several corners lie within a speck of each other, a border can get lost, and a triangle that
    /// covers places of both has the number of only one. The shape is right there
    pub fn union(&self, other: &Self) -> Result<Self, ShapeError> {
        self.combine(other, Operation::Union, Look::Changed)
    }

    /// Material in this solid and not in the other. A solid thinner than about two specks may count as
    /// nothing, on either side
    pub fn cut(&self, tool: &Self) -> Result<Self, ShapeError> {
        self.combine(tool, Operation::Cut, Look::Changed)
    }

    /// Material in both. Fails with `Nothing` when the solids share none. What is thinner than about
    /// two specks may count as nothing, and this can depend on the order
    pub fn intersect(&self, other: &Self) -> Result<Self, ShapeError> {
        self.combine(other, Operation::Intersect, Look::Changed)
    }

    /// Any of the three. [`Look::All`] is there to test the way that leaves work out, as both have
    /// to give the same solid
    pub fn combine(&self, other: &Self, op: Operation, look: Look) -> Result<Self, ShapeError> {
        let task = Task {
            op,
            look,
            take: Take::Best,
        };
        combine_marked(self, other, task).map(|s| s.solid)
    }

    /// Whether two solids have the same points, triangles and face numbers in the same order
    pub fn is_same_as(&self, other: &Self) -> bool {
        self.points() == other.points()
            && self.corners() == other.corners()
            && self.pair() == other.pair()
            && self.face_numbers() == other.face_numbers()
    }
}

/// Joins, cuts or intersects two solids, and marks each triangle that may be new
pub(crate) fn combine_marked(p: &Solid, q: &Solid, task: Task) -> Result<Settled, ShapeError> {
    // the first sound result with the mildest blemish so far, for when no nudge gives one without
    let mut best: Option<(Settled, Blemish)> = None;
    let mut has_stuck: Option<bool> = None;
    for nudge in NUDGES {
        if let Some((_, b)) = &best
            && (task.take == Take::First || !b.is_worth(nudge))
        {
            continue;
        }
        // a corner that has a way outward goes the same way each time
        if nudge.stuck != Stuck::Forward
            && !*has_stuck.get_or_insert_with(|| p.has_stuck_corner() || q.has_stuck_corner())
        {
            continue;
        }
        check_budget()?;
        let made = match combine_moved(p, q, task, nudge) {
            Ok(made) => made,
            Err(e) => {
                let is_mild = |b| matches!(b, Blemish::Smudged | Blemish::Crossed);
                // a wide hair takes away a film that is all there is, but only a thin result is a
                // film
                let goes_on = e.kind == Tangled
                    || e.kind == Nothing && best.as_ref().is_some_and(|&(_, b)| is_mild(b));
                if goes_on {
                    continue;
                }
                return Err(e);
            }
        };
        let blemish = made.flaw(p, q, nudge)?;
        if blemish == Blemish::None {
            return Ok(made);
        }
        if best.as_ref().is_none_or(|&(_, b)| blemish < b) {
            best = Some((made, blemish));
        }
    }
    best.map(|(made, _)| made).ok_or_else(|| Tangled.into())
}

impl Settled {
    /// The worst that is wrong with a result of `p` and `q` that this nudge gave
    fn flaw(&self, p: &Solid, q: &Solid, by: Nudge) -> Result<Blemish, Limit> {
        let is_thin = |room: f64| self.solid.is_thin_near(&self.changed, room, p, q);
        let thin = if !is_thin(ROOM_TO_MOVE)? {
            Blemish::None
        } else if is_thin(1.0)? {
            Blemish::Unfit
        } else {
            Blemish::Tight
        };
        let worst = thin.max(self.blemish);
        // the search behind `blemish` misses surfaces that cross along nothing but their edges. A wide
        // hair leaves such now and then, and a fine one hardly ever and only beside some other flaw. So
        // a clean result of a fine one does not pay for the slow search
        let is_asked = by.hair == Hair::Wide || worst != Blemish::None;
        let crosses =
            is_asked && worst != Blemish::Unfit && self.solid.crosses_near(&self.changed, p, q)?;
        Ok(if crosses { Blemish::Unfit } else { worst })
    }
}

/// How often a point counts, from how often the other solid surrounds it
#[derive(Clone, Copy)]
struct Counting {
    /// How often a point outside of the other solid counts
    base: Both<i32>,
    /// What each time that the other solid surrounds it adds
    sign: i32,
}

impl Counting {
    fn of(op: Operation) -> Self {
        let (first, second, sign) = match op {
            Operation::Union => (1, 1, -1),
            Operation::Cut => (1, 0, -1),
            Operation::Intersect => (0, 0, 1),
        };
        Self {
            base: Both { first, second },
            sign,
        }
    }
}

/// The parts of both solids that can meet each other
fn near_parts(p: &Solid, q: &Solid, look: Look, hair: Hair, slack: f64) -> Both<Cutout> {
    let (a, b) = (p.bounds(), q.bounds());
    if look == Look::All {
        return Both {
            first: p.cutout_whole(a),
            second: q.cutout_whole(b),
        };
    }
    let whole = a.join(b);
    // points of the first solid look for the second one above them, and those of the second for the
    // first one below. The hair takes a point no farther than 4 of its lengths. Faces that a file
    // cannot tell apart also have to be near, as the search for them compares only what is
    let deep = SPECK.max(grain(&[whole.low, whole.high, ORIGIN]));
    let around = slack + (16.0 * hair.length()).max(2.0 * ROOM_TO_MOVE * deep);
    let (mut room_p, mut room_q): (Bounds, Bounds) = (b.grown(around), a.grown(around));
    room_p.low.z = f64::NEG_INFINITY;
    room_q.high.z = f64::INFINITY;
    Both {
        first: p.cutout(a, room_p),
        second: q.cutout(b, room_q),
    }
}

fn combine_moved(p: &Solid, q: &Solid, task: Task, nudge: Nudge) -> Result<Settled, ShapeError> {
    let whole = Both {
        first: p,
        second: q,
    };
    let room = p.bounds().join(q.bounds());
    let slack = 1e-9 * (room.size().len() + room.low.len() + room.high.len());
    let near = near_parts(p, q, task.look, nudge.hair, slack);
    let k = Pairing::new(whole, near, task.op, nudge);
    let trees = Both::from(|w| k.near[w].tree(slack + 4.0 * nudge.hair.length()));
    let hits = Both::try_from(|w| k.hits(w, &trees[w.other()]))?;
    let count = Counting::of(task.op);
    let mut points = ResultPoints::default();
    let kept = Both::try_from(|w| {
        let around = k.winding(w, &trees[w.other()], &hits[w])?;
        let times = around.map(|&n| count.base[w] + count.sign * n);
        Ok::<_, Limit>(Kept::new(times, (&k.near[w].at, k.places(w)), &mut points))
    })?;
    let hit_points = Both::from(|w| points.add_hits(&hits[w]));
    let sources = Sources::new(&k.near.first, &k.near.second);
    let mut edges = Edges::default();
    for which in Which::BOTH {
        Cutting {
            which,
            near: &k.near[which],
            whole: whole[which],
            at: k.places(which),
            kept: &kept[which],
            hits: &hits[which],
            hit_points: &hit_points[which],
            sign: count.sign,
            sources,
            points: &points,
        }
        .run(&mut edges);
    }
    edges.trace(sources, &points);
    let woven = fill_all(&k, task.op, &edges, sources, &points)?;

    // triangles that nothing crossed are not new. But one from each solid can lie on each other
    // without a crossing, so one solid counts as new wherever it is near the other, and the smaller
    // part is less to look at
    let smaller = if k.near.first.triangles.len() < k.near.second.triangles.len() {
        Which::First
    } else {
        Which::Second
    };
    let assemble = || {
        let mut together = Assembly::new(points.at.clone());
        for which in Which::BOTH {
            let near = &k.near[which];
            let old = if which == smaller {
                Table::filled(near.triangles.len(), false)
            } else {
                near.untouched(&kept[which], &hits[which], &hits[which.other()])
            };
            let one = Remains {
                which,
                whole: whole[which],
                near,
                keeps: count.base[which] == 1,
                old,
                names: match which {
                    Which::First => 0,
                    Which::Second => p.face_count(),
                },
            };
            together.add(one, &woven, sources);
        }
        together.finish(whole, &woven, &edges.rims, task.op == Operation::Cut)
    };
    let Raw { draft, mut fresh } = assemble().ok_or(Nothing)?;
    check_triangles(fresh.len())?;
    if task.look == Look::All {
        fresh = Table::filled(fresh.len(), true);
    }
    let done = proven_clean(
        draft,
        || assemble().expect("it was there before").draft,
        &fresh,
    )?;
    // a skin that came with one of the solids is not for the Boolean to judge
    if done.skin && !p.has_skin()? && !q.has_skin()? {
        return Err(Tangled.into());
    }
    Ok(done)
}

/// The steps that it takes to fill a triangle, without those of the clipper
const FILL: usize = 8;

/// Cuts what is left of each triangle near the other solid into new ones
fn fill_all(
    k: &Pairing,
    op: Operation,
    edges: &Edges,
    sources: Sources,
    points: &ResultPoints,
) -> Result<Woven, ShapeError> {
    let mut weave = Weave::default();
    let mut clipper = Clipper::new();
    clipper.next_edge = edges.all.len();
    let rings = Rings::new(&edges.all, sources);
    let mut from: Vec<Source> = Vec::new();
    for which in Which::BOTH {
        let turns = op == Operation::Cut && which == Which::Second;
        for t in k.near[which].triangles.ids() {
            step(FILL)?;
            let normal = k.near[which].normal(t, k.places(which));
            let normal = if turns { normal * -1.0 } else { normal };
            let source = sources.of(which, t);
            rings.fill(source, &points.nudged, normal, &mut clipper, &mut weave)?;
            from.resize(weave.corners.len(), source);
        }
    }
    Ok(Woven { weave, from })
}

impl Solid {
    /// The surface without specks, slivers and folds
    ///
    /// A wall close to a speck in thickness can get holes when specks are merged away, and its sides
    /// then pass through each other. So a damaged result is cleaned again with a finer speck
    pub(crate) fn settled(self) -> Result<Self, ShapeError> {
        let all = Table::filled(self.triangle_count(), true);
        let again = self.clone();
        let done = proven_clean(self.into(), || again.clone().into(), &all)?;
        Ok(done.solid)
    }

    /// The same for a surface with many needless points close to its corners, as along a seam
    ///
    /// A corner less than a speck from such a point could go to it, which tilts all faces around it.
    /// So the points that nothing needs go first
    pub(crate) fn settled_along_seams(self) -> Result<Self, ShapeError> {
        let all = Table::filled(self.triangle_count(), true);
        let bare = Draft::from(self).cleaned(&all, FINEST)?.ok_or(Nothing)?;
        bare.solid.settled()
    }
}

/// Cleans `raw` in place. `again` makes the same draft once more, as nearly no result needs a
/// second try. `fresh` marks the triangles that need a look. All others come from a solid at rest
fn proven_clean(
    raw: Draft,
    again: impl Fn() -> Draft,
    fresh: &Table<Triangle, bool>,
) -> Result<Settled, ShapeError> {
    let mut fair: Option<Settled> = None;
    let mut raw = Some(raw);
    for speck in [SPECK, SPECK / 10.0, FINEST] {
        let is_first = speck == SPECK;
        // a solid at rest is so for the first speck and no other
        let all;
        let fresh = if is_first {
            fresh
        } else {
            all = Table::filled(fresh.len(), true);
            &all
        };
        let raw = raw.take().unwrap_or_else(&again);
        let Some(clean) = raw.cleaned(fresh, speck)? else {
            if is_first {
                return Err(Nothing.into());
            }
            break;
        };
        let limits = |deep: f64| FlawLimits {
            deep,
            crease: 0.5 * speck,
            needle: 1.5 * speck,
        };
        let smudge = if clean.smudged {
            Blemish::Smudged
        } else {
            Blemish::None
        };
        let strict = clean
            .solid
            .flaws_near(&clean.changed, limits(LEVEL / 10.0))?;
        if !strict.tangled {
            let is_at_rest = is_first && clean.at_rest && !strict.doubtful;
            return Ok(Settled {
                solid: if is_at_rest {
                    clean.solid.sealed()
                } else {
                    clean.solid
                },
                skin: strict.skin,
                changed: clean.changed,
                blemish: smudge,
            });
        }
        if fair.is_some() {
            continue;
        }
        let mild = clean.solid.flaws_near(&clean.changed, limits(DEEP))?;
        if !mild.tangled {
            let far = limits(SPECK / ROOM_TO_MOVE);
            let is_far = clean.solid.flaws_near(&clean.changed, far)?.tangled;
            fair = Some(Settled {
                blemish: if is_far {
                    Blemish::Unfit
                } else {
                    smudge.max(Blemish::Crossed)
                },
                solid: clean.solid,
                skin: mild.skin,
                changed: clean.changed,
            });
        }
    }
    // a flaw too small to see is better than no result
    fair.ok_or_else(|| Tangled.into())
}

#[cfg(test)]
mod pieces;
#[cfg(test)]
mod tests;
