//! Scenes in GLB files, the binary form of glTF

mod chunks;
mod json;
mod rows;
mod scene;

use std::collections::HashMap;

use bloodcad_kernel::{
    Affine, Color, ORIGIN,
    ShapeErrorKind::{OutOfReach, Singular},
    V3, v3,
};

use crate::colored::{ColoredMesh, ColoredTriangles};
use crate::error::{FilePlace, GlbList, ImportError, ImportErrorKind};
use crate::mesh::MOST_TRIANGLES;
use crate::text::check_length;
use crate::unit::{FileUnit, check_scale};

use scene::{Form, Group, Mesh, Scene, Way};

/// Most groups of triangles over all placed meshes
const MOST_GROUPS: usize = 100_000;

/// What the scene of a GLB file places
#[derive(Clone, Debug, PartialEq)]
pub struct Glb {
    /// Every placed mesh, in the order of the scene
    pub parts: Vec<GlbPart>,
    /// Placed meshes that are hidden, that are only points or lines, or whose triangles cover
    /// nothing
    pub skipped: usize,
}

/// One placed mesh of a GLB file, in millimeters and with z up
#[derive(Clone, Debug, PartialEq)]
pub struct GlbPart {
    /// The name of its place in the scene, or else of the mesh, or empty
    pub name: String,
    /// The color of the largest area that has a plain one
    ///
    /// Pictures and colors of single corners are not read, so what they paint has no color here
    pub color: Option<Color>,
    /// Its triangles
    pub mesh: ColoredMesh,
}

/// Reads the scene of a GLB file, the binary form of glTF: triangles, places, names and plain
/// colors
///
/// The result has z up and is in millimeters. GLB files are in meters by definition, so
/// [`FileUnit::Meter`] is the unit unless an app wrote other lengths. Each place in the scene that
/// has a mesh gives a part. Fails with `Compressed` when the file has the triangles only packed,
/// and with `Posed` when a skeleton shapes them
pub fn read_glb(data: &[u8], unit: FileUnit) -> Result<Glb, ImportError> {
    check_length(data)?;
    let file = chunks::split(data)?;
    let scene = scene::read(&file)?;
    let k = unit.millimeters();
    // y is up in the file, and what faces the viewer looks along z
    let upright = Affine {
        x: v3(k, 0.0, 0.0),
        y: v3(0.0, 0.0, k),
        z: v3(0.0, -k, 0.0),
        origin: ORIGIN,
    };
    let mut out = Glb {
        parts: Vec::new(),
        skipped: 0,
    };
    let mut room = Room {
        groups: MOST_GROUPS,
        triangles: MOST_TRIANGLES,
    };
    let mut waiting = Waiting::new(scene.nodes.len());
    waiting.add(&scene.roots, upright, false)?;
    while let Some(next) = waiting.places.pop() {
        let node = &scene.nodes[next.node];
        let at = node.place.then(next.around);
        // a hidden node hides all that it holds
        let is_hidden = next.is_hidden || node.is_hidden;
        waiting.add(&node.children, at, is_hidden)?;
        let Some(mesh) = node.mesh.map(|m| &scene.meshes[m]) else {
            continue;
        };
        if is_hidden {
            out.skipped += 1;
            continue;
        }
        let place = FilePlace::Entry(GlbList::Node, next.node);
        match node.form {
            Form::AsStored => {}
            Form::Posed => return Err(ImportErrorKind::Posed.at(place)),
            Form::Repeated => return Err(ImportErrorKind::Unsupported.at(place)),
        }
        let placed = place_mesh(file.body, &scene, mesh, at, &mut room);
        let placed = placed.map_err(|e| ImportError {
            place: e.place.or(Some(place)),
            ..e
        })?;
        let Some((mesh_there, color)) = placed else {
            out.skipped += 1;
            continue;
        };
        let name = [&node.name, &mesh.name].into_iter().find(|n| !n.is_empty());
        out.parts.push(GlbPart {
            name: name.cloned().unwrap_or_default(),
            color,
            mesh: mesh_there,
        });
    }
    if out.parts.is_empty() {
        return Err(ImportErrorKind::Empty.into());
    }
    Ok(out)
}

/// A node that still has to be placed, and what the ones around it say
struct Next {
    node: usize,
    around: Affine,
    is_hidden: bool,
}

/// The nodes that still have to be placed, the next one last
struct Waiting {
    places: Vec<Next>,
    seen: Vec<bool>,
}

impl Waiting {
    fn new(nodes: usize) -> Self {
        Self {
            places: Vec::new(),
            seen: vec![false; nodes],
        }
    }

    /// Puts nodes on the pile so that the first one comes off first
    fn add(&mut self, nodes: &[usize], around: Affine, is_hidden: bool) -> Result<(), ImportError> {
        for &node in nodes.iter().rev() {
            // no node stands in two others, which also rules out one that contains itself
            if std::mem::replace(&mut self.seen[node], true) {
                return Err(ImportErrorKind::BadEntry.at(FilePlace::Entry(GlbList::Node, node)));
            }
            self.places.push(Next {
                node,
                around,
                is_hidden,
            });
        }
        Ok(())
    }
}

/// How much more may be placed
struct Room {
    groups: usize,
    triangles: usize,
}

impl Room {
    fn take(&mut self, triangles: usize) -> Result<(), ImportError> {
        let too_many = |most| ImportErrorKind::TooMany { most };
        let groups = self.groups.checked_sub(1);
        self.groups = groups.ok_or(too_many(MOST_GROUPS))?;
        let left = self.triangles.checked_sub(triangles);
        self.triangles = left.ok_or(too_many(MOST_TRIANGLES))?;
        Ok(())
    }
}

/// The triangles of a mesh at a place with the color of the largest area, or nothing when they
/// cover nothing
fn place_mesh(
    body: &[u8],
    scene: &Scene,
    mesh: &Mesh,
    at: Affine,
    room: &mut Room,
) -> Result<Option<(ColoredMesh, Option<Color>)>, ImportError> {
    let sides = [at.x, at.y, at.z];
    // apps hide things by scaling them to nothing
    if sides.iter().all(|s| s.len() == 0.0) {
        return Ok(None);
    }
    check_scale(&sides.map(V3::len))?;
    let size = at.x.len() * at.y.len() * at.z.len();
    let is_solid = at.x.cross(at.y).dot(at.z).abs() > 1e-9 * size;
    if !is_solid {
        return Err(ImportErrorKind::Shape(Singular.into()).into());
    }
    let mut triangles = ColoredTriangles::default();
    let mut areas: HashMap<Color, f64> = HashMap::new();
    let mut covers = false;
    for group in &mesh.groups {
        let placed = place_group(body, scene, group, at, room, &mut triangles)?;
        covers |= placed.covers;
        if let Some(c) = group.color {
            *areas.entry(c).or_default() += placed.twice_the_area;
        }
    }
    if !covers {
        return Ok(None);
    }
    // in the order of the file, so that equal areas give the first
    let (mut color, mut most) = (None, 0.0);
    for c in mesh.groups.iter().filter_map(|g| g.color) {
        if areas[&c] > most {
            (color, most) = (Some(c), areas[&c]);
        }
    }
    Ok(Some((triangles.finish()?, color)))
}

struct PlacedGroup {
    twice_the_area: f64,
    /// It has triangles that are more than needles
    covers: bool,
}

fn place_group(
    body: &[u8],
    scene: &Scene,
    group: &Group,
    at: Affine,
    room: &mut Room,
    out: &mut ColoredTriangles,
) -> Result<PlacedGroup, ImportError> {
    let bad = |i| ImportErrorKind::BadEntry.at(FilePlace::Entry(GlbList::Accessor, i));
    let points = scene.places(group)?;
    let order = scene.order(group)?;
    let corners = order.map_or(points.count, |(_, o)| o.count);
    let count = match group.way {
        Way::Threes => corners / 3,
        Way::Strip | Way::Fan => corners.saturating_sub(2),
    };
    room.take(count)?;
    let is_mirrored = at.mirrors();
    let mut placed = PlacedGroup {
        twice_the_area: 0.0,
        covers: false,
    };
    for t in 0..count {
        let mut places = [ORIGIN; 3];
        for (place, corner) in places.iter_mut().zip(group.way.corners(t)) {
            let i = match order {
                None => corner,
                Some((accessor, o)) => o.index(body, corner).ok_or(bad(accessor))?,
            };
            if i >= points.count {
                return Err(bad(group.order.unwrap_or(group.places)));
            }
            let p = points.place(body, i);
            if !p.is_finite() {
                return Err(bad(group.places));
            }
            *place = at.point(p);
            if !place.is_in_reach() {
                return Err(ImportErrorKind::Shape(OutOfReach.into()).into());
            }
        }
        let [a, b, c] = places;
        let turned = if is_mirrored { [a, c, b] } else { places };
        if !out.push(turned, group.color) {
            continue;
        }
        let (u, v) = (b - a, c - a);
        let twice = u.cross(v).len();
        // a flat needle stays, as its neighbors need it to meet
        placed.covers |= twice > 1e-9 * (u.dot(u) + v.dot(v));
        placed.twice_the_area += twice;
    }
    Ok(placed)
}
