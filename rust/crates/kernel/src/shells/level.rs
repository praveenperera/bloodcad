//! How deep a place lies in the layer over some faces

use crate::bounds::Bounds;
use crate::edge::SAME_FACE;
use crate::field::facets::facet_gap2;
use crate::gap::segment_gap2;
use crate::ids::Id;
use crate::shells::reach::{EndCounts, EndId, Facet, ReachSide, WallEnd, WallPart, WallReach};
use crate::tolerance::SPECK;
use crate::trig::hypot;
use crate::vector::{V3, v3};

/// Places are looked at from this far beside them. Right above a corner, and in planes that end a
/// layer, two faces would each leave the place to the other one, and samples of a grid often lie
/// there
const BESIDE: V3 = v3(1.3e-7, 2.1e-7, 1.7e-7);
/// Places this little behind a face are still on it
const ON_FACE: f64 = 1e-6;

/// Which places count as over a spot of the surface
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Seen {
    /// Those on the side where the layer is. A face does not reach through the solid or across a
    /// slit
    Own,
    /// The same, and also those behind an open face where the layer goes on through it
    Through,
    Both,
}

/// How to look at a layer
#[derive(Clone, Copy, Debug)]
pub(super) struct Look {
    /// No place counts as farther beyond the layer than this
    pub(super) slack: f64,
    /// How far the layer stops before its ends
    pub(super) short: f64,
    pub(super) seen: Seen,
}

impl Look {
    /// At the layer itself
    pub(super) fn plain(slack: f64) -> Self {
        Self {
            slack,
            short: 0.0,
            seen: Seen::Own,
        }
    }
}

/// Memory for the searches of one thread
#[derive(Default)]
pub(super) struct Search {
    pub(super) nodes: Vec<(f64, u32)>,
    pub(super) stack: Vec<u32>,
    ends: Vec<u32>,
}

/// The part of a triangle on which a spot lies. A side has the place of the corner where it starts
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FootOn {
    Face,
    Side(usize),
    Corner(usize),
}

/// The spot of a triangle that is nearest to some place
#[derive(Clone, Copy, Debug)]
pub(super) struct Foot {
    pub(super) at: V3,
    on: FootOn,
}

impl Foot {
    /// Finds the spot by the same steps as `facet_gap2`
    pub(super) fn of(p: V3, [a, b, c]: [V3; 3]) -> Self {
        let corner = |i, at| Self {
            at,
            on: FootOn::Corner(i),
        };
        let side = |i, at| Self {
            at,
            on: FootOn::Side(i),
        };
        let (ab, ac, ap) = (b - a, c - a, p - a);
        let (d1, d2) = (ab.dot(ap), ac.dot(ap));
        if d1 <= 0.0 && d2 <= 0.0 {
            return corner(0, a);
        }
        let bp = p - b;
        let (d3, d4) = (ab.dot(bp), ac.dot(bp));
        if d3 >= 0.0 && d4 <= d3 {
            return corner(1, b);
        }
        let vc = d1 * d4 - d3 * d2;
        if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
            return side(0, a + ab * (d1 / (d1 - d3)));
        }
        let cp = p - c;
        let (d5, d6) = (ab.dot(cp), ac.dot(cp));
        if d6 >= 0.0 && d5 <= d6 {
            return corner(2, c);
        }
        let vb = d5 * d2 - d1 * d6;
        if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
            return side(2, a + ac * (d2 / (d2 - d6)));
        }
        let va = d3 * d6 - d5 * d4;
        if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
            return side(1, b + (ac - ab) * ((d4 - d3) / (d4 - d3 + d5 - d6)));
        }
        let sum = va + vb + vc;
        Self {
            at: a + ab * (vb / sum) + ac * (vc / sum),
            on: FootOn::Face,
        }
    }
}

/// A place, and the spot of a facet that is nearest to it
#[derive(Clone, Copy, Debug)]
struct Above {
    p: V3,
    facet: Facet,
    foot: Foot,
}

impl WallReach {
    pub(super) fn triangle(&self, t: Facet) -> [V3; 3] {
        self.walls.triangles[t.row()]
    }

    fn above(&self, p: V3, facet: Facet) -> Above {
        Above {
            p,
            facet,
            foot: Foot::of(p, self.triangle(facet)),
        }
    }

    /// How deep a place lies in the layer: above zero in it and below zero beyond it
    ///
    /// Close to the far side and to the ends it is the distance to them. It goes no lower than the
    /// slack
    pub(super) fn level(&self, at: V3, look: Look, search: &mut Search) -> f64 {
        let p = at + BESIDE;
        let most = self.depth + look.slack;
        let Some((gap2, facet)) = self.nearest(p, most * most, search) else {
            return -look.slack;
        };
        self.find_ends(Bounds::point(p).grown(most + self.longest), search);
        let mut gap = gap2.sqrt();
        let mut own = self.above(p, facet);
        let mut cut_off = f64::INFINITY;
        let past = self.past_end(&own, look.short, &search.ends);
        if past > 0.0 || !self.is_over(&own, look.seen) || self.is_loose(&own) {
            // such a place can also lie beside the layer, behind the face
            if past > 0.0 {
                let behind = match look.seen {
                    Seen::Both => 0.0,
                    Seen::Own | Seen::Through => -self.height(&own),
                };
                cut_off = hypot(past, (gap - self.depth).max(behind));
            }
            let Some((next2, next)) = self.nearest_kept(p, most * most, look, search, &mut cut_off)
            else {
                return -look.slack.min(cut_off);
            };
            gap = next2.sqrt();
            own = next;
        }
        if gap >= self.depth {
            return -(gap - self.depth).min(cut_off);
        }
        (self.depth - gap).min(self.room_to_end(&own, look, &search.ends))
    }

    /// Collects the ends whose sides touch a box
    fn find_ends(&self, near: Bounds, search: &mut Search) {
        search.ends.clear();
        self.ends_at
            .collect(near, &mut search.stack, &mut search.ends);
    }

    /// The ends whose sides touch a box
    pub(super) fn ends_near<'s>(
        &'s self,
        near: Bounds,
        search: &'s mut Search,
    ) -> impl Iterator<Item = &'s WallEnd> {
        self.find_ends(near, search);
        search
            .ends
            .iter()
            .map(|&i| &self.ends[EndId::new(i as usize)])
    }

    /// Whether a place is on the side of a triangle where the layer is
    fn is_over(&self, own: &Above, seen: Seen) -> bool {
        match (seen, self.facets[own.facet].part) {
            (Seen::Both, _) => return true,
            (Seen::Own, WallPart::Through { from, out }) if (own.p - from).dot(out) > 0.0 => {
                return false;
            }
            _ => {}
        }
        self.height(own) >= -ON_FACE
    }

    /// The same for the layer itself, and a place whose nearest facet is known
    pub(super) fn is_over_own(&self, p: V3, facet: Facet) -> bool {
        self.is_over(&self.above(p, facet), Seen::Own)
    }

    /// How far a place is above the plane of a triangle, on the side where the layer is
    fn height(&self, own: &Above) -> f64 {
        let [a, b, c] = self.triangle(own.facet);
        self.side.sign() * (own.p - own.foot.at).dot((b - a).cross(c - a).unit())
    }

    /// How far a place lies beyond an end that holds for the spot under it, or 0 if it is beyond
    /// none
    fn past_end(&self, own: &Above, short: f64, ends: &[u32]) -> f64 {
        let mut most = 0.0;
        for i in ends.iter().map(|&i| EndId::new(i as usize)) {
            let past = self.ends[i].past(own.p) + short;
            if past > most && self.holds(i, own, SPECK) {
                most = past;
            }
        }
        most
    }

    /// How far it is from a place in the layer to the nearest end that is close to the spot under
    /// it
    fn room_to_end(&self, own: &Above, look: Look, ends: &[u32]) -> f64 {
        let mut least = f64::INFINITY;
        for i in ends.iter().map(|&i| EndId::new(i as usize)) {
            let room = -self.ends[i].past(own.p) - look.short;
            if room >= 0.0 && room < least && self.holds(i, own, look.slack) {
                least = room;
            }
        }
        least
    }

    /// Whether an end counts for the spot under a place, also when that is `more` farther away from
    /// it
    fn holds(&self, i: EndId, own: &Above, more: f64) -> bool {
        if let WallPart::Stopped(end) = self.facets[own.facet].part
            && end == i
        {
            return true;
        }
        let e = &self.ends[i];
        let foot = own.foot.at;
        let reach = e.reach((own.p - foot).len(), self.depth) + more;
        let [a, b, c] = self.triangle(own.facet);
        let n = (b - a).cross(c - a);
        if n.dot(e.face) <= SAME_FACE * n.len()
            || segment_gap2([foot, foot], [e.from, e.to]) > reach * reach
        {
            return false;
        }
        // a round face can come out through the plane again
        if matches!(e.counts, EndCounts::Leaning(_)) && e.past(foot) > SPECK {
            return false;
        }
        let along = (e.to - e.from).unit();
        (e.past_from || (foot - e.from).dot(along) > -SPECK)
            && (e.past_to || (foot - e.to).dot(along) < SPECK)
    }

    /// The distance to the kept faces and the strips, or `most` if they are farther away
    pub(super) fn gap(&self, p: V3, most: f64, search: &mut Search) -> f64 {
        self.walls
            .nearest2(p, most * most, &mut search.nodes)
            .sqrt()
    }

    /// The squared distance to the nearest triangle and its number, if one is nearer than the square
    /// `limit`
    pub(super) fn nearest(&self, p: V3, limit: f64, search: &mut Search) -> Option<(f64, Facet)> {
        let mut found = None;
        self.walls
            .near_first(p, limit, &mut search.nodes, |t, best| {
                let gap2 = facet_gap2(p, self.walls.triangles[t]);
                if gap2 < best {
                    found = Some((gap2, Facet::new(t)));
                    gap2
                } else {
                    best
                }
            });
        found
    }

    /// The nearest triangle whose layer has not ended at a place. Only places right above a spot of
    /// the surface are in the layer over it. `cut_off` becomes the least distance to an end that the
    /// place is beyond
    fn nearest_kept(
        &self,
        p: V3,
        limit: f64,
        look: Look,
        search: &mut Search,
        cut_off: &mut f64,
    ) -> Option<(f64, Above)> {
        let mut found = None;
        let Search { nodes, ends, .. } = search;
        self.walls.near_first(p, limit, nodes, |t, best| {
            let own = self.above(p, Facet::new(t));
            let away = p - own.foot.at;
            let gap2 = away.dot(away);
            if gap2 >= best
                || !self.is_over(&own, look.seen)
                || self.is_loose(&own)
                || self.slides_off(&own, gap2)
            {
                return best;
            }
            let past = self.past_end(&own, look.short, ends);
            if past > 0.0 {
                *cut_off = cut_off.min(hypot(past, (gap2.sqrt() - self.depth).max(0.0)));
                return best;
            }
            found = Some((gap2, own));
            gap2
        });
        found
    }

    /// Whether the spot under a place lies on a side of a strip where the layer has no round
    ///
    /// That is a side that no other triangle has, unless it continues an edge and the place is on
    /// the near side of the other face there
    fn is_loose(&self, own: &Above) -> bool {
        let facet = &self.facets[own.facet];
        if matches!(facet.part, WallPart::Face) {
            return false;
        }
        if let Some(edge) = facet.edge
            && (own.foot.on == FootOn::Side(edge.side) || own.foot.on == FootOn::Corner(edge.rim))
        {
            let [a, b, c] = self.triangle(own.facet);
            let face = (b - a).cross(c - a).unit();
            let inward = face - edge.other * face.dot(edge.other);
            if self.side.sign() * (own.p - own.foot.at).dot(inward) >= -1e-9 {
                return false;
            }
        }
        match own.foot.on {
            FootOn::Face => false,
            FootOn::Side(i) => !self.has_neighbor(own.facet, i),
            // at the end of a loose side
            FootOn::Corner(i) => {
                !self.has_neighbor(own.facet, i) || !self.has_neighbor(own.facet, (i + 2) % 3)
            }
        }
    }

    /// Whether another triangle has this side
    fn has_neighbor(&self, t: Facet, side: usize) -> bool {
        let own = &self.facets[t].corners;
        let (from, to) = (own[side], own[(side + 1) % 3]);
        self.fans[from]
            .iter()
            .any(|&k| k != t && self.facets[k].corners.contains(&to))
    }

    /// Whether the nearest spot of a triangle lies on its rim, and a triangle that shares it is
    /// nearer still
    fn slides_off(&self, own: &Above, gap2: f64) -> bool {
        let corners = &self.facets[own.facet].corners;
        let (from, to) = match own.foot.on {
            FootOn::Face => return false,
            FootOn::Side(i) => (corners[i], corners[(i + 1) % 3]),
            FootOn::Corner(i) => (corners[i], corners[i]),
        };
        self.fans[from].iter().any(|&k| {
            k != own.facet
                && self.facets[k].corners.contains(&to)
                && facet_gap2(own.p, self.triangle(k)) < gap2 * (1.0 - 1e-9)
        })
    }

    /// Whether places on this side of the old surface are where the layer is
    pub(super) fn is_outside(&self) -> bool {
        self.side == ReachSide::Outside
    }
}
