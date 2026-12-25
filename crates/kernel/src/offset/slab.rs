//! The pieces of a layer over the faces of a solid

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use crate::bounds::Bounds;
use crate::budget::Limit;
use crate::error::ShapeErrorKind::{InsideOut, Open, Tangled};
use crate::ids::{Id, PointId, Side, Table, Triangle, id};
use crate::offset::error::OffsetError;
use crate::offset::layer::{Layer, LayerSide};
use crate::offset::plan::{LayerPlan, PlaceId};
use crate::offset::tip::TipFan;
use crate::primitive::{RingOptions, sphere};
use crate::solid::Solid;
use crate::surface::Surface;
use crate::sweep::Soup;
use crate::vector::V3;

/// Up to this many triangles that turn over are narrow ones on a wide face, and more are a tight
/// round
const FEW_NARROW: usize = 4;

id! {
    /// A round face of a slab
    RoundId
}

/// Whether a patch has triangles that turn over before the layer reaches its full depth
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reach {
    Whole,
    Tight,
}

/// Triangles that hang together and get one piece, if that works
#[derive(Clone, Copy)]
struct Patch<'a> {
    triangles: &'a [Triangle],
    reach: Reach,
}

/// The closed surface of a slab before anything is proven
struct SlabSoup {
    soup: Soup,
    /// The round face behind each triangle
    of: Table<Triangle, Option<RoundId>>,
    rounds: Table<RoundId, Surface>,
    /// The triangle of the solid behind each triangle
    from: Table<Triangle, Triangle>,
}

impl SlabSoup {
    /// Tells where all triangles since the last call come from
    fn mark(&mut self, round: Option<RoundId>, from: Triangle) {
        while self.of.len() < self.soup.triangles.len() {
            self.of.push(round);
            self.from.push(from);
        }
    }
}

impl Solid {
    /// The same solid with some triangles on known surfaces
    fn with_rounds(
        self,
        of: &Table<Triangle, Option<RoundId>>,
        rounds: &Table<RoundId, Surface>,
    ) -> Self {
        if of.len() != self.triangle_count() || rounds.is_empty() {
            return self;
        }
        let mut faces = self.faces().clone();
        let first = faces.surfaces.len();
        for &surface in rounds {
            faces.add(surface);
        }
        let numbers = of
            .numbered()
            .map(|(t, round)| round.map_or(faces.of[t], |r| Id::new(first + r.row())))
            .collect();
        let faces = faces.with_triangles(numbers);
        self.with_faces(faces)
    }
}

impl Layer<'_> {
    /// All pieces of the layer. They overlap, and together they cover all points near the covered
    /// faces
    pub(super) fn pieces(self) -> Result<Vec<Solid>, OffsetError> {
        let plan = self.plan();
        let tight = self.tight(&plan);
        let mut out = Vec::new();
        let mut seen = self.kept.map(|k| !k);
        for t in self.kept.marked() {
            if seen[t] {
                continue;
            }
            seen[t] = true;
            let mut patch = vec![t];
            let mut at = 0;
            while let Some(&own) = patch.get(at) {
                at += 1;
                for h in own.sides() {
                    let next = self.beyond(h);
                    if seen[next] || !self.is_joined(h) || tight[next] != tight[t] {
                        continue;
                    }
                    seen[next] = true;
                    patch.push(next);
                }
            }
            let reach = if tight[t] { Reach::Tight } else { Reach::Whole };
            let patch = Patch {
                triangles: &patch,
                reach,
            };
            self.slabs(&plan, patch, &mut out)?;
        }
        self.wedges(&plan, &mut out)?;
        // a wall over a face from a grid is as far off as that face
        let blur = self.solid.blur_under(self.kept);
        if blur > 0.0 {
            out = out.into_iter().map(|s| s.with_blur(blur)).collect();
        }
        Ok(out)
    }

    /// The closed slab over some triangles, in halves where a whole one would run into itself
    ///
    /// Tight ones turn over somewhere, so they cannot be a plain slab
    fn slabs(
        self,
        p: &LayerPlan,
        patch: Patch<'_>,
        out: &mut Vec<Solid>,
    ) -> Result<(), OffsetError> {
        let Patch { triangles, reach } = patch;
        let is_tight = reach == Reach::Tight;
        if !is_tight {
            match self.plain_slab(p, triangles) {
                Ok(made) => {
                    out.push(made);
                    return Ok(());
                }
                // one that runs through itself can also come out with no volume or less, or go twice
                // along the same side
                Err(OffsetError::Shape(e)) if matches!(e.kind, Tangled | InsideOut | Open) => {}
                Err(e) => return Err(e),
            }
        }
        self.close_tips(triangles, out)?;
        if is_tight {
            // facets that are still a little open leave room behind them, and most often a plain
            // slab is right there
            if triangles.iter().all(|&t| self.shrink(p, t, 1.0) > 1e-6)
                && let Ok(made) = self.plain_slab(p, triangles)
            {
                out.push(made);
                return Ok(());
            }
            if let Some(made) = self.filled(p, triangles) {
                if self.leaves_room(p, triangles) {
                    return Err(self.spec.refusal());
                }
                out.push(made);
                return Ok(());
            }
        }
        if triangles.len() == 1 || is_tight && triangles.len() <= FEW_NARROW {
            for &t in triangles {
                self.narrow_slab(p, t, out)?;
            }
            return Ok(());
        }
        if is_tight {
            // stop between the middle of the round and the full depth, where no other face of the
            // layer lies
            let share = triangles
                .iter()
                .fold(0.0, |share: f64, &t| share.max(self.focus(p, t)));
            // how far in between makes no difference to the result, so it moves with the overlap
            let share = share + (1.0 - share) * 0.5 * self.spec.lap_share();
            return self.strips(p, triangles, share, out);
        }
        if let Some(made) = self.convex_over(p, triangles, 1.0)? {
            out.push(made);
            return Ok(());
        }
        // a wall that folds over on its far side has two sides that cross there. Halves by place
        // would keep them together
        let halves = match self.crossing(p, triangles)? {
            Some(two) => self.parted_between(triangles, two),
            None => self.halves(triangles),
        };
        for triangles in &halves {
            self.slabs(p, Patch { triangles, reach }, out)?;
        }
        Ok(())
    }

    /// Adds balls at the tips of cones, which the pieces of a slab leave open
    fn close_tips(self, patch: &[Triangle], out: &mut Vec<Solid>) -> Result<(), OffsetError> {
        let mut closed = HashSet::new();
        for h in patch.iter().flat_map(|t| t.sides()) {
            if self.opens_at(h).is_some() && closed.insert(self.solid.corners()[h]) {
                out.push(self.ball_at(self.solid.corner(h))?);
            }
        }
        Ok(())
    }

    /// Everything within the depth of a point
    pub(super) fn ball_at(self, at: V3) -> Result<Solid, OffsetError> {
        let options = RingOptions {
            at,
            tolerance: self.spec.tolerance,
            ..RingOptions::default()
        };
        Ok(sphere(self.spec.depth, options)?)
    }

    /// Parts a patch along the direction in which it is longest
    fn halves(self, patch: &[Triangle]) -> [Vec<Triangle>; 2] {
        let middles: Vec<V3> = patch.iter().map(|&t| self.middle(t)).collect();
        let size = Bounds::of(&middles).size();
        let along = |v: V3| {
            if size.x >= size.y && size.x >= size.z {
                v.x
            } else if size.y >= size.z {
                v.y
            } else {
                v.z
            }
        };
        let mut sorted: Vec<(f64, Triangle)> = middles
            .iter()
            .map(|&m| along(m))
            .zip(patch.iter().copied())
            .collect();
        sorted.sort_by(|a, b| {
            let by_place = a.0.partial_cmp(&b.0).unwrap_or(Ordering::Equal);
            by_place.then(a.1.cmp(&b.1))
        });
        let names = |row: &[(f64, Triangle)]| row.iter().map(|r| r.1).collect();
        let (low, high) = sorted.split_at(sorted.len() / 2);
        [names(low), names(high)]
    }

    /// Two triangles of the patch whose parts of the slab pass through each other
    fn crossing(self, p: &LayerPlan, patch: &[Triangle]) -> Result<Option<[Triangle; 2]>, Limit> {
        let SlabSoup { soup, from, .. } = self.slab_soup(p, patch);
        let Ok(raw) = Solid::from_triangles(soup.points, soup.triangles, None) else {
            return Ok(None);
        };
        let two = raw.crossing_triangles()?.map(|two| two.map(|t| from[t]));
        Ok(two.filter(|two| two[0] != two[1]))
    }

    /// Parts a patch so that each triangle goes with the closer one of two, counted in steps from
    /// neighbor to neighbor
    fn parted_between(self, patch: &[Triangle], two: [Triangle; 2]) -> [Vec<Triangle>; 2] {
        let mut left: HashSet<Triangle> = patch.iter().copied().collect();
        for t in &two {
            left.remove(t);
        }
        let mut rows = two.map(|t| vec![t]);
        // where each of the two rows has got to
        let mut at = [0, 0];
        while (0..2).any(|k| at[k] < rows[k].len()) {
            let ends = [rows[0].len(), rows[1].len()];
            for k in 0..2 {
                for i in at[k]..ends[k] {
                    let sides = rows[k][i].sides();
                    let next = sides
                        .into_iter()
                        .filter(|&h| self.is_joined(h) && left.remove(&self.beyond(h)));
                    let next: Vec<Triangle> = next.map(|h| self.beyond(h)).collect();
                    rows[k].extend(next);
                }
                at[k] = ends[k];
            }
        }
        // a patch hangs together, but nothing depends on it
        rows[1].extend(patch.iter().filter(|t| left.contains(t)));
        rows
    }

    /// Whether a place farther from the surface than the depth is left behind facets that have not
    /// turned over
    fn leaves_room(self, p: &LayerPlan, patch: &[Triangle]) -> bool {
        let s = self.solid;
        let slack = self.slack();
        let depth = self.spec.depth;
        let tree = s.tree(0.0);
        patch.iter().any(|&t| {
            let up = s.normal(t).unit() * (self.spec.side.sign() * (depth + slack));
            let q = self.middle(t) + up;
            self.shrink(p, t, 1.0) > 0.0
                && (s.nearest_point(&tree, q) - q).len() > depth + 0.5 * slack
        })
    }

    /// The layer over all of a closed surface that is tight everywhere, as over a ball or a ring
    /// thinner than the layer
    ///
    /// The closest facet to a place under it never turns over before it gets there. So the layer
    /// leaves nothing free where all of them have turned over
    fn filled(self, p: &LayerPlan, patch: &[Triangle]) -> Option<Solid> {
        let s = self.solid;
        let inside: HashSet<Triangle> = patch.iter().copied().collect();
        let mut soup = Soup::default();
        let mut ids: HashMap<PlaceId, PointId> = HashMap::new();
        for &t in patch {
            let sides = t.sides();
            if sides
                .iter()
                .any(|&h| !self.is_joined(h) || !inside.contains(&self.beyond(h)))
            {
                return None;
            }
            let [a, b, c] = sides.map(|h| {
                let place = p.place(h);
                *ids.entry(place)
                    .or_insert_with(|| soup.points.push(s.corner(h) + p.near[place]))
            });
            self.facing(&mut soup, [c, b, a]);
        }
        // around a closed surface there is no end to the space, and then this one is inside out
        soup.proven_either_way().ok()
    }

    /// The layer over a single triangle, as over one so narrow that its far corners change places
    ///
    /// It goes `straight_up`. The slabs beside it lean over or away from it, so a wedge at each
    /// side fills the space between
    pub(super) fn narrow_slab(
        self,
        p: &LayerPlan,
        t: Triangle,
        out: &mut Vec<Solid>,
    ) -> Result<(), Limit> {
        let s = self.solid;
        let up = self.straight_up(p, t);
        let straight: Vec<V3> = t
            .sides()
            .into_iter()
            .flat_map(|h| [s.corner(h) + p.near[p.place(h)], s.corner(h) + up])
            .collect();
        // a triangle without an area has nothing over it
        out.extend(self.spec.convex_piece(&straight, &[s.triangle(t)])?);
        for h in t.sides() {
            let mut ends = Vec::new();
            for (k, place) in [(h, p.at_start(h)), (h.after(), p.at_end(h))] {
                let at = s.corner(k);
                ends.extend([at + p.near[place], at + p.far[place], at + up]);
                if self.is_joined(h) {
                    ends.push(at + self.straight_up(p, self.beyond(h)));
                }
            }
            // it has the corners of the slabs beside it, so it reaches no farther than they do.
            // Without a turn it is flat
            out.extend(Solid::hull_of_points(&ends));
        }
        Ok(())
    }

    fn plain_slab(self, p: &LayerPlan, patch: &[Triangle]) -> Result<Solid, OffsetError> {
        let SlabSoup {
            soup, of, rounds, ..
        } = self.slab_soup(p, patch);
        Ok(soup.proven_either_way()?.with_rounds(&of, &rounds))
    }

    fn slab_soup(self, p: &LayerPlan, patch: &[Triangle]) -> SlabSoup {
        let s = self.solid;
        let spec = self.spec;
        let mut out = SlabSoup {
            soup: Soup::default(),
            of: Table::new(),
            rounds: Table::new(),
            from: Table::new(),
        };
        let mut inside = Table::filled(s.triangle_count(), false);
        for &t in patch {
            inside[t] = true;
        }
        let goes_on = |h: Side| self.is_joined(h) && inside[self.beyond(h)];
        // the points of each fan of triangles, first on the near side and then on the far side
        let mut ids: HashMap<Side, PointId> = HashMap::new();
        let mut tips = Vec::new();
        for h in patch.iter().flat_map(|t| t.sides()) {
            if ids.contains_key(&h) {
                continue;
            }
            let (sides, is_whole) = self.fan_inside(h, goes_on);
            let place = p.place(h);
            let near = out.soup.points.push(s.corner(h) + p.near[place]);
            out.soup.points.push(s.corner(h) + p.far[place]);
            ids.extend(sides.iter().map(|&k| (k, near)));
            if let Some(pole) = self.opens_at(h) {
                tips.push(TipFan {
                    sides,
                    pole,
                    is_whole,
                    near,
                });
            }
        }
        // the round faces of the solid, moved to the far side
        let mut round_of: HashMap<_, RoundId> = HashMap::new();
        for &t in patch {
            let face = s.face_numbers()[t];
            let surface = s.faces().surfaces[face];
            if !surface.is_round() || round_of.contains_key(&face) {
                continue;
            }
            let moved = surface.grown(spec.height());
            let round = out.rounds.push(match spec.side {
                LayerSide::Outside => moved,
                LayerSide::Inside => moved.flipped(),
            });
            round_of.insert(face, round);
        }
        // the points on the far side at the sides that end at a tip, by place
        let mut parted: HashMap<PlaceId, PointId> = HashMap::new();
        for tip in &tips {
            let round = tip.is_whole.then(|| {
                out.rounds.push(Surface::Sphere {
                    center: s.corner(tip.sides[0]),
                    radius: spec.depth,
                    hollow: false,
                })
            });
            self.end_at_tip(p, tip, &mut out.soup, &mut parted);
            out.mark(round, tip.sides[0].triangle());
        }
        for &t in patch {
            let own = round_of.get(&s.face_numbers()[t]).copied();
            let sides = t.sides();
            let near = sides.map(|h| ids[&h]);
            // six points, of which each pair is one except at a tip
            let far: Vec<PointId> = sides
                .iter()
                .zip(near)
                .flat_map(|(&h, id)| {
                    let plain: PointId = Id::new(id.row() + 1);
                    [p.at_end(h.before()), p.at_start(h)]
                        .map(|place| parted.get(&place).copied().unwrap_or(plain))
                })
                .collect();
            self.facing(&mut out.soup, [near[2], near[1], near[0]]);
            out.mark(None, t);
            for i in 1..5 {
                self.facing(&mut out.soup, [far[0], far[i], far[i + 1]]);
            }
            out.mark(own, t);
            for (i, &h) in sides.iter().enumerate() {
                if goes_on(h) {
                    continue;
                }
                let j = (i + 1) % 3;
                let (start, end) = (far[2 * i + 1], far[2 * j]);
                // the side may be twisted. The slab beyond it takes the same diagonal, also when
                // both are as long
                let [a, b, c, d] = match spec.side {
                    LayerSide::Outside => [end, start, near[i], near[j]],
                    LayerSide::Inside => [near[j], near[i], start, end],
                };
                out.soup.quad(if h < s.pair()[h] {
                    [a, b, c, d]
                } else {
                    [b, c, d, a]
                });
                out.mark(None, t);
            }
        }
        out
    }

    /// The triangles around a corner that the slab goes over without a break, counterclockwise, and
    /// whether they go all the way around
    fn fan_inside(self, h: Side, goes_on: impl Fn(Side) -> bool) -> (Vec<Side>, bool) {
        let pair = self.solid.pair();
        let mut k = h;
        let mut is_whole = false;
        while goes_on(k) {
            k = pair[k].after();
            if k == h {
                is_whole = true;
                break;
            }
        }
        let first = k;
        let mut sides = vec![first];
        while goes_on(k.before()) {
            k = pair[k.before()];
            if k == first {
                break;
            }
            sides.push(k);
        }
        (sides, is_whole)
    }

    /// Adds a triangle of a slab, given as seen from beyond a layer on the outside
    pub(super) fn facing(self, soup: &mut Soup, [a, b, c]: [PointId; 3]) {
        soup.triangle(match self.spec.side {
            LayerSide::Outside => [a, b, c],
            LayerSide::Inside => [c, b, a],
        });
    }
}
