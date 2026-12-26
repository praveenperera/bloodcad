//! Looks for the witness of a claim, or for one against it

use std::sync::Arc;

use feruscad_kernel::{Affine, Limit, ShapeError, ShapeErrorKind, Solid, V3, check_budget};
use feruscad_units::Length;

use super::hull::{SPARE, nearest};
use super::shape::Shape;
use super::way_out::{NoWay, Separation, Wanted, find};
use super::{Claim, DEEPEST, Filed, UnsupportedReason};

/// Parts closer than this count as touching, in mm. Rounding for a file moves a corner by less
const TOUCHING: f64 = 1e-5;

/// How far a part that touches another one goes before it has to be free, in mm. It is a little less
/// than the depth that a claim allows, which leaves room for rounding
const FREEING: f64 = 0.99 * DEEPEST;

/// How much smaller a ball is told than it was found, in mm. The file has the corners of the parts
/// rounded a little, and the ball was found without that
const BALL_SPARE: f64 = 2e-5;

/// Why a claim holds
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Proof {
    Clearance { separation: Separation },
    NoOverlap(Freed),
    Contact { free: Freed, touch: Touch },
}

/// How a part gets free of another one
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Freed {
    /// How far it goes first, in mm. Zero for parts with a gap
    pub(super) by: f64,
    pub(super) separation: Separation,
}

/// Why a claim does not hold
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Counter {
    Near(Touch),
    Shared(SharedBall),
    Apart(Separation),
}

/// A place on each part, close to each other
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Touch {
    pub(super) first: OnTriangle,
    pub(super) second: OnTriangle,
}

/// A place on a triangle, and where that is
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct OnTriangle {
    pub(super) triangle: usize,
    pub(super) weights: [f64; 3],
    pub(super) at: V3,
}

/// A ball inside of both parts
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct SharedBall {
    pub(super) center: V3,
    pub(super) radius: f64,
}

/// What came of the search
#[derive(Clone, Debug)]
pub(super) enum Found {
    For(Proof),
    Against(Counter),
    Nothing(UnsupportedReason),
}

/// What the kernel says about two parts. It only decides what to look for
enum Standing {
    /// This far apart
    Apart(f64),
    /// They touch, are in each other, or the kernel cannot tell
    Together,
}

/// Two parts for one claim, the second one moved as the claim wants
struct Pair<'a> {
    first: &'a Filed<'a>,
    second: &'a Filed<'a>,
    shape: Arc<Shape>,
    moved: V3,
    /// What to try before all other ways
    ways: Vec<V3>,
}

impl From<NoWay> for UnsupportedReason {
    fn from(why: NoWay) -> Self {
        match why {
            NoWay::Blocked => Self::NoStraightWay,
            NoWay::TooLong => Self::TooManyPieces,
            NoWay::Stopped(why) => Self::Stopped(why.to_string()),
        }
    }
}

impl From<Limit> for UnsupportedReason {
    fn from(limit: Limit) -> Self {
        Self::Stopped(limit.to_string())
    }
}

/// Looks for what proves or refutes a claim about two parts. `ways` are those that the design takes the
/// second part off by
pub(super) fn search(
    claim: &Claim,
    first: &Filed<'_>,
    second: &Filed<'_>,
    mut ways: Vec<V3>,
) -> Found {
    if let Err(e) = check_budget() {
        return Found::Nothing(stopped(&e));
    }
    let moved = match claim {
        Claim::Clearance { second_moved, .. } => (*second_moved).into(),
        Claim::NoOverlap { .. } | Claim::Contact { .. } => feruscad_kernel::ORIGIN,
    };
    ways.insert(0, moved);
    let pair = Pair {
        first,
        second,
        ways,
        shape: if moved.len() == 0.0 {
            second.shape.clone()
        } else {
            Arc::new(second.shape.moved(moved))
        },
        moved,
    };
    let found = match claim {
        Claim::Clearance { min_gap, .. } => pair.clearance(min_gap.gap().in_mm()),
        Claim::NoOverlap { .. } => pair.free().map(|own| match own {
            Ok(free) => Found::For(Proof::NoOverlap(free)),
            Err(ball) => Found::Against(Counter::Shared(ball)),
        }),
        Claim::Contact { max_gap, .. } => pair.contact(*max_gap),
    };
    found.unwrap_or_else(Found::Nothing)
}

type Search<T> = Result<T, UnsupportedReason>;

impl Pair<'_> {
    fn way_out(&self, wanted: Wanted) -> Result<Separation, NoWay> {
        let found = find(&self.first.shape, &self.shape, wanted, &self.ways);
        found.map(|(separation, _)| separation)
    }

    /// The second part as a solid of the kernel, where the claim has it
    fn other(&self) -> Search<Solid> {
        let made = self.second.piece.placed.moved(Affine::shift(self.moved));
        made.map_err(|e| stopped(&e))
    }

    fn standing(&self) -> Search<Standing> {
        let gap = self.first.piece.placed.gap_to(&self.other()?)?;
        Ok(gap.map_or(Standing::Together, Standing::Apart))
    }

    fn clearance(&self, least: f64) -> Search<Found> {
        let wanted = Wanted {
            start: 0.0,
            gap: least + SPARE,
        };
        // one plane tells most pairs, and the kernel takes longer
        let blocked = match self.way_out_by_plane(wanted) {
            Some(separation) => return Ok(Found::For(Proof::Clearance { separation })),
            None => self.standing()?,
        };
        if let Standing::Apart(gap) = blocked
            && gap >= least
        {
            let separation = self.way_out(wanted)?;
            return Ok(Found::For(Proof::Clearance { separation }));
        }
        let touch = self.closest()?;
        if touch.apart() < least {
            return Ok(Found::Against(Counter::Near(touch)));
        }
        // a part that lies deep in another one is far from its surface
        Ok(match self.shared(0.0)? {
            Some(ball) => Found::Against(Counter::Shared(ball)),
            None => Found::Nothing(UnsupportedReason::TooClose),
        })
    }

    fn way_out_by_plane(&self, wanted: Wanted) -> Option<Separation> {
        let found = super::hull::slab(&self.first.shape.points, &self.shape.points, wanted.gap)?;
        Some(Separation::Plane(found.into()))
    }

    /// How the second part gets free, or a ball that shows how deep it is in the first one
    fn free(&self) -> Search<Result<Freed, SharedBall>> {
        let apart = Wanted {
            start: 0.0,
            gap: TOUCHING,
        };
        if let Some(separation) = self.way_out_by_plane(apart) {
            return Ok(Ok(Freed {
                by: 0.0,
                separation,
            }));
        }
        let wanted = match self.standing()? {
            Standing::Apart(gap) if gap > TOUCHING => apart,
            Standing::Apart(_) | Standing::Together => {
                if let Some(ball) = self.shared(DEEPEST)? {
                    return Ok(Err(ball));
                }
                Wanted {
                    start: FREEING,
                    gap: TOUCHING,
                }
            }
        };
        let separation = self.way_out(wanted)?;
        Ok(Ok(Freed {
            by: wanted.start,
            separation,
        }))
    }

    fn contact(&self, most: Length) -> Search<Found> {
        let most = most.in_mm();
        let far = Wanted {
            start: 0.0,
            gap: most + SPARE,
        };
        if let Some(separation) = self.way_out_by_plane(far) {
            return Ok(Found::Against(Counter::Apart(separation)));
        }
        let free = match self.free()? {
            Ok(free) => free,
            Err(ball) => return Ok(Found::Against(Counter::Shared(ball))),
        };
        let touch = self.closest()?;
        if touch.apart() <= most {
            return Ok(Found::For(Proof::Contact { free, touch }));
        }
        let separation = self.way_out(far)?;
        Ok(Found::Against(Counter::Apart(separation)))
    }

    /// The places where both parts are closest, on the triangles of the files
    fn closest(&self) -> Search<Touch> {
        let near = self.first.piece.placed.closest_points(&self.other()?)?;
        let first = on(self.first.shape.triangles(), near.first);
        // from there, as the triangles of the files lie a little elsewhere
        let second = on(self.shape.triangles(), first.at);
        Ok(Touch { first, second })
    }

    /// A ball inside of both parts that is wider than this, or none
    ///
    /// It is looked for in one body of each part, as in a file each body has a surface of its own
    fn shared(&self, wider: f64) -> Search<Option<SharedBall>> {
        let there = |filed: &Filed<'_>, by: V3| -> Search<Vec<Solid>> {
            let place = filed.piece.assemble.then(Affine::shift(by));
            let bodies = filed.piece.bodies.iter();
            bodies
                .map(|b| b.solid().kernel().moved(place).map_err(|e| stopped(&e)))
                .collect()
        };
        let (first, second) = (
            there(self.first, feruscad_kernel::ORIGIN)?,
            there(self.second, self.moved)?,
        );
        let mut best: Option<SharedBall> = None;
        for a in &first {
            for b in &second {
                let common = match a.intersect(b) {
                    Ok(common) => common,
                    Err(e) if e.is_over_budget() => return Err(stopped(&e)),
                    // nothing is shared, or nobody can tell what, and then there is no ball
                    Err(_) => continue,
                };
                let over = wider / 2.0 + BALL_SPARE;
                let over = best.map_or(over, |own| own.radius + BALL_SPARE);
                if let Some(ball) = common.widest_ball(over, f64::INFINITY) {
                    best = Some(SharedBall {
                        center: ball.center,
                        radius: ball.radius - BALL_SPARE,
                    });
                }
            }
        }
        Ok(best)
    }
}

/// A limit of the budget, or a step of the kernel that failed. Neither says anything about the claim
fn stopped(e: &ShapeError) -> UnsupportedReason {
    match e.kind {
        ShapeErrorKind::OverBudget(limit) => limit.into(),
        _ => UnsupportedReason::Stopped(e.to_string()),
    }
}

impl Touch {
    pub(super) fn apart(&self) -> f64 {
        (self.second.at - self.first.at).len()
    }
}

/// The place on some triangles that is nearest to a point
fn on(triangles: &[[V3; 3]], p: V3) -> OnTriangle {
    let place = |(triangle, corners): (usize, &[V3; 3])| {
        let weights = nearest(&corners.map(|c| c - p));
        let weights = [weights[0], weights[1], weights[2]];
        let [a, b, c] = *corners;
        let at = a * weights[0] + b * weights[1] + c * weights[2];
        OnTriangle {
            triangle,
            weights,
            at,
        }
    };
    let all = triangles.iter().enumerate().map(place);
    all.min_by(|a, b| (a.at - p).len().total_cmp(&(b.at - p).len()))
        .expect("a shape has triangles")
}
