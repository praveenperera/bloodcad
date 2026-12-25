//! The families of work on edges, by name

use feruscad_kernel::Solid;

use super::corners::{CornerShape, Corners};
use super::feet::{FootWork, feet};
use super::leaning::LeaningPost;
use super::lids::DomedLid;
use super::plain::{Plain, PlainEdge};
use super::posts::mixed_posts;
use super::refusals::Asks;
use super::rolled::{Arms, CutPost, stands};
use super::slabs::{OtherCorner, slab_feet};
use super::{CaseError, EdgeCase};

/// A solid before and after the work on its edges
#[derive(Clone, Debug)]
pub struct Worked {
    /// Before
    pub solid: Solid,
    /// After
    pub made: Result<Solid, CaseError>,
}

/// One family of edges
#[derive(Clone, Copy, Debug)]
pub enum Edges {
    /// The crotch of an arm that leans on a pipe, with growing radii
    Arms(&'static str, Arms),
    /// All edges of a shape with corners
    Corners(&'static str, Corners),
    /// The foot of a round post that a flat wall cuts off, with a radius at each of both
    CutPosts,
    /// The feet of posts with leaning walls
    Feet(&'static str, FootWork, f64),
    /// The feet of posts with round uprights that lean by up to so many degrees
    Leaning(&'static str, f64),
    /// The outline of a rounded rectangle
    Plain(&'static str, PlainEdge),
    /// The feet of blocks close to a corner of their slab
    Slab(&'static str, OtherCorner, bool),
    /// The rim of a lid under a dome. The seed is the radius of its corners in mm
    Lids,
    /// Posts with rounded uprights, a foot and a top
    Posts,
    /// Sizes that are mostly too large
    Refusals(&'static str, CornerShape),
    /// The feet of posts on the round between a floor and a wall
    Stands,
}

const fn corners(shape: CornerShape, low: f64, high: f64, is_even: bool, skew: f64) -> Corners {
    Corners {
        shape,
        radii: (low, high),
        is_even,
        skew,
    }
}

const fn arms(count: usize, low: f64, high: f64) -> Arms {
    Arms { count, low, high }
}

/// How many posts a seed of `CutPosts` has
pub(super) const CUT_POSTS: usize = 20;
/// How many cases a seed of `Refusals` has
pub(super) const ASKS: usize = 12;
/// How many posts a seed of `Leaning` has
pub(super) const LEANING: usize = 40;

impl Edges {
    /// All of them
    pub const ALL: [Self; 34] = [
        Self::Arms("arms-steep", arms(4, 0.0, 20.0)),
        Self::Arms("arms-leaning", arms(4, 20.0, 40.0)),
        Self::Arms("arms-low", arms(6, 40.0, 60.0)),
        Self::Corners("block", corners(CornerShape::Block, 0.2, 5.0, false, 0.0)),
        Self::Corners("pocket", corners(CornerShape::Pocket, 0.5, 3.0, false, 0.0)),
        Self::Corners(
            "bars-even",
            corners(CornerShape::Bars, 0.5, 3.0, true, 40.0),
        ),
        Self::Corners("bars", corners(CornerShape::Bars, 0.5, 2.0, false, 0.0)),
        Self::Corners("post-even", corners(CornerShape::Post, 0.5, 2.0, true, 0.0)),
        Self::Corners("post", corners(CornerShape::Post, 0.5, 2.0, false, 0.0)),
        Self::CutPosts,
        Self::Feet("feet-round", FootWork::Round, 15.0),
        Self::Feet("feet-rounds", FootWork::Rounds, 0.0),
        Self::Feet("feet-rounds-lean", FootWork::Rounds, 15.0),
        Self::Feet("feet-flat", FootWork::Flat, 15.0),
        Self::Feet("feet-uneven", FootWork::Uneven, 15.0),
        Self::Leaning("leaning", 25.0),
        Self::Leaning("upright", 0.0),
        Self::Plain("bottom", PlainEdge::Bottom),
        Self::Plain("rim", PlainEdge::Rim),
        Self::Plain("floor", PlainEdge::Floor),
        Self::Plain("boss", PlainEdge::Foot),
        Self::Slab("slab-round", OtherCorner::None, false),
        Self::Slab("slab-flat", OtherCorner::None, true),
        Self::Slab("slab-below-round", OtherCorner::Below, false),
        Self::Slab("slab-below-flat", OtherCorner::Below, true),
        Self::Slab("slab-two-round", OtherCorner::OwnEdge, false),
        Self::Slab("slab-two-flat", OtherCorner::OwnEdge, true),
        Self::Lids,
        Self::Posts,
        Self::Refusals("refuse-block", CornerShape::Block),
        Self::Refusals("refuse-pocket", CornerShape::Pocket),
        Self::Refusals("refuse-bars", CornerShape::Bars),
        Self::Refusals("refuse-post", CornerShape::Post),
        Self::Stands,
    ];

    /// Its name in commands and reports
    pub fn name(self) -> &'static str {
        match self {
            Self::Arms(name, _)
            | Self::Corners(name, _)
            | Self::Feet(name, ..)
            | Self::Leaning(name, _)
            | Self::Plain(name, _)
            | Self::Slab(name, ..)
            | Self::Refusals(name, _) => name,
            Self::CutPosts => "cut-posts",
            Self::Lids => "lids",
            Self::Posts => "posts",
            Self::Stands => "stands",
        }
    }

    /// Each solid of a seed, with the work done
    pub fn results(self, seed: u64) -> Result<Vec<Worked>, CaseError> {
        let cases: Vec<EdgeCase> = match self {
            Self::Arms(_, arms) => arms
                .row(seed)?
                .iter()
                .flat_map(|arm| arm.radii.iter().map(|&r| arm.crotch.case(r)))
                .collect::<Result<_, _>>()?,
            Self::Corners(_, c) => c.cases(seed)?,
            Self::CutPosts => CutPost::row(seed, CUT_POSTS)
                .iter()
                .map(CutPost::case)
                .collect::<Result<_, _>>()?,
            Self::Feet(_, work, lean) => feet(seed, work, lean)?
                .into_iter()
                .map(|f| f.case)
                .collect(),
            Self::Leaning(_, tilt) => LeaningPost::row(seed, LEANING, tilt)
                .iter()
                .map(LeaningPost::case)
                .collect::<Result<_, _>>()?,
            Self::Plain(_, edge) => Plain::row(seed, edge)?
                .into_iter()
                .map(|p| p.case)
                .collect(),
            Self::Slab(_, other, is_flat) => slab_feet(seed, other, is_flat)?
                .into_iter()
                .map(|f| f.case)
                .collect(),
            Self::Lids => {
                let lid = DomedLid::new(seed as f64)?;
                lid.radii().map(|r| lid.case(r)).to_vec()
            }
            Self::Posts => {
                return Ok(mixed_posts(seed)?
                    .into_iter()
                    .flat_map(|p| [(p.bare.clone(), p.at_once), (p.bare, p.after)])
                    .map(|(solid, made)| Worked {
                        solid,
                        made: made.map_err(CaseError::Edge),
                    })
                    .collect());
            }
            Self::Refusals(_, shape) => Asks::new(shape, seed)
                .take(ASKS)
                .collect::<Result<_, _>>()?,
            Self::Stands => stands(seed)?
                .iter()
                .map(|(foot, radius)| foot.case(*radius))
                .collect::<Result<_, _>>()?,
        };
        Ok(cases
            .into_iter()
            .map(|c| Worked {
                made: c.made(),
                solid: c.solid,
            })
            .collect())
    }
}
