//! Drawings, grips, inlays and textures on random round parts, judged by integrals over the exact surface

mod falls;
mod grips;
mod inlays;
mod landings;
mod open_grips;
mod textures;
mod wires;

use std::f64::consts::PI;

use bloodcad_check::{Limits, read_bytes};
use bloodcad_kernel::trig::{cos, hypot, sin, sin_cos};
use bloodcad_kernel::{
    Affine, Affine2, DetailError, DetailErrorKind, Direction, Drawing, FileMesh, ORIGIN, Path,
    Profile, RingOptions, RoundOptions, ShapeError, Solid, Tolerance, V2, V3, cone, cylinder,
    revolve, sphere, v2, v3,
};

use crate::dice::Dice;
use crate::drawings::{Flat, gap};

pub use grips::GripCase;
pub use inlays::InlayCase;
pub use textures::{FreeWall, LaidTexture, Relief, TextureRun, Turning};
pub use wires::WireCase;

/// The round faces that a drawing goes on
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Host {
    /// A cylinder
    Tube,
    /// A cone
    Funnel,
    /// A ball
    Shell,
    /// An arc turned around an axis. It can be a barrel, a waist, or a part of a ring
    Bulge,
}

impl Host {
    /// All of them
    pub const ALL: [Self; 4] = [Self::Tube, Self::Funnel, Self::Shell, Self::Bulge];

    /// The word for it on the command line
    pub fn name(self) -> &'static str {
        match self {
            Self::Tube => "tube",
            Self::Funnel => "funnel",
            Self::Shell => "shell",
            Self::Bulge => "bulge",
        }
    }
}

/// What a family of cases does
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkinRun {
    /// A drawing raised from a wall, engraved or cut through
    Wall(Host),
    /// A grip around a bulge
    Grip,
    /// An inlay in a wall, square to the face or projected onto it
    Inlay,
    /// A drawing that falls onto a ball
    Fall,
    /// Lines of a drawing on a wall
    Wire,
    /// A drawing that falls onto a part with several surfaces over each other
    Landing,
    /// A grip that goes out over the end of a part
    OpenGrip,
    /// A hole through a thin wall around a small radius
    Small,
}

impl SkinRun {
    /// All of them
    pub const ALL: [Self; 11] = [
        Self::Wall(Host::Tube),
        Self::Wall(Host::Funnel),
        Self::Wall(Host::Shell),
        Self::Wall(Host::Bulge),
        Self::Grip,
        Self::Inlay,
        Self::Fall,
        Self::Wire,
        Self::Landing,
        Self::OpenGrip,
        Self::Small,
    ];

    /// The word for it on the command line
    pub fn name(self) -> &'static str {
        match self {
            Self::Wall(host) => host.name(),
            Self::Grip => "grip",
            Self::Inlay => "inlay",
            Self::Fall => "fall",
            Self::Wire => "wire",
            Self::Landing => "landing",
            Self::OpenGrip => "open-grip",
            Self::Small => "small",
        }
    }

    /// Makes the case of a seed and judges it
    pub fn judge(self, seed: u64) -> SkinVerdict {
        match self {
            Self::Wall(host) => skin_judge(host, seed),
            Self::Grip => grips::grip_judge(seed),
            Self::Inlay => inlays::inlay_judge(seed),
            Self::Fall => falls::fall_judge(seed),
            Self::Wire => wires::wire_judge(seed),
            Self::Landing => landings::landing_judge(seed),
            Self::OpenGrip => open_grips::open_judge(seed),
            Self::Small => small_judge(seed),
        }
    }
}

/// A wall between two round faces, with a place on one of them
#[derive(Clone, Debug)]
pub struct Wall {
    /// The part
    pub part: Solid,
    /// The place
    pub at: V3,
    /// The way up there
    pub up: Direction,
    host: Host,
    /// That of the face at the place
    radius: f64,
    /// The angle of a cone from its axis, or that of the place on the arc of a bulge
    lean: f64,
    /// 1 outside and -1 inside. On a bulge, 1 for material on the inside of the arc
    side: f64,
    /// How thick the wall is
    pub thickness: f64,
    /// How far from the place a drawing has room
    reach: f64,
    /// The radius of the arc of a bulge
    tube: f64,
    /// How large the wall is next to a usual one. Its facets are off by as much less
    size: f64,
}

/// What happens to a wall
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SkinWork {
    /// A drawing raised by a height
    Raise(f64),
    /// One engraved to a depth
    Engrave(f64),
    /// One cut through
    Pierce,
}

/// A wall and a drawing for it
#[derive(Clone, Debug)]
pub struct SkinCase {
    /// The wall
    pub wall: Wall,
    /// The drawing, around the place
    pub shape: Drawing,
    /// How high or deep it goes
    pub depth: f64,
    dice: Dice,
}

/// Why a seed has no case
#[derive(Clone, Copy, Debug)]
pub enum Unbuilt {
    /// The drawing fails, as when its shapes only touch
    Undrawn,
    /// The wall fails, which it never should
    NoWall(ShapeError),
    /// The drawing does not fit
    Unmoved,
}

/// A point of the sketch on a circle around (`ring`, 0)
fn spot(ring: f64, radius: f64, angle: f64) -> V2 {
    v2(ring + radius * cos(angle), radius * sin(angle))
}

/// A wall between two arcs around the same point, turned around an axis
fn bulge(d: &mut Dice) -> Result<Wall, ShapeError> {
    let (radius, tube) = (d.between(6.0, 20.0), d.between(4.0, 60.0));
    let side = d.sign();
    // a place that looks away from the axis or towards it, but not along it
    let lean = d.between(-1.1, 1.1);
    let lean = lean + if d.one_in(2) { 0.0 } else { PI };
    let ring = radius - tube * cos(lean);
    let thickness = d.between(0.1, 0.4) * tube.min(0.6 * radius);
    let most = d.between(0.1, 0.9) * radius;
    // the drawing stops where circles are 1.25 times longer or shorter than the one of the place
    let mut reach = 0.0;
    while reach < most {
        let next = reach + 0.01 * radius;
        let fits = [-1.0, 1.0].into_iter().all(|way| {
            let r = ring + tube * cos(lean + way * next / tube);
            r <= 1.24 * radius && r >= radius / 1.24
        });
        if !fits || next / tube > 1.4 {
            break;
        }
        reach = next;
    }
    // a little more wall than the drawing needs
    let half = (reach + 0.5) / tube;
    let far = tube - side * thickness;
    let mut edge = Path::start(spot(ring, tube, lean - half))?;
    edge.arc_through(spot(ring, tube, lean), spot(ring, tube, lean + half))?
        .line_to(spot(ring, far, lean + half))?
        .arc_through(spot(ring, far, lean), spot(ring, far, lean - half))?;
    let part = revolve(&Profile::new(edge.close()?)?, 360.0, Tolerance::STANDARD)?;
    let m = d.turn();
    let place = spot(ring, tube, lean);
    Ok(Wall {
        part: part.moved(m)?,
        at: m.point(v3(place.x, 0.0, place.y)),
        up: Direction::new(m.vector(v3(0.0, 0.0, 1.0)))?,
        host: Host::Bulge,
        radius,
        lean,
        side,
        thickness,
        reach,
        tube,
        size: 1.0,
    })
}

/// A cone that gets narrower upwards, between two heights below and above the place
fn narrowing(radius: f64, slope: f64, off: f64, low: f64, high: f64) -> Result<Solid, ShapeError> {
    // above its tip a cone ends
    let tip = (radius + off) / slope;
    let is_whole = high > tip - 1e-3;
    let top = if is_whole { tip } else { high };
    cone(
        radius + off + slope * low,
        if is_whole {
            0.0
        } else {
            radius + off - slope * top
        },
        low + top,
        above(-low),
    )
}

/// Options for a shape that stands on a height
fn above(z: f64) -> RoundOptions {
    RoundOptions {
        at: v3(0.0, 0.0, z),
        ..RoundOptions::default()
    }
}

impl Wall {
    fn new(host: Host, d: &mut Dice) -> Result<Self, ShapeError> {
        if host == Host::Bulge {
            return bulge(d);
        }
        let radius = d.between(4.0, 20.0);
        let side = d.sign();
        let lean = d.between(0.1, 1.1);
        let reach = d.between(0.1, 0.9) * radius;
        // level with the place, a leaning wall takes up more of the radius
        let level = if host == Host::Funnel { cos(lean) } else { 1.0 };
        let thickness = d.between(0.1, 0.45) * radius * level;
        let (outside, inside) = if side > 0.0 {
            (0.0, thickness)
        } else {
            (thickness, 0.0)
        };
        let (outer, inner) = match host {
            Host::Tube => {
                let half = reach + 1.0;
                (
                    cylinder(radius + outside, 2.0 * half, above(-half))?,
                    cylinder(radius - inside, 2.0 * half + 2.0, above(-half - 1.0))?,
                )
            }
            Host::Shell | Host::Bulge => (
                sphere(radius + outside, RingOptions::default())?,
                sphere(radius - inside, RingOptions::default())?,
            ),
            // the wall is equally thick everywhere, square to both cones
            Host::Funnel => {
                let (s, c) = sin_cos(lean);
                // the way through the wall leans, so it needs more room at the ends
                let room = reach * c + thickness * s + 0.5;
                let (low, high) = (room, room.min(0.95 * radius * c / s));
                (
                    narrowing(radius, s / c, outside / c, low, high)?,
                    narrowing(radius, s / c, -inside / c, low + 1.0, high + 1.0)?,
                )
            }
        };
        let m = d.turn();
        Ok(Self {
            part: outer.cut(&inner)?.moved(m)?,
            at: m.point(v3(radius, 0.0, 0.0)),
            up: Direction::new(m.vector(v3(0.0, 0.0, 1.0)))?,
            host,
            radius,
            lean,
            side,
            thickness,
            reach,
            tube: radius,
            size: 1.0,
        })
    }

    /// The same wall in another size, together with its facets
    fn sized(self, size: f64) -> Result<Self, ShapeError> {
        let m = Affine::scale(size, size, size, ORIGIN);
        Ok(Self {
            part: self.part.moved(m)?,
            at: m.point(self.at),
            radius: size * self.radius,
            thickness: size * self.thickness,
            reach: size * self.reach,
            tube: size * self.tube,
            size: size * self.size,
            ..self
        })
    }

    /// The tolerance that made the facets of the wall
    fn tolerance(&self) -> Result<Tolerance, ShapeError> {
        // the usual one is 0.01 mm and 8 degrees
        Tolerance::new(0.01 * self.size, 8.0)
    }

    /// What stands over 1 mm² of the drawing on a bulge, `y` above the place, up to a height
    fn column(&self, y: f64, height: f64) -> f64 {
        let up = if cos(self.lean) > 0.0 { 1.0 } else { -1.0 };
        let across = cos(self.lean + up * y / self.tube);
        let ring = self.radius - self.tube * cos(self.lean);
        let near = self.tube;
        let far = near + self.side * height;
        // the distance from the axis times that from the middle of the arc, summed up over the
        // height
        let sum = ring * (far * far - near * near) / 2.0
            + across * (far * far * far - near * near * near) / 3.0;
        self.side * sum / (near * self.radius)
    }

    /// What a drawing takes up between the face and a height over it, from integrals along its
    /// outline
    ///
    /// Over a point of the face, the space grows by the curvature of the face. The integrals of that
    /// over an area become ones along its edge
    fn space(&self, d: &Drawing, height: f64) -> Result<f64, ShapeError> {
        // five places on each short side
        const PLACES: [(f64, f64); 5] = [
            (0.0, 7.0 / 90.0),
            (0.25, 32.0 / 90.0),
            (0.5, 12.0 / 90.0),
            (0.75, 32.0 / 90.0),
            (1.0, 7.0 / 90.0),
        ];
        let fine = Tolerance::new(0.0001, 1.0)?;
        let area = d.area();
        let mut bent = 0.0;
        let tip = v2(0.0, self.radius / sin(self.lean));
        for l in d.loops() {
            let points = l.points(fine)?;
            for (&p, &q) in points.iter().zip(points.iter().cycle().skip(1)) {
                for (share, weight) in PLACES {
                    let at = p + (q - p) * share;
                    if self.host == Host::Bulge {
                        bent += weight * at.x * (q.y - p.y) * self.column(at.y, height);
                        continue;
                    }
                    let arm = if self.host == Host::Funnel {
                        at - tip
                    } else {
                        at
                    };
                    let far = arm.len();
                    if far < 1e-9 {
                        continue;
                    }
                    let turn = arm.cross(q - p) / (far * far);
                    bent += weight
                        * turn
                        * match self.host {
                            Host::Tube | Host::Bulge => 0.0,
                            Host::Funnel => far * cos(self.lean) / sin(self.lean),
                            Host::Shell => 1.0 - cos(far / self.radius),
                        };
                }
            }
        }
        let near = self.radius;
        let other = near + self.side * height;
        Ok(match self.host {
            Host::Tube => area * height * (1.0 + self.side * height / (2.0 * near)),
            Host::Funnel => area * height + self.side * height * height / 2.0 * bent,
            Host::Bulge => bent,
            Host::Shell => self.side * bent * (other * other * other - near * near * near) / 3.0,
        }
        .abs())
    }

    /// The part with a drawing on it
    pub fn with(&self, shape: &Drawing, work: SkinWork) -> Result<Solid, DetailError> {
        let areas = shape.profiles();
        let on = self.part.skin_at(self.at, self.up)?;
        let fine = self.tolerance()?;
        match work {
            SkinWork::Raise(h) => self.part.raised(areas, &on, h, fine),
            SkinWork::Engrave(h) => self.part.engraved(areas, &on, h, fine),
            SkinWork::Pierce => self.part.pierced(areas, &on, fine),
        }
    }
}

impl SkinCase {
    /// The wall and the drawing of a seed
    pub fn new(host: Host, seed: u64) -> Result<Self, Unbuilt> {
        let mut d = Dice::new(seed);
        let family = Flat::ALL[d.row(Flat::ALL.len())];
        let drawn = family.shape(&mut d).map_err(|_| Unbuilt::Undrawn)?;
        let wall = Wall::new(host, &mut d).map_err(Unbuilt::NoWall)?;
        let b = drawn.bounds();
        let c = b.center();
        // the drawing fills a part of the room around the place, anywhere in it
        let size = hypot(b.width(), b.height()) / 2.0;
        let scale = d.between(0.3, 1.0) * wall.reach / size;
        let free = 0.7 * (wall.reach - scale * size);
        let turn = Affine2::turn(d.between(0.0, 360.0));
        let x = d.between(-free, free);
        let place = Affine2::shift(-c.x, -c.y)
            .then(turn)
            .then(Affine2::scale(scale, scale))
            .then(Affine2::shift(x, d.between(-free, free)));
        let shape = drawn.moved(place).map_err(|_| Unbuilt::Unmoved)?;
        let depth = d.between(0.2, 0.8) * wall.thickness;
        Ok(Self {
            wall,
            shape,
            depth,
            dice: d,
        })
    }
}

/// What the judge says about a wall
#[derive(Clone, Debug, Default)]
pub struct SkinVerdict {
    /// What is wrong
    pub faults: Vec<String>,
    /// Why the detail was refused, rightly or not
    pub refused: Option<DetailError>,
    /// Whether a solid was judged
    pub is_built: bool,
}

/// Whether facets of a drawing may meet, where two areas are this close or two edges leave a corner
/// side by side. `size` is that of the wall next to a usual one
fn is_too_close(shape: &Drawing, size: f64) -> bool {
    let areas = shape.profiles();
    let has_sharp_corner = areas
        .iter()
        .any(|p| p.corners().iter().any(|c| c.turn.abs() > 175.0));
    has_sharp_corner || nearest_areas(shape).is_ok_and(|gap| gap < 0.02 * size)
}

/// The gap between the two areas of a drawing that lie nearest to each other
fn nearest_areas(d: &Drawing) -> Result<f64, ShapeError> {
    let fine = Tolerance::new(0.001, 5.0)?;
    let mut least = f64::INFINITY;
    for (i, area) in d.profiles().iter().enumerate() {
        for (k, other) in d.profiles().iter().enumerate() {
            if i == k {
                continue;
            }
            for l in area.loops() {
                for p in l.points(fine)? {
                    least = least.min(gap(other.loops(), p));
                }
            }
        }
    }
    Ok(least)
}

/// Whether code that does not use the kernel finds nothing wrong with the file of a solid
pub fn check_file(solid: &Solid) -> Result<(), String> {
    let file = FileMesh::new([solid]).map_err(|e| format!("saves with {e}"))?;
    let meshes = read_bytes(&file.to_stl(), "skin.stl", &Limits::USUAL).unwrap_or_default();
    let [mesh] = meshes.as_slice() else {
        return Err("has a bad file".into());
    };
    if mesh.mesh.report().is_clean() {
        Ok(())
    } else {
        Err("is not clean".into())
    }
}

/// How far the sides of a detail may miss the way straight up or down from the drawing, in mm. The
/// facets of the wall, of a curve in the drawing and of the side itself are off by 0.01 each
const SIDE_SLACK: f64 = 0.03;

/// How many places on the sides of a detail are looked at
const SIDE_PLACES: usize = 48;

/// Places along the outline of a drawing, each with the share of the depth to look at below it.
/// `None` when the drawing has no facets
fn places_along(shape: &Drawing, radius: f64) -> Option<Vec<(V2, f64)>> {
    let fine = Tolerance::new(0.001, 5.0).ok()?;
    let mut places = Vec::new();
    for l in shape.loops() {
        let points = l.points(fine).ok()?;
        for (&p, &q) in points.iter().zip(points.iter().cycle().skip(1)) {
            // long sides twist the most, between their ends
            let count = ((q - p).len() / (0.05 * radius)).ceil().min(20.0) as usize;
            places.extend((0..count).map(|i| p + (q - p) * ((i as f64 + 0.5) / count as f64)));
        }
    }
    let every = places.len().div_ceil(SIDE_PLACES).max(1);
    let shares = [0.25, 0.5, 0.75].into_iter().cycle();
    Some(places.into_iter().step_by(every).zip(shares).collect())
}

/// The place on the sides of a detail that the solid misses by the most, where these go up or down
/// to a height from the drawing
fn side_off(wall: &Wall, shape: &Drawing, height: f64, solid: &Solid) -> Option<(f64, V3)> {
    let on = wall.part.skin_at(wall.at, wall.up).ok()?;
    places_along(shape, wall.radius)?
        .into_iter()
        .filter_map(|(p, share)| {
            let there = on.place(p, share * height);
            let near = solid.nearest(there).ok()?;
            Some((near.distance_to(there), there))
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
}

/// Puts a random drawing on a random wall, and judges what it adds or takes
fn skin_judge(host: Host, seed: u64) -> SkinVerdict {
    let mut v = SkinVerdict::default();
    let mut case = match SkinCase::new(host, seed) {
        Ok(case) => case,
        Err(Unbuilt::NoWall(e)) => {
            v.faults.push(format!("the wall fails with {e}"));
            return v;
        }
        Err(Unbuilt::Undrawn | Unbuilt::Unmoved) => return v,
    };
    let work = match case.dice.pick(3) {
        0 => SkinWork::Raise(case.depth),
        1 => SkinWork::Engrave(case.depth),
        _ => SkinWork::Pierce,
    };
    wall_judge(&case.wall, &case.shape, work)
}

/// Cuts a random drawing through a small wall
///
/// All of a wall gets smaller together with its facets, so every case works that works in the usual
/// size, but for drawings whose points come too close to cut between them
fn small_judge(seed: u64) -> SkinVerdict {
    let mut d = Dice::new(seed);
    let host = Host::ALL[d.row(Host::ALL.len())];
    // from 0.2 mm on
    let size = d.between(0.05, 0.25);
    let small = SkinCase::new(host, seed).ok().and_then(|case| {
        let shape = case.shape.moved(Affine2::scale(size, size)).ok()?;
        Some((case.wall.sized(size).ok()?, shape))
    });
    match small {
        Some((wall, shape)) => wall_judge(&wall, &shape, SkinWork::Pierce),
        None => SkinVerdict::default(),
    }
}

/// Judges what a detail adds to a wall or takes from it
fn wall_judge(wall: &Wall, shape: &Drawing, work: SkinWork) -> SkinVerdict {
    let mut v = SkinVerdict::default();
    // the height over the face where the drawing ends
    let height = match work {
        SkinWork::Raise(high) => high,
        SkinWork::Engrave(deep) => -deep,
        SkinWork::Pierce => -wall.thickness,
    };
    let what = format!(
        "{work:?} on a radius of {}, side {}, lean {}",
        wall.radius, wall.side, wall.lean
    );
    let solid = match wall.with(shape, work) {
        Ok(solid) => solid,
        Err(e) => {
            v.refused = Some(e);
            let is_right = match e.kind {
                DetailErrorKind::AreasMeet => is_too_close(shape, wall.size),
                // cuts keep 0.0002 mm away from the points of a drawing
                DetailErrorKind::TooFine => wall.size < 1.0,
                _ => false,
            };
            if !is_right {
                v.faults.push(format!("{what} fails: {e}"));
            }
            return v;
        }
    };
    let taken = (solid.volume() - wall.part.volume()).abs();
    let Ok(wanted) = wall.space(shape, height) else {
        return v;
    };
    // two faces, each off by a chord of 0.01 mm at most, and the facets of round walls
    let bent = |radius: f64| 1.0 + height.abs() / radius;
    let slack = wall.size
        * (0.022 * shape.area() * bent(wall.radius) * bent(wall.tube)
            + 0.012 * height.abs() * shape.edge_length());
    if (taken - wanted).abs() > slack {
        v.faults
            .push(format!("{what} has {taken} mm3 and not {wanted}"));
    }
    match side_off(wall, shape, height, &solid) {
        Some((off, at)) if off > SIDE_SLACK * wall.size => v
            .faults
            .push(format!("{what} has a side that is {off} mm off at {at:?}")),
        Some(_) => {}
        None => v.faults.push(format!("{what} has no sides to look at")),
    }
    match check_file(&solid) {
        Ok(()) => v.is_built = true,
        Err(why) => v.faults.push(format!("{what} {why}")),
    }
    v
}
