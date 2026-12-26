//! Mates, which place the parts of an assembly against each other

mod geometry;
mod rule;
mod system;
mod together;

use std::fmt;

use crate::assembly::{Assembly, AssemblyError};
use crate::error::ShapeError;
use crate::ids::{Table, id};
use crate::placement::Placement;
use crate::plane::{Axis, Plane};
use crate::tolerance::REACH;
use crate::vector::V3;
use together::{Link, Links, MATE_TOLERANCE, Places, groups_of};

id! {
    /// A node of the tree as mates see it. Parents come before their children
    NodeId
}

/// A mate that cannot exist
#[derive(Clone, Debug, PartialEq)]
pub enum MateError {
    /// The assembly has no node with this name
    NoSuchNode {
        /// The name that was looked for
        node: String,
    },
    /// A mate needs two different nodes
    SameNode {
        /// The node that was named twice
        node: String,
    },
    /// A point, distance or angle that is not a number or lies beyond [`REACH`](crate::REACH)
    OutOfReach,
    /// Only a distance between planes, or a plane and a point, can be negative
    NegativeDistance {
        /// In mm
        distance: f64,
    },
    /// No mate connects a plane and an axis
    PlaneWithAxis,
    /// The chosen faces or edges are not one flat face, one cylinder, one straight line or one
    /// circle
    NoPlaneOrAxis,
    /// The faces or edges belong to another solid
    Shape(ShapeError),
}

impl From<ShapeError> for MateError {
    fn from(e: ShapeError) -> Self {
        Self::Shape(e)
    }
}

impl fmt::Display for MateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoSuchNode { node } => write!(f, "no part has the name {node}"),
            Self::SameNode { node } => write!(f, "{node} cannot be mated with itself"),
            Self::OutOfReach => f.write_str(
                "a point, distance or angle is not a number or lies farther than 1 km from the origin",
            ),
            Self::NegativeDistance { distance } => write!(
                f,
                "a distance of {distance} mm has no meaning, as only planes have a side"
            ),
            Self::PlaneWithAxis => f.write_str("no mate connects a plane and an axis"),
            Self::NoPlaneOrAxis => f.write_str(
                "these are not one flat face, one cylinder, one straight line or one circle",
            ),
            Self::Shape(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for MateError {}

/// What a face, edge or corner contributes to a mate, in the frame of its node
///
/// [`Solid::mate_faces`](crate::Solid::mate_faces) and
/// [`Solid::mate_edges`](crate::Solid::mate_edges) read it from a solid
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MateGeometry {
    /// A flat face
    Flat(Plane),
    /// The axis of a round face or edge, or a straight edge
    Line(Axis),
    /// A corner
    Point(V3),
}

/// Two pieces of geometry that can touch or keep a distance, the one that stays first
#[derive(Clone, Copy, Debug, PartialEq)]
#[expect(missing_docs, reason = "the names say what stays and what moves")]
pub enum MatePair {
    PlanePlane { stays: Plane, moves: Plane },
    PlanePoint { stays: Plane, moves: V3 },
    PointPlane { stays: V3, moves: Plane },
    PointPoint { stays: V3, moves: V3 },
    AxisAxis { stays: Axis, moves: Axis },
    AxisPoint { stays: Axis, moves: V3 },
    PointAxis { stays: V3, moves: Axis },
}

impl MatePair {
    /// Pairs geometry whose kind is only known while the program runs. Nothing connects a plane and
    /// an axis
    pub fn new(stays: MateGeometry, moves: MateGeometry) -> Result<Self, MateError> {
        use MateGeometry::{Flat, Line, Point};
        Ok(match (stays, moves) {
            (Flat(stays), Flat(moves)) => Self::PlanePlane { stays, moves },
            (Flat(stays), Point(moves)) => Self::PlanePoint { stays, moves },
            (Point(stays), Flat(moves)) => Self::PointPlane { stays, moves },
            (Point(stays), Point(moves)) => Self::PointPoint { stays, moves },
            (Line(stays), Line(moves)) => Self::AxisAxis { stays, moves },
            (Line(stays), Point(moves)) => Self::AxisPoint { stays, moves },
            (Point(stays), Line(moves)) => Self::PointAxis { stays, moves },
            (Flat(_), Line(_)) | (Line(_), Flat(_)) => return Err(MateError::PlaneWithAxis),
        })
    }
}

/// What a mate asks for
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MateRule {
    /// Planes lie in each other, facing the same or opposite ways. Axes run along each other in the
    /// same direction. A point lies on its partner
    Coincident(MatePair),
    /// The axes run along each other in the same direction
    Concentric {
        /// The axis of the part that stays
        stays: Axis,
        /// The axis of the part that moves
        moves: Axis,
    },
    /// A gap in mm, counted along the normal of a plane
    Distance {
        /// What keeps the distance
        pair: MatePair,
        /// In mm
        gap: f64,
    },
    /// The directions that the planes face are this many degrees apart
    Angle {
        /// The plane of the part that stays
        stays: Plane,
        /// The plane of the part that moves
        moves: Plane,
        /// Between the directions that they face
        degrees: f64,
    },
}

#[derive(Clone, Copy, Debug)]
struct Mate {
    stays: NodeId,
    moves: NodeId,
    rule: MateRule,
}

#[derive(Clone, Debug)]
struct MateNode {
    name: String,
    parent: Option<NodeId>,
    /// The topmost rigid node among it and those above it, which carries it along
    rigid: Option<NodeId>,
    local: Placement,
    world: Placement,
    is_fixed: bool,
}

/// The nodes of an assembly and the mates between them
#[derive(Clone, Debug)]
pub struct Mates {
    nodes: Table<NodeId, MateNode>,
    mates: Vec<Mate>,
}

/// Why mates have no solution
#[derive(Clone, Debug, PartialEq)]
pub enum MateFailure {
    /// The assembly has nothing to solve
    NoMates,
    /// These nodes hang together, but no mate joins them to a node that stands still
    Unanchored {
        /// Their names in the order of the tree, one group after the other
        nodes: Vec<String>,
    },
    /// `stays` hangs on `moves` in the tree, so they cannot move against each other
    OwnChild {
        /// The node below the other one
        stays: String,
        /// The node above it
        moves: String,
    },
    /// The search found no placement that satisfies every mate, and this one misses by the most
    Conflict {
        /// The part that stays
        stays: String,
        /// The part that moves
        moves: String,
        /// In mm and radians
        miss: f64,
    },
    /// The mates want these nodes in other places against each other than their rigid node gives them
    Torn {
        /// The rigid node above all of them
        group: String,
        /// The nodes that mates pull at
        nodes: Vec<String>,
        /// In mm and radians, by the mate that misses the most
        miss: f64,
    },
    /// The mates put this node farther than [`REACH`](crate::REACH) from the origin, as two planes that
    /// are nearly parallel do
    TooFar {
        /// Its name
        node: String,
    },
    /// The budget of the run is used up
    Shape(ShapeError),
}

impl From<ShapeError> for MateFailure {
    fn from(e: ShapeError) -> Self {
        Self::Shape(e)
    }
}

impl fmt::Display for MateFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoMates => f.write_str("there are no mates and no fixed part"),
            Self::Unanchored { nodes } => write!(
                f,
                "no mate joins {} to a part that stands still",
                nodes.join(", ")
            ),
            Self::OwnChild { stays, moves } => write!(
                f,
                "{stays} hangs on {moves}, so they cannot move against each other"
            ),
            Self::Conflict { stays, moves, miss } => write!(
                f,
                "found no place that satisfies every mate. The one between {stays} and {moves} misses by {miss} mm or radians"
            ),
            Self::Torn { group, nodes, miss } => write!(
                f,
                "the mates pull {} apart by {miss} mm or radians, and the rigid group {group} holds them together",
                nodes.join(" and ")
            ),
            Self::TooFar { node } => write!(
                f,
                "the mates only hold where {node} is farther than 1 km from the origin"
            ),
            Self::Shape(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for MateFailure {}

/// A placement for every node that satisfies every mate
#[derive(Clone, Debug)]
pub struct MateSolution {
    nodes: Vec<SolvedNode>,
    total: usize,
}

#[derive(Clone, Debug)]
struct SolvedNode {
    name: String,
    world: Placement,
    /// Set for a node with a place of its own. All others follow their parent
    is_own: bool,
    freedom: usize,
}

impl Assembly {
    /// Starts mating the nodes of the tree, from the places that the tree gives them
    pub fn mates(&self) -> Mates {
        let mut nodes: Table<NodeId, MateNode> = Table::new();
        let mut above: Vec<NodeId> = Vec::new();
        for v in self.walk() {
            above.truncate(v.depth);
            let parent = above.last().copied();
            let id = nodes.push(MateNode {
                name: v.node.name().to_owned(),
                parent,
                rigid: parent.and_then(|p| nodes[p].rigid),
                local: v.node.placement(),
                world: v.world,
                is_fixed: false,
            });
            if v.node.is_rigid() && nodes[id].rigid.is_none() {
                nodes[id].rigid = Some(id);
            }
            above.push(id);
        }
        Mates {
            nodes,
            mates: Vec::new(),
        }
    }

    /// The assembly with every node where the mates put it
    pub fn posed(mut self, solution: &MateSolution) -> Result<Self, AssemblyError> {
        self.pose_below(solution, Placement::STILL)?;
        Ok(self)
    }

    fn pose_below(
        &mut self,
        solution: &MateSolution,
        above: Placement,
    ) -> Result<(), AssemblyError> {
        let Some(solved) = solution.nodes.iter().find(|n| n.name == self.name()) else {
            return Err(AssemblyError::NoSuchNode {
                name: self.name().to_owned(),
            });
        };
        if solved.is_own {
            self.place(solved.world.then(above.inverse()));
        }
        let here = self.placement().then(above);
        self.children_mut()
            .iter_mut()
            .try_for_each(|c| c.pose_below(solution, here))
    }
}

impl Mates {
    fn node(&self, name: &str) -> Result<NodeId, MateError> {
        self.nodes
            .numbered()
            .find_map(|(i, n)| (n.name == name).then_some(i))
            .ok_or_else(|| MateError::NoSuchNode {
                node: name.to_owned(),
            })
    }

    /// Holds a node where the tree puts it. One in a rigid node holds all of that
    pub fn fix(mut self, node: &str) -> Result<Self, MateError> {
        let i = self.node(node)?;
        self.nodes[i].is_fixed = true;
        Ok(self)
    }

    /// Asks `moves` to take a place against `stays`. A node in a rigid one takes all of that along
    pub fn mate(mut self, stays: &str, moves: &str, rule: MateRule) -> Result<Self, MateError> {
        let mate = Mate {
            stays: self.node(stays)?,
            moves: self.node(moves)?,
            rule,
        };
        if mate.stays == mate.moves {
            return Err(MateError::SameNode {
                node: moves.to_owned(),
            });
        }
        if !rule.points().iter().all(|p| p.is_in_reach()) {
            return Err(MateError::OutOfReach);
        }
        match rule {
            MateRule::Angle { degrees, .. } if !degrees.is_finite() => {
                return Err(MateError::OutOfReach);
            }
            MateRule::Distance { gap, .. } if gap.is_nan() || gap.abs() > REACH => {
                return Err(MateError::OutOfReach);
            }
            MateRule::Distance { pair, gap } if gap < 0.0 && !pair.has_side() => {
                return Err(MateError::NegativeDistance { distance: gap });
            }
            _ => {}
        }
        self.mates.push(mate);
        Ok(self)
    }

    /// Finds a placement for every node that satisfies every mate, whatever their order
    ///
    /// The top node and fixed nodes stand still unless a mate moves the top node. A node that no
    /// mate moves keeps its place in its parent and goes where the parent goes. The others are
    /// placed one after another from where the tree has them, and move again together when a later
    /// mate or a loop needs it. When the first mate of a node joins two axes, the points of the
    /// axes also meet
    ///
    /// A rigid node moves with everything under it as one body, whichever of its nodes a mate names.
    /// Where the mates only hold with that body taken apart, they fail with [`MateFailure::Torn`]
    pub fn solve(&self) -> Result<MateSolution, MateFailure> {
        self.solve_bound().or_else(|e| Err(self.told_apart(e)?))
    }

    fn solve_bound(&self) -> Result<MateSolution, MateFailure> {
        if self.mates.is_empty() && !self.nodes.iter().any(|n| n.is_fixed) {
            return Err(MateFailure::NoMates);
        }
        let (inside, between): (Vec<&Mate>, Vec<&Mate>) =
            self.mates.iter().partition(|m| self.is_inside(m));
        self.check_inside(&inside)?;
        let (held, moved) = (self.held(), self.moved(&between));
        let bodies = self.bodies(&held, &moved);
        let is_still = self
            .nodes
            .ids()
            .map(|i| bodies[i].node != i || held[i] || !moved[i])
            .collect::<Table<NodeId, bool>>();
        let links = self.links(&bodies, &between)?;
        let groups = groups_of(&links, &is_still);
        self.check_anchors(&links, &groups)?;

        let mut places: Places = self.nodes.map(|n| n.world.map());
        let mut each = Table::<NodeId, usize>::filled(self.nodes.len(), 0);
        let mut total = 0;
        for parts in &groups {
            let near = links
                .iter()
                .copied()
                .filter(|l| parts.contains(&l.stays) || parts.contains(&l.moves));
            let near = Links(near.collect());
            near.place_together(&mut places, parts)?;
            let left = near.freedoms(&places, parts);
            total += left.all;
            for (&part, freedom) in parts.iter().zip(left.each) {
                each[part] = freedom;
            }
        }
        self.check_misses(&links, &between, &places)?;
        let solved = self.nodes.numbered().map(|(i, n)| {
            let above = Placement::of_rigid(places[bodies[i].node]);
            let world = bodies[i].offset.then(above);
            if !world.map().origin.is_in_reach() {
                let node = n.name.clone();
                return Err(MateFailure::TooFar { node });
            }
            Ok(SolvedNode {
                name: n.name.clone(),
                world,
                is_own: bodies[i].node == i,
                freedom: each[bodies[i].node],
            })
        });
        Ok(MateSolution {
            nodes: solved.collect::<Result<_, _>>()?,
            total,
        })
    }

    /// The node that carries a node along: the topmost rigid one, or itself
    fn carrier(&self, node: NodeId) -> NodeId {
        self.nodes[node].rigid.unwrap_or(node)
    }

    /// Whether one rigid node carries both sides of a mate, so that nothing can move for it
    fn is_inside(&self, mate: &Mate) -> bool {
        self.carrier(mate.stays) == self.carrier(mate.moves)
    }

    /// The carriers of the fixed nodes
    fn held(&self) -> Table<NodeId, bool> {
        let mut held = Table::filled(self.nodes.len(), false);
        for (i, _) in self.nodes.numbered().filter(|(_, n)| n.is_fixed) {
            held[self.carrier(i)] = true;
        }
        held
    }

    /// The carriers of the nodes that mates move
    fn moved(&self, mates: &[&Mate]) -> Table<NodeId, bool> {
        let mut moved = Table::filled(self.nodes.len(), false);
        for mate in mates {
            moved[self.carrier(mate.moves)] = true;
        }
        moved
    }

    /// The nearest node above each one that has a place of its own, or itself
    fn bodies(
        &self,
        held: &Table<NodeId, bool>,
        moved: &Table<NodeId, bool>,
    ) -> Table<NodeId, Body> {
        let mut bodies: Table<NodeId, Body> = Table::with_capacity(self.nodes.len());
        for (i, n) in self.nodes.numbered() {
            let own = Body {
                node: i,
                offset: Placement::STILL,
            };
            let body = match n.parent {
                Some(parent) if !held[i] && !moved[i] => Body {
                    node: bodies[parent].node,
                    offset: n.local.then(bodies[parent].offset),
                },
                _ => own,
            };
            bodies.push(body);
        }
        bodies
    }

    fn links(
        &self,
        bodies: &Table<NodeId, Body>,
        mates: &[&Mate],
    ) -> Result<Vec<Link>, MateFailure> {
        let link = |mate: &&Mate| {
            let [stays, moves] = [mate.stays, mate.moves].map(|i| bodies[i]);
            if stays.node == moves.node {
                return Err(MateFailure::OwnChild {
                    stays: self.nodes[mate.stays].name.clone(),
                    moves: self.nodes[mate.moves].name.clone(),
                });
            }
            let rule = mate.rule.carried(stays.offset.map());
            Ok(Link {
                stays: stays.node,
                moves: moves.node,
                // a node that moves by itself keeps every digit of its geometry
                rule: if moves.node == mate.moves {
                    rule
                } else {
                    rule.with_moves_carried(moves.offset.map())
                },
            })
        };
        mates.iter().map(link).collect()
    }

    /// Refuses mates between two nodes of one rigid node that do not hold where that has them
    fn check_inside(&self, mates: &[&Mate]) -> Result<(), MateFailure> {
        let places: Places = self.nodes.map(|n| n.world.map());
        for mate in mates {
            let link = Link {
                stays: mate.stays,
                moves: mate.moves,
                rule: mate.rule,
            };
            let miss = link.miss(&places);
            if miss > MATE_TOLERANCE {
                let name = |i: NodeId| self.nodes[i].name.clone();
                return Err(MateFailure::Torn {
                    group: name(self.carrier(mate.moves)),
                    nodes: vec![name(mate.stays), name(mate.moves)],
                    miss,
                });
            }
        }
        Ok(())
    }

    /// The failure as [`MateFailure::Torn`] if the mates of a conflict would hold with one of the rigid
    /// nodes that mates pull at taken apart. Fails when the budget ends the search for that
    ///
    /// The mate that misses the most is often at the group, so its two sides come first. In a loop all
    /// mates share the miss, and then the worst one can be far from the group that is in the way
    fn told_apart(&self, failure: MateFailure) -> Result<MateFailure, MateFailure> {
        let MateFailure::Conflict { stays, moves, miss } = &failure else {
            return Ok(failure);
        };
        let near = [moves, stays]
            .into_iter()
            .filter_map(|name| self.node(name).ok());
        let between = self.mates.iter().filter(|m| !self.is_inside(m));
        let nodes = near.chain(between.flat_map(|m| [m.moves, m.stays]));
        let mut tried: Vec<NodeId> = Vec::new();
        for group in nodes.filter_map(|i| self.nodes[i].rigid) {
            if tried.contains(&group) {
                continue;
            }
            tried.push(group);
            let mut loose = self.clone();
            for node in loose.nodes.iter_mut() {
                node.rigid = node.rigid.filter(|&own| own != group);
            }
            match loose.solve_bound() {
                Ok(_) => {
                    let is_pulled = |i: NodeId| {
                        let is_fixed = self.nodes[i].is_fixed;
                        let is_mated = self
                            .mates
                            .iter()
                            .any(|m| !self.is_inside(m) && (m.stays == i || m.moves == i));
                        self.nodes[i].rigid == Some(group) && (is_fixed || is_mated)
                    };
                    let nodes = self.nodes.ids().filter(|&i| is_pulled(i));
                    return Ok(MateFailure::Torn {
                        group: self.nodes[group].name.clone(),
                        nodes: nodes.map(|i| self.nodes[i].name.clone()).collect(),
                        miss: *miss,
                    });
                }
                Err(MateFailure::Shape(e)) => return Err(e.into()),
                Err(_) => {}
            }
        }
        Ok(failure)
    }

    /// Refuses groups that no mate joins to a node outside of them
    fn check_anchors(&self, links: &[Link], groups: &[Vec<NodeId>]) -> Result<(), MateFailure> {
        let is_loose = |parts: &&Vec<NodeId>| {
            !links
                .iter()
                .any(|l| parts.contains(&l.stays) != parts.contains(&l.moves))
        };
        let loose = groups.iter().filter(is_loose).flatten();
        let nodes: Vec<String> = loose.map(|&i| self.nodes[i].name.clone()).collect();
        if nodes.is_empty() {
            Ok(())
        } else {
            Err(MateFailure::Unanchored { nodes })
        }
    }

    /// Refuses places that miss a mate, also one that tries to move a fixed node
    fn check_misses(
        &self,
        links: &[Link],
        mates: &[&Mate],
        places: &Places,
    ) -> Result<(), MateFailure> {
        let misses = links.iter().map(|l| l.miss(places)).zip(mates);
        let worst = misses.reduce(|worst, next| if next.0 > worst.0 { next } else { worst });
        match worst {
            Some((miss, mate)) if miss > MATE_TOLERANCE => Err(MateFailure::Conflict {
                stays: self.nodes[mate.stays].name.clone(),
                moves: self.nodes[mate.moves].name.clone(),
                miss,
            }),
            _ => Ok(()),
        }
    }
}

/// The node that a node moves with, and its place there, which does not change
#[derive(Clone, Copy, Debug)]
struct Body {
    node: NodeId,
    offset: Placement,
}

impl MateSolution {
    fn node(&self, name: &str) -> Result<&SolvedNode, MateError> {
        self.nodes
            .iter()
            .find(|n| n.name == name)
            .ok_or_else(|| MateError::NoSuchNode {
                node: name.to_owned(),
            })
    }

    /// The placement of a node in the frame around the tree
    pub fn pose(&self, node: &str) -> Result<Placement, MateError> {
        Ok(self.node(node)?.world)
    }

    /// The number of independent ways that a node can still move while other nodes follow it, from 0
    /// to 6
    ///
    /// A node that stands still has none
    pub fn freedom_of(&self, node: &str) -> Result<usize, MateError> {
        Ok(self.node(node)?.freedom)
    }

    /// The number of independent ways that the assembly can still move
    ///
    /// Nodes that only move together count once
    pub fn freedom(&self) -> usize {
        self.total
    }
}

#[cfg(test)]
mod tests;
