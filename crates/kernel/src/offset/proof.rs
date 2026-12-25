//! Proves that a layer lies at the right distance from the surface that it grows from

use crate::bounds::Bounds;
use crate::edge::SAME_FACE;
use crate::error::ShapeErrorKind::Nothing;
use crate::gap::{point_segment_gap2, point_triangle_gap2};
use crate::ids::{Id, Table, Triangle, id};
use crate::offset::error::{OffsetError, WallTrouble};
use crate::offset::layer::{Layer, LayerSide};
use crate::offset::wedge::LEAST_LEAN;
use crate::solid::Solid;
use crate::threads::map_all;
use crate::tree::BoxTree;
use crate::vector::V3;

/// A place closer to a face than this lies on it
const ON_FACE: f64 = 1e-5;

/// Smooth faces meet in a corner point that is a little farther away than their planes
pub(super) const FARTHEST: f64 = 1.04;

id! {
    /// A side where a layer ends
    EndId
}

/// A side where the layer ends, as the face beyond it is not covered
struct LayerEnd {
    side: [V3; 2],
    /// Points across the end, away from the layer
    across: V3,
    /// How far the layer may reach from the side, as it ends in line with the face beyond
    reach: f64,
    /// How far a place may be off the end, as its corners can move in different directions
    play: f64,
    /// The part of `play` that a hollow may have too. It is 0 where a plane says where the layer
    /// ends
    loose: f64,
}

/// Measures how far places are from the faces that a layer covers
struct LayerRuler<'a> {
    layer: Layer<'a>,
    tree: BoxTree,
    ends: Table<EndId, LayerEnd>,
    end_tree: BoxTree,
    /// The farthest reach of all ends, or the depth
    reach: f64,
}

/// The distances of a place to the covered faces and to the other ones
#[derive(Clone, Copy)]
struct LayerGap {
    covered: f64,
    bare: f64,
}

/// Lists for the searches, so that not every place needs new ones
#[derive(Default)]
struct Scratch {
    stack: Vec<u32>,
    found: Vec<u32>,
    ends: Vec<u32>,
}

/// A place on a result, and how far it may be too low there, in slacks
#[derive(Clone, Copy)]
struct Spot {
    at: V3,
    /// On a ball the middle of a facet lies lower than its corners, in both directions
    play: f64,
}

/// A place where a wall is wrong
#[derive(Clone, Copy)]
struct Miss {
    at: V3,
    by: f64,
}

impl Solid {
    /// The corners of a solid and the middles of its triangles
    fn spots(&self) -> Vec<Spot> {
        let corners = self.points().iter().map(|&at| Spot { at, play: 1.0 });
        let middles = self.places().map(|[a, b, c]| Spot {
            at: (a + b + c) * (1.0 / 3.0),
            play: 2.0,
        });
        corners.chain(middles).collect()
    }

    /// The same with the middles of its sides
    fn many_spots(&self) -> Vec<Spot> {
        let mut out = self.spots();
        let leading = self.corners().ids().filter(|&h| self.leads(h));
        out.extend(leading.map(|h| Spot {
            at: (self.corner(h) + self.corner(h.after())) * 0.5,
            play: 2.0,
        }));
        out
    }
}

impl LayerEnd {
    /// How far a place is from the side
    fn away(&self, p: V3) -> f64 {
        point_segment_gap2(p, self.side).sqrt()
    }

    /// How far it lies past the end
    fn over(&self, p: V3) -> f64 {
        (p - self.side[0]).dot(self.across)
    }
}

impl<'a> LayerRuler<'a> {
    /// Looks no farther than `most`
    fn gap(&self, p: V3, most: f64, w: &mut Scratch) -> LayerGap {
        w.found.clear();
        let probe = Bounds::point(p).grown(most);
        self.tree.collect(probe, &mut w.stack, &mut w.found);
        let mut out = LayerGap {
            covered: f64::INFINITY,
            bare: f64::INFINITY,
        };
        for t in w.found.iter().map(|&t| Triangle::new(t as usize)) {
            let d = self.distance(p, t);
            let nearest = if self.layer.kept[t] {
                &mut out.covered
            } else {
                &mut out.bare
            };
            *nearest = nearest.min(d);
        }
        out
    }

    fn distance(&self, p: V3, t: Triangle) -> f64 {
        point_triangle_gap2(p, self.layer.solid.triangle(t)).sqrt()
    }

    /// The distance to the covered faces, also where `gap` looked no farther than `most`
    fn gap_to_covered(&self, p: V3, gap: LayerGap, most: f64, w: &mut Scratch) -> f64 {
        let mut covered = gap.covered;
        let mut reach = most;
        // a face in a corner of the box that was searched can be farther away than one beside the
        // box
        while covered > reach {
            reach = if covered == f64::INFINITY {
                2.0 * reach
            } else {
                covered
            };
            covered = self.gap(p, reach, w).covered;
        }
        covered
    }

    /// Whether a place is at the full height straight over one of the covered triangles that the
    /// last search found
    ///
    /// It may be closer to the end of another covered face then
    fn stands(&self, p: V3, [least, most]: [f64; 2], w: &Scratch) -> bool {
        let s = self.layer.solid;
        w.found.iter().map(|&t| Triangle::new(t as usize)).any(|t| {
            let d = self.distance(p, t);
            let height = (p - s.corner(t.side(0))).dot(s.normal(t).unit());
            self.layer.kept[t] && (least..=most).contains(&d) && height.abs() >= d - 1e-6
        })
    }

    /// The ends near a place, as many as the box around it touches
    fn ends_near<'r>(
        &'r self,
        p: V3,
        most: f64,
        w: &'r mut Scratch,
    ) -> impl Iterator<Item = &'r LayerEnd> {
        w.ends.clear();
        let probe = Bounds::point(p).grown(most);
        self.end_tree.collect(probe, &mut w.stack, &mut w.ends);
        w.ends.iter().map(|&k| &self.ends[EndId::new(k as usize)])
    }

    /// How far a place on the far side is off, unless the layer ends there
    fn miss(&self, spot: Spot, slack: f64, w: &mut Scratch) -> Option<Miss> {
        let p = spot.at;
        let depth = self.layer.spec.depth;
        let most = depth * FARTHEST + slack;
        let gap = self.gap(p, most, w);
        // the hollow may end anywhere on an open face
        if gap.bare < ON_FACE {
            return None;
        }
        if (depth - spot.play * slack..=most).contains(&gap.covered) {
            return None;
        }
        let covered = self.gap_to_covered(p, gap, most, w);
        // a place on the end of the layer can be closer, and so can one beyond it whose nearest
        // face is the one that ends
        let near = 1.05 * covered + slack;
        let is_end = self
            .ends_near(p, near.max(self.reach + slack), w)
            .any(|end| {
                let (away, over, play) = (end.away(p), end.over(p), slack + end.loose);
                over.abs() <= play && away <= end.reach + slack || over >= -play && away <= near
            });
        (!is_end).then_some(Miss {
            at: p,
            by: covered - depth,
        })
    }

    /// Whether a place of a layer without its solid lies where it should
    fn check(&self, spot: Spot, slack: f64, w: &mut Scratch) -> Result<(), OffsetError> {
        let p = spot.at;
        let spec = self.layer.spec;
        let most = spec.depth * FARTHEST + slack;
        let reach = most.max(self.reach + slack);
        // almost all places are near the covered faces, and ends at a slant can reach ten times as
        // far
        let mut gap = self.gap(p, most, w);
        if gap.covered == f64::INFINITY {
            gap = self.gap(p, reach, w);
        }
        // on the near side, where a Boolean can cut facets anew
        if gap.bare < ON_FACE || gap.covered <= spec.lap + slack {
            return Ok(());
        }
        let is_full = gap.covered >= spec.depth - spot.play * slack;
        let is_right = is_full && gap.covered <= most;
        let (mut beside, mut past) = (false, false);
        for end in self.ends_near(p, reach, w) {
            let away = end.away(p);
            if away > end.reach + slack {
                continue;
            }
            let over = end.over(p);
            // on the end itself, or beyond the covered face on this side of it
            let is_first = away <= gap.covered + 1e-6;
            let play = slack + end.play;
            if over.abs() <= play || is_full && is_first && over <= play {
                beside = true;
            } else if is_first {
                past = true;
            }
        }
        if beside || is_right && !past || past && self.stands(p, [spec.depth - slack, most], w) {
            return Ok(());
        }
        if is_right {
            return Err(spec.refusal_or(WallTrouble::Beyond { place: p }, OffsetError::TooLarge));
        }
        let covered = self.gap_to_covered(p, gap, reach, w);
        Err(spec.uneven(p, covered - spec.depth))
    }
}

impl<'a> Layer<'a> {
    fn ruler(self) -> LayerRuler<'a> {
        let s = self.solid;
        let spec = self.spec;
        let plan = self.plan();
        let mut ends = Table::new();
        for h in s.corners().ids() {
            let beyond = self.beyond(h);
            if !self.kept[h.triangle()] || self.kept[beyond] {
                continue;
            }
            let own = s.unit_normal(h);
            let other = s.normal(beyond).unit();
            let moves = [plan.far[plan.at_start(h)], plan.far[plan.at_end(h)]];
            // next to a face that goes on almost straight, the layer ends about square to the true
            // surface
            let is_even = own.dot(other).abs() > SAME_FACE;
            let across = if is_even {
                let up = (moves[0] + moves[1]) * spec.side.sign();
                s.along(h).cross(up).unit()
            } else if s.bulge(h) > 0.0 {
                other
            } else {
                -other
            };
            // a round at a sharp edge that ends here is cut at a slant, so it reaches farther too
            let slants = [h, h.after()]
                .into_iter()
                .flat_map(|tip| s.fan(tip))
                .filter(|&k| self.is_arc(k))
                .map(|k| s.along(k).dot(across).abs())
                .filter(|&lean| lean > LEAST_LEAN)
                .map(|lean| spec.depth / lean);
            let reach = moves
                .iter()
                .map(|m| m.len())
                .chain(slants)
                .fold(spec.depth, f64::max);
            let off = moves[0].dot(across).abs().max(moves[1].dot(across).abs());
            let wide = off.max(0.25 * spec.depth);
            ends.push(LayerEnd {
                side: [s.corner(h), s.corner(h.after())],
                across,
                reach,
                play: if is_even { wide } else { off },
                loose: if is_even { wide } else { 0.0 },
            });
        }
        LayerRuler {
            layer: self,
            tree: s.tree(0.0),
            end_tree: BoxTree::new(
                ends.iter()
                    .map(|e: &LayerEnd| Bounds::of(&e.side))
                    .collect(),
            ),
            reach: ends.iter().fold(spec.depth, |most, e| most.max(e.reach)),
            ends,
        }
    }

    /// Proves that the faces of a result that are not on the old surface lie at the right distance
    /// from it, and names the worst place that does not
    pub(super) fn holds(self, made: &Solid) -> Result<(), OffsetError> {
        let slack = self.slack();
        let ruler = self.ruler();
        let mut worst: Option<Miss> = None;
        for miss in in_rows(&made.many_spots(), |spot, w| ruler.miss(spot, slack, w))? {
            if let Some(m) = miss
                && worst.is_none_or(|other| other.by.abs() < m.by.abs())
            {
                worst = Some(m);
            }
        }
        match worst {
            Some(Miss { at, by }) => Err(self.spec.uneven(at, by)),
            None => Ok(()),
        }
    }

    /// Proves that a layer without its solid lies where it should
    ///
    /// Its surface is the surface of the solid, the far side at the full depth, or the end in line
    /// with the face beyond. A layer in the material may not come out of the solid
    pub(super) fn stays(self, made: &Solid) -> Result<(), OffsetError> {
        let slack = self.slack();
        let ruler = self.ruler();
        for checked in in_rows(&made.spots(), |spot, w| ruler.check(spot, slack, w))? {
            checked?;
        }
        if self.spec.side == LayerSide::Outside {
            return Ok(());
        }
        // also a hollow inside of the layer is no material. On its near side a film can stay, as
        // facets are cut anew
        let air = match made.cut(self.solid) {
            Err(e) if e.kind == Nothing => return Ok(()),
            air => air?,
        };
        // the ball that has no room in a film is as thick as twice its radius
        let parts = air.shell_parts(&air.shells());
        if parts.iter().all(|part| part.is_thin(0.5 * slack)) {
            Ok(())
        } else {
            Err(OffsetError::TooLarge)
        }
    }
}

/// Measures many places on several threads, and gives the results in their order
fn in_rows<R: Send>(
    spots: &[Spot],
    work: impl Fn(Spot, &mut Scratch) -> R + Sync,
) -> Result<Vec<R>, OffsetError> {
    let rows: Vec<&[Spot]> = spots.chunks(256).collect();
    let done = map_all(&rows, |row| {
        let mut w = Scratch::default();
        row.iter().map(|&spot| work(spot, &mut w)).collect()
    })?;
    Ok(done.into_iter().flat_map(|row: Vec<R>| row).collect())
}

#[cfg(test)]
mod tests {
    use super::{LayerGap, Scratch};
    use crate::affine::Affine;
    use crate::ids::Table;
    use crate::offset::error::{GridWall, NoExactWall, OffsetError, WallTrouble};
    use crate::offset::layer::{Layer, LayerSide, LayerSpec};
    use crate::path::Loop;
    use crate::pick::FaceReach;
    use crate::primitive::{BoxPosition, block};
    use crate::profile::Profile;
    use crate::solid::Solid;
    use crate::sweep::extrude;
    use crate::tolerance::Tolerance;
    use crate::vector::{ORIGIN, V2, V3, v2, v3};

    fn spec(side: LayerSide, depth: f64) -> LayerSpec {
        LayerSpec {
            instead: Some(GridWall::Shell(depth)),
            ..LayerSpec::new(side, depth, Tolerance::STANDARD).unwrap()
        }
    }

    /// How far the wall in a part, open at one place, is off with this in its hollow
    fn off(part: &Solid, open: V3, wall: f64, hollow: &Solid) -> f64 {
        let open = part.faces_at(&[open], FaceReach::Smooth).unwrap();
        let kept = part.all_but(&open).unwrap();
        let layer = Layer::new(part, &kept, spec(LayerSide::Inside, wall)).unwrap();
        match layer.holds(hollow) {
            Ok(()) => 0.0,
            Err(OffsetError::NoExactWall(NoExactWall {
                why: WallTrouble::Uneven { by, .. },
                ..
            })) => by,
            Err(other) => panic!("{other}"),
        }
    }

    #[test]
    fn a_hollow_far_from_every_covered_face_is_no_proof_of_an_even_wall() {
        let part = block(v3(20.0, 20.0, 20.0), BoxPosition::Center(ORIGIN)).unwrap();
        let hollow = block(v3(2.0, 2.0, 2.0), BoxPosition::Center(ORIGIN)).unwrap();
        // the middle of its top is 10 mm from the sides
        let by = off(&part, v3(0.0, 0.0, 10.0), 1.0, &hollow);
        assert!((by - 9.0).abs() < 1e-9, "{by}");
    }

    #[test]
    fn a_refusal_measures_to_the_nearest_covered_face() {
        // the corner of a block lies in the box that is searched first, and a smaller block just
        // beside that box
        let cube = |size, at| block(v3(size, size, size), BoxPosition::Corner(at)).unwrap();
        let s = cube(1.0, v3(1.0, 1.0, 1.0))
            .union(&cube(0.2, v3(1.2, -0.1, -0.1)))
            .unwrap();
        let kept = s.all_kept();
        let layer = Layer::new(&s, &kept, spec(LayerSide::Outside, 1.0)).unwrap();
        let (ruler, mut w) = (layer.ruler(), Scratch::default());
        let gap = ruler.gap(ORIGIN, 1.1, &mut w);
        let LayerGap { covered, .. } = gap;
        assert!((covered - 3.0_f64.sqrt()).abs() < 1e-9, "{covered}");
        let nearest = ruler.gap_to_covered(ORIGIN, gap, 1.1, &mut w);
        assert!((nearest - 1.2).abs() < 1e-9, "{nearest}");
    }

    #[test]
    fn a_wall_that_is_cut_off_square_to_a_face_over_an_open_step_is_uneven() {
        let raised = |corners: &[V2], height| {
            let outline = Profile::new(Loop::polygon(corners).unwrap()).unwrap();
            extrude(&outline, height, Tolerance::STANDARD).unwrap()
        };
        let part = raised(
            &[
                v2(0.0, 0.0),
                v2(40.0, 0.0),
                v2(40.0, 15.0),
                v2(20.0, 15.0),
                v2(30.0, 35.0),
                v2(0.0, 35.0),
            ],
            30.0,
        );
        // 3 mm behind the foot of the leaning face, square to it and level with the step
        let root = 5.0_f64.sqrt();
        let square = v2(20.0 - 6.0 / root, 15.0 + 3.0 / root);
        let level = v2(20.0 - 1.5 * root, 15.0);
        let hollow = |middle: &[V2]| {
            let mut corners = vec![v2(3.0, 3.0), v2(37.0, 3.0), v2(37.0, 15.0)];
            corners.extend(middle);
            corners.extend([v2(level.x + 8.5, 32.0), v2(3.0, 32.0)]);
            raised(&corners, 24.0)
                .moved(Affine::shift(v3(0.0, 0.0, 3.0)))
                .unwrap()
        };
        let by = |middle: &[V2]| off(&part, v3(30.0, 15.0, 15.0), 3.0, &hollow(middle));
        assert!(by(&[level]).abs() < 1e-12);
        let wrong = by(&[v2(20.0, 15.0), square]);
        assert!(wrong < -1.0, "{wrong}");
    }

    #[test]
    fn no_covered_face_is_no_layer() {
        let part = block(v3(2.0, 2.0, 2.0), BoxPosition::Center(ORIGIN)).unwrap();
        let none = Table::filled(part.triangle_count(), false);
        let made = Layer::new(&part, &none, spec(LayerSide::Inside, 0.5)).map(|_| ());
        assert_eq!(made, Err(OffsetError::NoFaces));
    }
}
