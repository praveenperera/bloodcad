//! One step of the work: the tool cut away from a solid or joined to it, and what has to hold
//! afterwards

use std::collections::HashSet;

use crate::bounds::Bounds;
use crate::edge::build::{ChainId, EdgeMade};
use crate::edge::error::Flaw;
use crate::edge::roll::Sags;
use crate::edge::walk::SAME_FACE;
use crate::edge::work::{EdgeChain, EdgeForm, EdgeWork, Turn};
use crate::error::ShapeErrorKind;
use crate::gap::{point_triangle_gap2, segment_gap2};
use crate::ids::{Id, PointId, Side, Table, Triangle};
use crate::mesh::height_and_normal;
use crate::solid::{Shell, Shells, Solid};
use crate::tolerance::{LEVEL, SPECK};
use crate::tree::BoxTree;
use crate::vector::V3;

/// How far a point on a flat face may be off the result, in mm. A round that has gone past it by
/// 0.02 mm is so far away
const FLAT_CONTACT: f64 = 1e-4;

/// In the corner of a box the ball moves by the root of 3 times the error of the faces, and along an
/// edge by the root of 2 times
const MORE_AT_CORNERS: f64 = 1.25;

/// The surface of a solid, to ask what lies near a point
struct Skin<'a> {
    solid: &'a Solid,
    tree: BoxTree,
}

impl<'a> Skin<'a> {
    fn of(solid: &'a Solid) -> Self {
        Self {
            solid,
            tree: solid.tree(0.0),
        }
    }

    /// The triangles that come as close to a point as `slack`
    fn near(&self, p: V3, slack: f64) -> impl Iterator<Item = Triangle> {
        let (mut stack, mut found) = (Vec::new(), Vec::new());
        self.tree
            .collect(Bounds::point(p).grown(slack), &mut stack, &mut found);
        found
            .into_iter()
            .map(|t| Triangle::new(t as usize))
            .filter(move |&t| point_triangle_gap2(p, self.solid.triangle(t)) <= slack * slack)
    }

    fn touches(&self, p: V3, slack: f64) -> bool {
        self.near(p, slack).next().is_some()
    }
}

/// The exact places of all points of a solid
fn places_of(s: &Solid) -> HashSet<[u64; 3]> {
    s.points().iter().map(|p| p.key()).collect()
}

/// Whether a triangle of a result is a part of another triangle
///
/// One that only crosses it is none, even where its middle lies on the line between both, and nor is
/// one without a width
fn lies_on(t: [V3; 3], whole: [V3; 3]) -> bool {
    let middle = (t[0] + t[1] + t[2]) * (1.0 / 3.0);
    if point_triangle_gap2(middle, whole) >= SPECK * SPECK {
        return false;
    }
    let [(width, facing), (height, normal)] =
        [t, whole].map(|[a, b, c]| height_and_normal(a, b, c));
    // a sliver has no plane
    width >= SPECK
        && (height < SPECK
            || facing.dot(normal).abs() > SAME_FACE
                && t.iter()
                    .all(|&p| (p - whole[0]).dot(normal).abs() < 2.0 * SPECK))
}

/// The width of the widest patch among some triangles, as the area for each mm of its length
fn widest_patch(s: &Solid, mut is_left: Table<Triangle, bool>) -> f64 {
    let mut widest: f64 = 0.0;
    for first in is_left.ids() {
        if !std::mem::take(&mut is_left[first]) {
            continue;
        }
        let (mut area, mut bounds, mut next) = (0.0, Bounds::of(&s.triangle(first)), vec![first]);
        while let Some(t) = next.pop() {
            area += 0.5 * s.normal(t).len();
            bounds = bounds.join(Bounds::of(&s.triangle(t)));
            for h in t.sides() {
                let other = s.pair()[h].triangle();
                if std::mem::take(&mut is_left[other]) {
                    next.push(other);
                }
            }
        }
        widest = widest.max(area / bounds.size().len());
    }
    widest
}

impl EdgeWork<'_> {
    /// Cuts away or fills the chosen edges, which all bulge the same way
    pub(super) fn apply(self) -> Result<Solid, Flaw> {
        let whole = self.chains()?;
        let turn = whole.first().ok_or(Flaw::TooLarge)?.turn;
        if whole.iter().any(|c| c.turn != turn) {
            return Err(Flaw::BadEdge);
        }
        // a ring has no start, so stops along it have no place
        if let EdgeForm::All(shape) = self.form
            && shape.is_round()
            && shape.even_radius().is_none()
            && whole.iter().any(|c| c.is_closed)
        {
            return Err(Flaw::BadEdge);
        }
        let (chains, miters) = self.mitered(whole);
        let chains = Table::from(chains);
        let made = self.tool(&chains, &miters, turn)?;
        let step = Step {
            work: self,
            chains: &chains,
            made: &made,
            old: Skin::of(self.solid),
        };
        step.check_change(turn)?;
        let blur = self.blur(&chains);
        let marked = (blur > 0.0).then(|| made.tool.clone().with_blur(blur));
        let tool = marked.as_ref().unwrap_or(&made.tool);
        let raw = match turn {
            Turn::Outer => self.solid.cut(tool)?,
            Turn::Inner => self.solid.union(tool)?,
        };
        let result = step.without_slivers(step.without_chips(raw)?)?;
        if step.shows_back(&result) {
            return Err(Flaw::TooLarge);
        }
        step.check_contacts(&result)?;
        Ok(result.proven_near(self.solid, made.tool.bounds())?)
    }
}

impl EdgeWork<'_> {
    /// How far the new faces may be off because a grid put the ones beside them off
    ///
    /// The ball that touches two faces moves by more than they do, the more so the sharper the edge
    /// is
    fn blur(self, chains: &Table<ChainId, EdgeChain>) -> f64 {
        let s = self.solid;
        let beside = |&h: &Side| {
            let sides = [h.triangle(), s.pair()[h].triangle()];
            let [one, other] = sides.map(|t| s.normal(t).unit());
            let error = sides.map(|t| s.grid_error(s.face_numbers()[t]));
            let error = error[0].max(error[1]);
            error * MORE_AT_CORNERS * (2.0 / (1.0 + one.dot(other)).max(1e-3)).sqrt()
        };
        let sides = chains.iter().flat_map(|c| &c.sides);
        sides.map(beside).fold(0.0, f64::max)
    }
}

/// A tool on its way to the solid
struct Step<'a> {
    work: EdgeWork<'a>,
    chains: &'a Table<ChainId, EdgeChain>,
    made: &'a EdgeMade,
    /// The solid before the step
    old: Skin<'a>,
}

impl Step<'_> {
    fn solid(&self) -> &Solid {
        self.work.solid
    }

    /// Checks that all of the changed material belongs to one of the edges
    ///
    /// The tool reaches a little past the faces, where there may be a second wall or another part
    fn check_change(&self, turn: Turn) -> Result<(), Flaw> {
        let (s, tool) = (self.solid(), &self.made.tool);
        let change = match turn {
            Turn::Outer => s.intersect(tool),
            Turn::Inner => tool.cut(s),
        };
        // only its pieces count here, so it may hold a film that folds. The result is proven later
        let change = match change {
            Err(e) if e.kind == ShapeErrorKind::Nothing => return Ok(()),
            made => made?,
        };
        let shells = s.shells();
        let is_stray = |piece: &Solid| {
            self.home_of(piece, &shells)
                .is_none_or(|own| shells.count > 1 && self.meets_other(piece, own, &shells))
        };
        if change.bodies()?.iter().any(is_stray) {
            Err(Flaw::TooLarge)
        } else {
            Ok(())
        }
    }

    /// Whether a point is close to one of the edges that were worked on
    fn is_beside(&self, p: V3, slack: f64) -> bool {
        let s = self.solid();
        self.chains
            .iter()
            .flat_map(|c| &c.sides)
            .any(|&h| segment_gap2([p, p], [s.corner(h), s.corner(h.after())]) <= slack * slack)
    }

    /// Whether a point lies at any mixed corner
    fn is_at_corner(&self, p: V3) -> bool {
        self.work.mixed.iter().any(|c| c.reaches(p))
    }

    /// The shell of the solid that a piece of changed material belongs to, if it lies at one of the
    /// edges that were worked on
    ///
    /// Beside a mixed corner it can begin after the start of its edge, where the patch goes through
    /// the old surface. A piece can also lie wholly at such a corner, as the patch goes in and out
    /// of the flat faces
    fn home_of(&self, piece: &Solid, shells: &Shells) -> Option<Shell> {
        let s = self.solid();
        let around = piece.bounds().grown(LEVEL);
        let at_edge = self
            .chains
            .iter()
            .flat_map(|c| &c.sides)
            .find(|&&h| {
                let line = [s.corner(h), s.corner(h.after())];
                around.gap2(Bounds::of(&line)) <= 0.0
                    && piece
                        .points()
                        .iter()
                        .any(|&p| segment_gap2([p, p], line) < SPECK * SPECK)
            })
            .copied();
        at_edge
            .or_else(|| {
                self.chains.iter().flat_map(|c| c.ends(s)).find(|&h| {
                    self.work.mixed_end(h).is_some_and(|(corner, _)| {
                        let corner = &self.work.mixed[corner];
                        piece.points().iter().all(|&p| corner.reaches(p))
                    })
                })
            })
            .map(|h| shells.of[h.triangle()])
    }

    /// Whether a piece of changed material comes to a shell of the solid other than its own. A
    /// round takes from one part, and does not cover or join others
    fn meets_other(&self, piece: &Solid, own: Shell, shells: &Shells) -> bool {
        piece
            .points()
            .iter()
            .any(|&p| self.old.near(p, SPECK).any(|t| shells.of[t] != own))
    }

    /// The result without what lies past the far side of the tool at a mixed corner
    ///
    /// The far side lies a hair past the patch, so a chip of the old corner stays loose after a
    /// cut, or a closed gap after a filling. Where the far side comes out of the solid anywhere
    /// else, the tool has no room
    fn without_chips(&self, result: Solid) -> Result<Solid, Flaw> {
        let lids = &self.made.lids;
        if lids.is_empty() {
            return Ok(result);
        }
        let room = Bounds::of(lids.iter().flatten());
        let is_out: Table<PointId, bool> = result.points().map(|&p| {
            room.gap2(Bounds::point(p)) <= 0.0
                && lids
                    .iter()
                    .any(|&l| point_triangle_gap2(p, l) < SPECK * SPECK)
        });
        if !is_out.iter().any(|&x| x) {
            return Ok(result);
        }
        let shells = result.shells();
        let old = places_of(self.solid());
        let mut is_chip: Table<Shell, bool> = Table::filled(shells.count, true);
        // a loose piece that the far side does not touch is another flaw, for others to find
        let mut has_out: Table<Shell, bool> = Table::filled(shells.count, false);
        for (h, &i) in result.corners().numbered() {
            let (p, shell) = (result.points()[i], shells.of[h.triangle()]);
            let is_old = old.contains(&p.key()) && !self.is_beside(p, SPECK);
            if !self.is_at_corner(p) || is_old {
                is_chip[shell] = false;
            }
            has_out[shell] |= is_out[i];
        }
        let is_wrong = has_out.numbered().any(|(i, &out)| out && !is_chip[i]);
        if is_wrong || has_out.iter().all(|&x| x) {
            return Err(Flaw::TooLarge);
        }
        Ok(result.without(&shells.of.map(|&i| has_out[i])))
    }

    /// The result without slivers of the old edges that the tool left between two of its sections
    ///
    /// A cut leaves them loose, and a filling leaves them as closed gaps. Fails when anything else
    /// came loose or was closed in
    fn without_slivers(&self, result: Solid) -> Result<Solid, Flaw> {
        let shells = result.shells();
        if shells.count <= 1 {
            return Ok(result);
        }
        let chord = self.work.tolerance.chord;
        // a sliver is thin all over, while a small part may lie close to the edges with all of its
        // corners
        let is_thin = result.shell_parts(&shells).map(|part| part.is_thin(chord));
        // a shell with nothing but old corners is a part or a hollow that was there before
        let old = places_of(self.solid());
        let mut stays: Table<Shell, bool> = Table::filled(shells.count, true);
        for h in result.corners().ids() {
            let shell = shells.of[h.triangle()];
            if is_thin[shell] && !old.contains(&result.corner(h).key()) {
                stays[shell] = false;
            }
        }
        let slack = 4.0 * chord + LEVEL;
        for (t, &shell) in shells.of.numbered() {
            // one point away from the edges is enough to know that a shell is no sliver
            if !stays[shell] {
                stays[shell] = result
                    .triangle(t)
                    .into_iter()
                    .any(|p| !self.is_beside(p, slack));
            }
        }
        let kept = stays.iter().filter(|&&x| x).count();
        if kept == 0 || kept > self.solid().shell_count() {
            return Err(Flaw::TooLarge);
        }
        if kept == shells.count {
            return Ok(result);
        }
        Ok(result.without(&shells.of.map(|&i| !stays[i])))
    }

    /// Whether the back of a tool shows on the result
    ///
    /// It belongs into the solid or in front of it. Where it swings out, the round itself may still
    /// be right, and nothing else tells that something is left beside it or stands out
    fn shows_back(&self, result: &Solid) -> bool {
        let backs = &self.made.backs;
        let room = self.made.tool.bounds();
        let around = BoxTree::new(backs.iter().map(Bounds::of).collect());
        let sag = self
            .chains
            .iter()
            .map(|c| Sags::beside(self.solid(), c).most())
            .fold(0.0, f64::max);
        // between coarse facets a tool cannot follow the face any closer than they do
        let slack = 2.0 * self.work.tolerance.chord + 1e-3 + sag;
        let (mut stack, mut found) = (Vec::new(), Vec::new());
        let is_shown: Table<Triangle, bool> = result
            .places()
            .map(|t| {
                let p = (t[0] + t[1] + t[2]) * (1.0 / 3.0);
                if room.gap2(Bounds::point(p)) > 0.0 {
                    return false;
                }
                found.clear();
                around.collect(Bounds::point(p).grown(SPECK), &mut stack, &mut found);
                found.iter().any(|&k| lies_on(t, backs[k as usize])) && !self.old.touches(p, slack)
            })
            .collect();
        // where two parts of a tool have facets on one and the same round, a step between them is
        // no wider than facets are
        widest_patch(result, is_shown) > self.work.tolerance.chord
    }

    /// Checks that the rounds still touch the faces beside them
    ///
    /// A contact that is gone was taken away by the round of another edge
    fn check_contacts(&self, result: &Solid) -> Result<(), Flaw> {
        let new = Skin::of(result);
        let slack = 2.0 * self.work.tolerance.chord + 1e-3;
        // where an edge ends at a slanted face, the contact at its end may lie beyond that face
        let is_gone = |&p: &V3| !new.touches(p, slack) && self.old.touches(p, slack);
        if self.made.touches.iter().any(is_gone) {
            return Err(Flaw::TooLarge);
        }
        // of every line where a round touches a face, something has to be left
        for line in &self.made.contacts {
            let off = if line.is_flat { FLAT_CONTACT } else { slack };
            let mut old = line
                .points
                .iter()
                .filter(|&&p| self.old.touches(p, off))
                .peekable();
            if old.peek().is_some() && !old.any(|&p| new.touches(p, off)) {
                return Err(Flaw::TooLarge);
            }
        }
        Ok(())
    }
}
