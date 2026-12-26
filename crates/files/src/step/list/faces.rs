//! The faces of a body: the flat ones, those without a radius, and how far the round ones reach

use feruscad_kernel::{Affine, Axis, Bounds, Direction, Face, Surface, Topology, V3, v3};

use super::Fact;
use super::words::{About, Reach, SAME, Way, counted};

/// Facets are off by less than this, in mm
pub(super) const FACET: f64 = 0.02;

/// A circle around an axis, where a round face ends. A ring or a ball reaches beyond it by `tube` on
/// all sides
#[derive(Clone, Copy)]
struct Hoop {
    at: V3,
    way: V3,
    radius: f64,
    tube: f64,
}

impl Hoop {
    /// How far it reaches from its middle along one of the three axes
    fn reach(&self, along: f64) -> f64 {
        self.radius * (1.0 - along * along).max(0.0).sqrt() + self.tube
    }
}

/// The circles where a cylinder or a cone ends
fn hoops_of(t: &Topology<'_>, face: &Face) -> Option<[Hoop; 2]> {
    let (axis, straight) = match face.surface() {
        Surface::Cylinder { axis, radius, .. } => (axis, Some(radius)),
        Surface::Cone { axis, .. } => (axis, None),
        _ => return None,
    };
    let way = axis.direction.vector();
    // the farthest corners along the axis, with how far they are from it
    let (mut low, mut high) = ((f64::INFINITY, 0.0), (f64::NEG_INFINITY, 0.0));
    for p in corners(t, face) {
        let along = (p - axis.through).dot(way);
        let out = || straight.unwrap_or_else(|| (p - axis.through - way * along).len());
        if along < low.0 {
            low = (along, out());
        }
        if along > high.0 {
            high = (along, out());
        }
    }
    Some([low, high].map(|(along, radius)| Hoop {
        at: axis.through + way * along,
        way,
        radius,
        tube: 0.0,
    }))
}

fn corners<'a>(t: &'a Topology<'_>, face: &'a Face) -> impl Iterator<Item = V3> + 'a {
    let solid = t.solid();
    face.triangles()
        .iter()
        .flat_map(move |&t| solid.triangle(t))
}

/// What tells the box around a solid at any place
pub(super) struct Extent<'s> {
    points: &'s [V3],
    hoops: Vec<Hoop>,
}

impl<'s> Extent<'s> {
    pub(super) fn of(t: &Topology<'s>) -> Self {
        let mut hoops = Vec::new();
        for f in t.faces().iter() {
            match f.surface() {
                Surface::Sphere {
                    center,
                    radius,
                    hollow: false,
                } => hoops.push(Hoop {
                    at: center,
                    way: v3(0.0, 0.0, 1.0),
                    radius: 0.0,
                    tube: radius,
                }),
                Surface::Torus {
                    axis,
                    ring_radius,
                    tube_radius,
                    hollow: false,
                } => hoops.push(Hoop {
                    at: axis.through,
                    way: axis.direction.vector(),
                    radius: ring_radius,
                    tube: tube_radius,
                }),
                Surface::Cylinder { hollow: false, .. } | Surface::Cone { hollow: false, .. } => {
                    hoops.extend(hoops_of(t, f).into_iter().flatten());
                }
                _ => {}
            }
        }
        Self {
            points: t.solid().points().as_slice(),
            hoops,
        }
    }

    /// The box around the solid after a move, with its round faces as they are, which reach a little
    /// beyond their facets
    pub(super) fn after(&self, by: Affine) -> Bounds {
        let mut moved = self.points.iter().map(|&p| by.point(p));
        let first = moved.next().expect("a solid has points");
        let (low, high) = moved.fold((first, first), |(a, b), p| (a.low(p), b.high(p)));
        let hoops = self.hoops.iter().map(|h| Hoop {
            at: by.point(h.at),
            way: by.vector(h.way),
            ..*h
        });
        rounded_out(Bounds { low, high }, hoops)
    }
}

/// The box with room for whole circles, where only facets of them were measured
fn rounded_out(b: Bounds, hoops: impl Iterator<Item = Hoop>) -> Bounds {
    let (mut low, mut high) = (b.low, b.high);
    // only as far as the facets can be off, since a face that is cut at an angle ends earlier
    let widen = |low: &mut f64, high: &mut f64, (from, to): (f64, f64), at: f64, reach: f64| {
        if at + reach > *high && at + reach <= to + FACET {
            *high = at + reach;
        }
        if at - reach < *low && at - reach >= from - FACET {
            *low = at - reach;
        }
    };
    for h in hoops {
        let (at, way) = (h.at, h.way);
        widen(
            &mut low.x,
            &mut high.x,
            (b.low.x, b.high.x),
            at.x,
            h.reach(way.x),
        );
        widen(
            &mut low.y,
            &mut high.y,
            (b.low.y, b.high.y),
            at.y,
            h.reach(way.y),
        );
        widen(
            &mut low.z,
            &mut high.z,
            (b.low.z, b.high.z),
            at.z,
            h.reach(way.z),
        );
    }
    Bounds { low, high }
}

/// Lines about the flat faces, where things are screwed on
pub(super) fn flat_facts(t: &Topology<'_>) -> Vec<Fact> {
    let hoops: Vec<Hoop> = t
        .faces()
        .iter()
        .filter_map(|f| hoops_of(t, f))
        .flatten()
        .collect();
    let fact = |f: &Face| {
        let Surface::Flat { through, outward } = f.surface() else {
            return None;
        };
        let v = outward.vector();
        let own = hoops
            .iter()
            .filter(|h| h.way.dot(v).abs() > 1.0 - 1e-9 && (h.at - through).dot(v).abs() < SAME);
        let bounds = rounded_out(f.bounds(), own.copied());
        Some(Fact {
            text: format!(
                "flat face toward {}, about {} mm2, {}",
                Way(v),
                About(f.area()),
                Reach(bounds)
            ),
            worth: f.area(),
        })
    };
    t.faces().iter().filter_map(fact).collect()
}

/// A line about the faces that are no plane and nothing round, so nobody takes the body for simpler
/// than it is
pub(super) fn free_told(t: &Topology<'_>) -> Option<String> {
    let is_free = |f: &&Face| {
        matches!(
            f.surface(),
            Surface::Free | Surface::Unknown { .. } | Surface::Turned { .. }
        )
    };
    let free: Vec<&Face> = t.faces().iter().filter(is_free).collect();
    let span = free.iter().map(|f| f.bounds()).reduce(Bounds::join)?;
    let area = About(free.iter().map(|f| f.area()).sum());
    let count = counted(free.len(), "free-form face", "free-form faces");
    let together = if free.len() == 1 { "" } else { " together" };
    let reach = Reach(span);
    Some(format!(
        "{count} without a radius to name, about {area} mm2{together}, {reach}"
    ))
}

/// What a face is and where, counted from the low corner of its body
pub(super) struct FaceMark {
    kind: MarkKind,
    /// The way that it looks or that its axis runs, as holes that lean to different sides can have
    /// equal boxes
    along: V3,
    span: Bounds,
    area: f64,
}

#[derive(Clone, Copy)]
enum MarkKind {
    Flat,
    Free,
    Round {
        /// Which of the round surfaces it is
        shape: u8,
        hollow: bool,
        /// The radius, or the degrees of a cone
        size: f64,
    },
}

impl MarkKind {
    fn is_like(self, b: Self) -> bool {
        match (self, b) {
            (Self::Flat, Self::Flat) | (Self::Free, Self::Free) => true,
            (
                Self::Round {
                    shape,
                    hollow,
                    size,
                },
                Self::Round {
                    shape: other,
                    hollow: side,
                    size: theirs,
                },
            ) => shape == other && hollow == side && (size - theirs).abs() < SAME,
            _ => false,
        }
    }
}

/// The faces of a solid by their place along x
pub(super) fn marks_of(t: &Topology<'_>, corner: V3) -> Vec<FaceMark> {
    let mark = |f: &Face| {
        let line = |axis: Axis| upward(axis.direction);
        let round = |shape, hollow, size, along| {
            let kind = MarkKind::Round {
                shape,
                hollow,
                size,
            };
            (kind, along)
        };
        let none = V3::default();
        let (kind, along) = match f.surface() {
            Surface::Flat { outward, .. } => (MarkKind::Flat, outward.vector()),
            Surface::Cylinder {
                axis,
                radius,
                hollow,
            } => round(0, hollow, radius, line(axis)),
            Surface::Cone {
                axis,
                degrees,
                hollow,
            } => round(1, hollow, degrees, axis.direction.vector()),
            Surface::Sphere { radius, hollow, .. } => round(2, hollow, radius, none),
            Surface::Torus {
                axis,
                tube_radius,
                hollow,
                ..
            } => round(3, hollow, tube_radius, line(axis)),
            Surface::Free | Surface::Unknown { .. } | Surface::Turned { .. } => {
                (MarkKind::Free, none)
            }
        };
        let b = f.bounds();
        FaceMark {
            kind,
            along,
            span: Bounds {
                low: b.low - corner,
                high: b.high - corner,
            },
            area: f.area(),
        }
    };
    let mut out: Vec<FaceMark> = t.faces().iter().map(mark).collect();
    out.sort_by(|a, b| a.span.low.x.total_cmp(&b.span.low.x));
    out
}

/// A direction without its way, so that both ways of an axis give the same
fn upward(d: Direction) -> V3 {
    if super::rounds::points_up(d) {
        d.vector()
    } else {
        -d.vector()
    }
}

impl FaceMark {
    /// Whether two faces are the same, as far as facets that start elsewhere on a circle can tell
    fn is_like(&self, b: &Self) -> bool {
        self.kind.is_like(b.kind)
            && (self.along - b.along).len() < 1e-4
            && self.span.low.distance_to(b.span.low) < 2.0 * FACET
            && self.span.high.distance_to(b.span.high) < 2.0 * FACET
            && (self.area - b.area).abs() <= 0.01 * self.area + SAME
    }
}

/// Whether each face of one body has its own like it in the other one. Equal sizes and volumes do not
/// tell where a hole is
pub(super) fn are_same(a: &[FaceMark], b: &[FaceMark]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut used = vec![false; b.len()];
    a.iter().all(|f| {
        let x = f.span.low.x;
        let first = b.partition_point(|o| o.span.low.x < x - 2.0 * FACET);
        let near = b[first..]
            .iter()
            .take_while(|o| o.span.low.x <= x + 2.0 * FACET);
        let own = near
            .enumerate()
            .find(|(i, o)| !used[first + i] && f.is_like(o));
        own.map(|(i, _)| used[first + i] = true).is_some()
    })
}
