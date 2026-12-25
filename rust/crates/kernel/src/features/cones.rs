//! Cones, balls and rings that nothing else took, and the flat floors and tops of what was found

use crate::ids::Table;
use crate::surface::Surface;
use crate::topology::{FaceId, Topology};

use super::rims::ConeEnds;
use super::{FeatureKind, Find, Search};

/// Two balls whose centers and radii differ by less than this are one, in mm
const SAME_BALL: f64 = 0.01;

impl Topology<'_> {
    /// Whether the surface of one face goes on in another one. A corner can lie on a flat facet,
    /// below both surfaces
    fn goes_on(&self, f: FaceId, other: FaceId) -> bool {
        let (one, two) = (self.faces()[f].surface(), self.faces()[other].surface());
        let mut corners = self.faces()[other]
            .triangles()
            .iter()
            .flat_map(|&t| self.solid().triangle(t));
        corners.all(|p| match (one.round_gap(p), two.round_gap(p)) {
            (Some(a), Some(b)) => (a.off - b.off).abs() <= 0.01,
            _ => false,
        })
    }
}

impl Search<'_, '_> {
    pub(super) fn add_cones(&mut self) {
        let t = self.t();
        let mut skipped = Table::filled(t.faces().len(), false);
        for (id, f) in t.faces().numbered() {
            let Surface::Cone {
                axis,
                degrees,
                hollow,
            } = f.surface()
            else {
                continue;
            };
            if !self.is_free(id) || skipped[id] {
                continue;
            }
            // ribs, slits and letters cut one side into pieces, and past a groove all around another
            // cone starts
            let is_same = |g: &FaceId| {
                let theirs = self.rims.surface(*g);
                matches!(theirs, Surface::Cone { hollow: h, .. } if h == hollow)
                    && self.is_free(*g)
                    && (*g == id || t.goes_on(id, *g))
            };
            let same: Vec<FaceId> = t.faces().ids().filter(is_same).collect();
            let faces = t.band_of(id, &same, axis);
            let mut ends = self.rims.cone_ends(id, axis, degrees);
            for &g in &faces {
                let theirs = self.rims.cone_ends(g, axis, degrees);
                if theirs.small.along < ends.small.along {
                    ends.small = theirs.small;
                }
                if theirs.large.along > ends.large.along {
                    ends.large = theirs.large;
                }
            }
            if ends.is_sliver() {
                for g in faces {
                    skipped[g] = true;
                }
                continue;
            }
            let ConeEnds { small, large } = ends;
            self.add(Find {
                kind: FeatureKind::Cone {
                    from: large.out,
                    to: small.out,
                    height: large.along - small.along,
                    around: t.covered_around(&faces, axis),
                    hollow,
                },
                at: axis.at(large.along),
                axis: Some(axis.direction.reversed()),
                faces,
            });
        }
    }

    /// The balls and rings that are left
    pub(super) fn add_rest(&mut self) {
        let t = self.t();
        for (id, f) in t.faces().numbered() {
            if !self.is_free(id) {
                continue;
            }
            match f.surface() {
                Surface::Sphere {
                    center,
                    radius,
                    hollow,
                } => {
                    let is_same = |g: &FaceId| {
                        self.is_free(*g)
                            && matches!(
                                self.rims.surface(*g),
                                Surface::Sphere { center: c, radius: r, hollow: h }
                                    if h == hollow
                                        && (c - center).len() < SAME_BALL
                                        && (r - radius).abs() < SAME_BALL
                            )
                    };
                    let faces = t.faces().ids().filter(is_same).collect();
                    self.add(Find {
                        kind: FeatureKind::Ball { radius, hollow },
                        at: center,
                        axis: None,
                        faces,
                    });
                }
                Surface::Torus {
                    axis,
                    ring_radius,
                    tube_radius,
                    hollow,
                } => self.add(Find {
                    kind: FeatureKind::Ring {
                        ring_radius,
                        tube_radius,
                        hollow,
                    },
                    at: axis.through,
                    axis: Some(axis.direction.upward()),
                    faces: vec![id],
                }),
                Surface::Flat { .. }
                | Surface::Cylinder { .. }
                | Surface::Cone { .. }
                | Surface::Turned { .. }
                | Surface::Free
                | Surface::Unknown { .. } => {}
            }
        }
    }

    /// Gives holes and pockets their flat floor, and bosses and posts their flat top
    ///
    /// It is the flat face that meets nothing but their walls, or the rounds and chamfers beside
    /// them
    pub(super) fn add_floors(&mut self) {
        for f in self.t().faces().ids() {
            let is_flat = matches!(self.rims.surface(f), Surface::Flat { .. });
            if !is_flat || !self.is_free(f) {
                continue;
            }
            if let Some(home) = self.floor_home(f) {
                self.owner[f] = Some(home);
                self.finds[home].faces.push(f);
            }
        }
    }

    /// The only find whose walls a flat face meets
    fn floor_home(&self, f: FaceId) -> Option<super::FindId> {
        let mut home = None;
        let mut beside = Vec::new();
        for r in self.rims.of(f) {
            if self.is_opening(r.other) {
                if home.is_some() && self.owner[r.other] != home {
                    return None;
                }
                home = self.owner[r.other];
            } else if self.is_softened(r.other) {
                beside.push(r.other);
            } else {
                return None;
            }
        }
        for b in beside {
            let walls = self.rims.of(b).iter().map(|r| r.other);
            let mut found = false;
            for w in walls.filter(|&w| w != f && self.is_opening(w)) {
                home = home.or(self.owner[w]);
                found |= self.owner[w] == home;
            }
            if !found {
                return None;
            }
        }
        home
    }
}
