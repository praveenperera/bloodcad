//! Named meshes as they appear in a picture

use std::sync::Arc;

use feruscad_kernel::trig::sin;
use feruscad_kernel::{Bounds, Color, V3};

use crate::camera::{Cut, radians, rounding};
use crate::error::{MeshError, SheetError};
use crate::mesh::shells::{Cavity, Shell, Shells};
use crate::mesh::{Mesh, bounds_of};
use crate::paint::part_color;
use crate::words::place;

/// How far a corner may be off the lowest point of a part and still count as lying on the bed
const ON_BED: f64 = 1e-3;

/// A face is level when its normal points down by more than this, as a cosine
const LEVEL: f64 = 1.0 - 1e-9;

/// What a triangle is marked as
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Paint {
    Plain,
    Overhang,
    Chosen,
}

/// How a part is drawn
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Look {
    /// It hides what is inside and behind it
    #[default]
    Solid,
    /// Shows what is inside and behind it, with its hidden edges as faint lines
    SeeThrough,
}

/// The angle in degrees that was asked for, and the area in mm² that leans out more
#[derive(Clone, Copy, Debug)]
pub(crate) struct Overhang {
    pub limit: f64,
    pub area: f64,
}

/// Whether the surface of a part encloses its material
#[derive(Clone, Debug)]
pub(crate) enum State {
    /// Closed, and every body faces outward
    Sound {
        /// Hollow spaces without a way out, the largest first
        cavities: Vec<Cavity>,
    },
    /// Not what a part has to be, so every picture says so
    Flawed(MeshError),
}

/// A named mesh as it appears in a picture
///
/// A part is either closed and faces outward, or it is known to be flawed and every picture says so
#[derive(Clone, Debug)]
pub struct Part {
    pub(crate) name: Arc<str>,
    pub(crate) owner: Option<Arc<str>>,
    pub(crate) color: Option<Color>,
    /// The color of each triangle that has one of its own
    pub(crate) own: Vec<Option<Color>>,
    pub(crate) mesh: Arc<Mesh>,
    pub(crate) bounds: Bounds,
    pub(crate) look: Look,
    pub(crate) state: State,
    pub(crate) overhang: Option<Overhang>,
    pub(crate) shells: Arc<Shells>,
    pub(crate) paint: Vec<Paint>,
}

impl Part {
    /// A part from a closed surface that faces outward. Anything else is refused
    pub fn new(name: &str, mesh: Mesh) -> Result<Self, MeshError> {
        let part = Self::flawed(name, mesh);
        match part.state {
            State::Sound { .. } => Ok(part),
            State::Flawed(why) => Err(why),
        }
    }

    /// A part from any surface, to look for the place where it is broken
    ///
    /// Open edges are drawn in red on top of everything, and the picture names the fault in its
    /// heading
    pub fn flawed(name: &str, mesh: Mesh) -> Self {
        let shells = Shells::of(&mesh);
        let bounds = mesh.bounds();
        let inside_out = |b: Bounds| MeshError::InsideOut { place: b.center() };
        let state = if let Some(place) = mesh.open_place() {
            let edges = mesh.open_edges();
            State::Flawed(MeshError::Open { edges, place })
        } else if mesh.volume() <= 0.0 {
            State::Flawed(inside_out(bounds))
        } else if let Some(shell) = shells.inward() {
            State::Flawed(inside_out(shell.bounds))
        } else {
            let cavities = shells.cavities();
            State::Sound { cavities }
        };
        Self {
            name: name.into(),
            owner: None,
            color: None,
            own: vec![None; mesh.triangle_count()],
            paint: vec![Paint::Plain; mesh.triangle_count()],
            mesh: Arc::new(mesh),
            bounds,
            look: Look::Solid,
            state,
            overhang: None,
            shells: Arc::new(shells),
        }
    }

    /// The name that the picture gives it
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The triangles that are drawn
    pub fn mesh(&self) -> &Mesh {
        &self.mesh
    }

    /// The smallest box around the part
    pub fn bounds(&self) -> Bounds {
        self.bounds
    }

    /// The same part as one body of a larger part with the name `owner`
    ///
    /// The bodies of a part are printed together, so only the lowest of them has to lie on a bed
    #[must_use]
    pub fn with_owner(self, owner: &str) -> Self {
        Self {
            owner: Some(owner.into()),
            ..self
        }
    }

    /// The same part in a color of its own. Without one, the place in the picture decides
    #[must_use]
    pub fn with_color(self, color: Color) -> Self {
        Self {
            color: Some(color),
            ..self
        }
    }

    /// The same part with the color of this place in a picture, counted from 0, unless it has one of
    /// its own. So it looks the same when the parts before it are left out
    #[must_use]
    pub fn with_color_of_place(self, number: usize) -> Self {
        Self {
            color: self.color.or_else(|| Some(part_color(number))),
            ..self
        }
    }

    /// The same part with another color on `count` triangles from `first` on, in the order of the
    /// mesh. Triangles that it does not have stay out
    #[must_use]
    pub fn with_face_color(mut self, first: usize, count: usize, color: Color) -> Self {
        let own = self.own.iter_mut().skip(first).take(count);
        own.for_each(|own| *own = Some(color));
        self
    }

    /// The same part drawn in this way
    #[must_use]
    pub fn with_look(self, look: Look) -> Self {
        Self { look, ..self }
    }

    /// Marks the face nearest to a place, up to the sharp edges around it
    #[must_use]
    pub fn with_face(mut self, near: V3) -> Self {
        for (paint, chosen) in self.paint.iter_mut().zip(self.mesh.face_near(near)) {
            if chosen {
                *paint = Paint::Chosen;
            }
        }
        self
    }

    /// Marks the faces that need support in the position the part is in
    ///
    /// `limit` is an angle in degrees: 0 marks every face that looks down, 45 those that lean out
    /// more than a corner of 45 degrees, and 90 none. Faces on the lowest level lie on the bed.
    /// Fails for any other angle. The marks of an earlier limit go away
    pub fn with_overhangs(self, limit: f64) -> Result<Self, SheetError> {
        let hanging = hanging(&self.mesh, limit)?;
        let area = hanging.iter().map(|&t| self.mesh.area(t)).sum();
        Ok(self.marked(limit, area, &hanging))
    }

    /// The same for a part whose first layer became narrower after it was made as `whole`. The step
    /// around that layer needs no support, so only what hangs in `whole` counts
    pub fn with_overhangs_of(self, limit: f64, whole: &Mesh) -> Result<Self, SheetError> {
        let known = hanging(whole, limit)?;
        let area = known.iter().map(|&t| whole.area(t)).sum();
        // the step is level, and everything else hangs in both
        let is_level = |mesh: &Mesh, t: usize| mesh.normals[t].z <= -LEVEL;
        let level: Vec<[V3; 3]> = known
            .into_iter()
            .filter(|&t| is_level(whole, t))
            .map(|t| whole.triangle(t))
            .collect();
        let mut own = hanging(&self.mesh, limit)?;
        own.retain(|&t| {
            let [a, b, c] = self.mesh.triangle(t);
            let middle = (a + b + c) * (1.0 / 3.0);
            !is_level(&self.mesh, t) || level.iter().any(|&face| lies_on(middle, face))
        });
        Ok(self.marked(limit, area, &own))
    }

    fn marked(mut self, limit: f64, area: f64, hanging: &[usize]) -> Self {
        for paint in self.paint.iter_mut().filter(|p| **p == Paint::Overhang) {
            *paint = Paint::Plain;
        }
        for &t in hanging {
            if self.paint[t] == Paint::Plain {
                self.paint[t] = Paint::Overhang;
            }
        }
        self.overhang = Some(Overhang { limit, area });
        self
    }

    /// How far a place is from the surface, in mm
    pub fn distance_to(&self, p: V3) -> f64 {
        self.mesh.nearest(p).1
    }

    /// Area of the marked triangles in mm²
    pub(crate) fn painted(&self, paint: Paint) -> f64 {
        let marked = self.paint.iter().enumerate().filter(|(_, p)| **p == paint);
        marked.map(|(t, _)| self.mesh.area(t)).sum()
    }

    pub(crate) fn is_flawed(&self) -> bool {
        matches!(self.state, State::Flawed(_))
    }

    /// Hollow spaces without a way out, the largest first
    pub(crate) fn cavities(&self) -> &[Cavity] {
        match &self.state {
            State::Sound { cavities } => cavities,
            State::Flawed(_) => &[],
        }
    }

    /// What is wrong with a flawed part, in words
    pub(crate) fn fault(&self) -> Option<String> {
        let State::Flawed(why) = self.state else {
            return None;
        };
        let name = &self.name;
        Some(match why {
            MeshError::Open { edges, .. } => format!("{name} is not closed: {edges} open edges"),
            MeshError::InsideOut { place: at } if self.mesh.volume() > 0.0 => {
                format!("{name} has a body that is inside out around {}", place(at))
            }
            _ => format!("{name} faces inward or encloses nothing"),
        })
    }

    /// Whether a cut goes through material, and not only between two bodies
    pub(crate) fn is_cut_by(&self, c: Cut, slack: f64) -> bool {
        // a body hangs together, so a plane with some of it on both sides goes through it
        let mut sides = vec![(false, false); self.shells.list.len()];
        for (places, &k) in self.mesh.triangles().zip(&self.shells.of) {
            let (gone, left) = &mut sides[k as usize];
            for p in places {
                let past = (p - c.through).dot(c.away);
                *gone |= past > slack;
                *left |= past < -slack;
            }
            if *gone && *left {
                return true;
            }
        }
        false
    }
}

/// The box around all parts
pub(crate) fn whole_bounds(parts: &[Part]) -> Bounds {
    bounds_of(parts.iter().flat_map(|p| [p.bounds.low, p.bounds.high]))
}

/// How many places a cut may move to on each side. The farthest is an eighth of the depth away
const PLACES: usize = 5;

/// A place for a cut near `middle` that does not run along inside a wall, or `middle` itself
///
/// A cut inside a wall has much more material than cuts close by on both sides. On one side only,
/// that is a step, and the middle shows it best
fn beside_wall(parts: &[Part], middle: f64) -> f64 {
    // the area of a broken surface means nothing
    if parts.iter().any(Part::is_flawed) {
        return middle;
    }
    let whole = whole_bounds(parts);
    let depth = whole.size().y;
    let slack = rounding(whole, Cut::y(middle).away);
    let sum = |y: f64| -> f64 { parts.iter().map(|p| p.mesh.section(y)).sum() };
    // on a face the area is that of one of its sides, so this looks at both and takes the larger one
    let area_near = |y: f64| sum(y - 1e-3 * depth).max(sum(y + 1e-3 * depth));
    let much = area_near(middle);
    let first = |toward: f64| {
        let aside = |i: usize| toward * 0.125 * depth * i as f64 / PLACES as f64;
        (1..=PLACES).map(|i| (i, aside(i))).find(|&(_, by)| {
            let y = middle + by;
            // where a body only starts, there is nothing to cut
            parts.iter().any(|p| p.is_cut_by(Cut::y(y), slack)) && area_near(y) < 0.6 * much
        })
    };
    match (first(1.0), first(-1.0)) {
        // behind the wall there is more to look at than before it, where the wall itself is in the
        // way
        (Some((back, by)), Some((front, _))) if back <= front => middle + by,
        (Some(_), Some((_, by))) => middle + by,
        _ => middle,
    }
}

/// The cut that a sheet has if none is asked for: through the middle, seen from the front
///
/// If the middle runs along inside a wall, it goes to the nearest place beside it that shows more.
/// If it misses every sealed cavity, it goes through the largest one, which no other view shows. If
/// there is only air in the middle, it goes through the largest body. There is none for flat pieces
/// that no such plane can cross, as a flawed part may have them
pub fn usual_cut(parts: &[Part]) -> Option<Cut> {
    if parts.is_empty() {
        return None;
    }
    let whole = whole_bounds(parts);
    let middle = whole.center().y;
    let cavities = || parts.iter().flat_map(Part::cavities);
    if cavities().any(|c| c.bounds.low.y < middle && middle < c.bounds.high.y) {
        return Some(Cut::y(middle));
    }
    // of several that are equal, the first one
    if let Some(c) = cavities().reduce(|a, b| if b.volume > a.volume { b } else { a }) {
        return Some(Cut::y(c.bounds.center().y));
    }
    let cut = Cut::y(middle);
    let slack = rounding(whole, cut.away);
    if parts.iter().any(|p| p.is_cut_by(cut, slack)) {
        return Some(Cut::y(beside_wall(parts, middle)));
    }
    let bodies = parts.iter().flat_map(|p| &p.shells.list);
    let deep = bodies.filter(|s: &&Shell| s.bounds.size().y > 4.0 * slack);
    let body = deep.reduce(|a, b| if b.volume > a.volume { b } else { a })?;
    Some(Cut::y(body.bounds.center().y))
}

/// The triangles that look down more than a limit in degrees allows, without those on the lowest
/// level
fn hanging(mesh: &Mesh, limit: f64) -> Result<Vec<usize>, SheetError> {
    if !(0.0..=90.0).contains(&limit) {
        return Err(SheetError::BadAngle);
    }
    // a slope of exactly the limit is allowed, whatever rounding did to it
    let least = sin(radians(limit)) + 1e-4;
    let bed = mesh.bounds().low.z + ON_BED;
    let hangs = |&(t, places): &(usize, [V3; 3])| {
        let rests = places.iter().all(|p| p.z <= bed);
        !rests && -mesh.normals[t].z > least
    };
    Ok(mesh
        .triangles()
        .enumerate()
        .filter(hangs)
        .map(|(t, _)| t)
        .collect())
}

/// Whether a place lies on a level triangle or on its edge
fn lies_on(p: V3, [a, b, c]: [V3; 3]) -> bool {
    let side = |a: V3, b: V3| (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x);
    let sides = [side(a, b), side(b, c), side(c, a)];
    let is_inside = sides.iter().all(|&s| s >= -1e-9) || sides.iter().all(|&s| s <= 1e-9);
    is_inside && (p.z - a.z).abs() <= ON_BED
}
