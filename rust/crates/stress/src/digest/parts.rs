//! The faces, edges, corners and names of a solid, and what searches find on it

use bloodcad_kernel::{
    Direction, EdgeFinder, EdgeKind, EdgeRule, FaceFinder, FaceName, FaceNameErrorKind, FaceRule,
    FinderOrder, Id, InspectErrorKind, LoopFinder, LoopRule, ORIGIN, Plane, Solid, Surface,
    Topology, V3, VertexFinder, v3,
};

use super::Hash;
use crate::cases::{Case, Family};
use crate::dice::Dice;

impl Hash {
    pub(super) fn number(&mut self, x: f64) {
        self.add(bits(x));
    }

    pub(super) fn place(&mut self, p: V3) {
        for x in [p.x, p.y, p.z] {
            self.number(x);
        }
    }

    /// Adds a surface, and gives the number of its kind
    pub(super) fn surface(&mut self, s: Surface) -> u64 {
        let kind = match s {
            Surface::Flat { .. } => 1,
            Surface::Cylinder { .. } => 2,
            Surface::Cone { .. } => 3,
            Surface::Sphere { .. } => 4,
            Surface::Torus { .. } => 5,
            Surface::Turned { .. } => 6,
            Surface::Free => 7,
            Surface::Unknown { .. } => 8,
        };
        self.add(kind);
        match s {
            Surface::Flat { through, outward } => {
                self.place(through);
                self.place(outward.vector());
            }
            Surface::Cylinder {
                axis,
                radius,
                hollow,
            } => {
                self.place(axis.through);
                self.place(axis.direction.vector());
                self.number(radius);
                self.add(hollow.into());
            }
            Surface::Cone {
                axis,
                degrees,
                hollow,
            } => {
                self.place(axis.through);
                self.place(axis.direction.vector());
                self.number(degrees);
                self.add(hollow.into());
            }
            Surface::Sphere {
                center,
                radius,
                hollow,
            } => {
                self.place(center);
                self.number(radius);
                self.add(hollow.into());
            }
            Surface::Torus {
                axis,
                ring_radius,
                tube_radius,
                hollow,
            } => {
                self.place(axis.through);
                self.place(axis.direction.vector());
                self.number(ring_radius);
                self.number(tube_radius);
                self.add(hollow.into());
            }
            Surface::Turned { axis, off, .. } => {
                self.place(axis.through);
                self.place(axis.direction.vector());
                self.number(off);
            }
            Surface::Free | Surface::Unknown { .. } => {}
        }
        kind
    }

    pub(super) fn done(&self, name: &str, count: usize) -> String {
        format!("{name}{count}:{}", self.0)
    }
}

/// The bits of a number. Both zeros are the same
fn bits(x: f64) -> u64 {
    (x + 0.0).to_bits()
}

fn name_error(kind: &FaceNameErrorKind) -> String {
    match kind {
        FaceNameErrorKind::Unknown { known } => format!("Unknown({})", known.join("+")),
        FaceNameErrorKind::OtherSides { sides } => format!("OtherSides({sides})"),
        FaceNameErrorKind::Several { count } => format!("Several({count})"),
        FaceNameErrorKind::Joined { with } => format!("Joined({})", with.join("+")),
        FaceNameErrorKind::Apart { .. } => "Apart".into(),
        FaceNameErrorKind::Inspect(_) => "Inspect".into(),
        other => format!("{other:?}"),
    }
}

pub(super) fn error(kind: InspectErrorKind) -> String {
    format!("InspectError.{kind:?}")
}

/// A direction for sums that tell places apart
const WEIGHTS: V3 = v3(1.0, 2.0, 3.0);

fn digest_faces(t: &Topology<'_>) -> String {
    let mut h = Hash::new();
    for f in t.faces() {
        h.add(f.number().index() as u64);
        h.add(f.is_exact().into());
        h.number(f.area());
        h.place(f.center());
        h.place(f.bounds().low);
        h.place(f.bounds().high);
        for k in f.triangles() {
            h.add(k.row() as u64);
        }
        // the reference gives the mean of a ring as its direction, and the engine gives none
        let mean = f
            .triangles()
            .iter()
            .fold(ORIGIN, |sum, &k| sum + t.solid().normal(k) * 0.5);
        if mean.len() > 1e-6 * f.area() {
            h.place(Direction::new(mean).unwrap().vector());
        }
        h.surface(f.surface());
    }
    h.done("f", t.faces().len())
}

fn digest_edges(t: &Topology<'_>) -> String {
    let mut h = Hash::new();
    for e in t.edges() {
        match e.kind() {
            EdgeKind::Straight { along } => {
                h.add(1);
                h.place(along.vector());
            }
            EdgeKind::Round {
                center,
                axis,
                radius,
                whole,
            } => {
                h.add(2);
                h.place(center);
                h.place(axis.vector());
                h.number(radius);
                h.add(whole.into());
            }
            EdgeKind::Curved => h.add(3),
        }
        h.number(e.length());
        h.number(e.angle());
        h.place(e.center());
        for &p in e.points() {
            h.place(p);
        }
        if let Ok(Some(ends)) = t.ends_of(e) {
            for v in ends {
                h.place(v.at());
            }
        }
        if let Ok(d) = e.tangent_at(0.3) {
            h.place(d.vector());
        }
        if let Ok(p) = e.point_at(0.7) {
            h.place(p);
        }
    }
    h.done("e", t.edges().len())
}

fn digest_corners(t: &Topology<'_>) -> String {
    let mut h = Hash::new();
    for v in t.vertices() {
        h.place(v.at());
    }
    h.done("v", t.vertices().len())
}

fn digest_walks(t: &Topology<'_>) -> String {
    let mut h = Hash::new();
    let loops = t.loops();
    for l in &loops {
        h.number(l.length());
        h.add(l.edges().len() as u64);
        for &p in l.points() {
            h.place(p);
        }
    }
    h.done("l", loops.len())
}

/// What the faces answer about places near them
fn digest_answers(t: &Topology<'_>, some: V3) -> String {
    let mut h = Hash::new();
    for f in t.faces() {
        match t.curvature_at(f, f.center()) {
            Ok(c) => {
                h.number(c.most);
                h.number(c.least);
            }
            Err(_) => h.add(9),
        }
        if let Ok(p) = t.nearest_on(f, some) {
            h.place(p);
        }
        if let Ok(o) = t.outward_at(f, some) {
            h.place(o.vector());
        }
        match t.profile_of(f) {
            Ok((profile, plane)) => {
                h.number(profile.area());
                h.place(plane.origin());
                h.place(plane.normal().vector());
            }
            Err(_) => h.add(9),
        }
    }
    h.done("c", 0)
}

fn digest_names(s: &Solid, t: &Topology<'_>, out: &mut Vec<String>) {
    let mut asked = vec![FaceName::feature("nobody")];
    for n in s.face_names() {
        let whole = FaceName::feature(&n);
        asked.extend([whole.clone(), whole.start(), whole.end()]);
        let sides = [(0, 1), (0, 4), (1, 4), (2, 4), (3, 4), (4, 4)];
        asked.extend(sides.map(|(i, of)| whole.side(i, of)));
    }
    for n in &asked {
        let mut h = Hash::new();
        let said = match s.named_surface(n) {
            Ok(f) => {
                h.surface(f);
                "s".into()
            }
            Err(e) => name_error(&e.kind),
        };
        out.push(h.done(&said, 0));
        out.push(match t.named_face(n) {
            Ok(f) => bits(f.area()).to_string(),
            Err(e) => name_error(&e.kind),
        });
        out.push(match s.choose_named(n) {
            Ok(_) => "y".into(),
            Err(e) => name_error(&e.kind),
        });
    }
    for (i, n) in asked.iter().enumerate() {
        out.push(match s.named_edges(n, &asked[(i * 5 + 2) % asked.len()]) {
            Ok(_) => "y".into(),
            Err(e) => name_error(&e.kind),
        });
    }
}

/// What a random search is about
struct Asked {
    size: V3,
    low: V3,
    high: V3,
    some: V3,
    other: V3,
    way: Direction,
    /// An angle in degrees
    near: f64,
    level: Plane,
    face: usize,
    edge: usize,
}

impl Asked {
    /// Numbers for a solid, or none when the numbers of the seed give no plane
    fn new(s: &Solid, t: &Topology<'_>, d: &mut Dice, some: V3) -> Option<Self> {
        let bounds = s.bounds();
        let way = Direction::new(d.shift(1.0)).unwrap_or(Direction::Z);
        let face = d.row(t.faces().len());
        let edge = d.row(t.edges().len().max(1));
        let other = beside(s, d);
        let f = t.faces().iter().nth(face)?;
        let level = match f.surface() {
            Surface::Flat { through, outward } => Plane::facing(through, outward),
            _ => Plane::facing(some, way),
        };
        Some(Self {
            size: bounds.high - bounds.low,
            low: bounds.low,
            high: bounds.high,
            some,
            other,
            way,
            near: d.between(1.0, 90.0),
            level: level.ok()?,
            face,
            edge,
        })
    }

    fn orders(&self) -> [FinderOrder; 4] {
        [
            FinderOrder::Largest,
            FinderOrder::Smallest,
            FinderOrder::Farthest(self.way),
            FinderOrder::Nearest(self.some),
        ]
    }

    fn faces(&self, t: &Topology<'_>) -> Vec<FaceFinder> {
        let any = FaceFinder::new;
        let size = self.size;
        let f = t.faces().iter().nth(self.face).expect("a face of a solid");
        let radius = |size, slack| any().with(FaceRule::Radius { size, slack });
        let mut all = vec![
            any().flat(),
            any().round(),
            any().cylinder(),
            any().cone(),
            any().sphere(),
            any().torus(),
            any().facing(self.way, self.near),
            any().in_direction(self.way, self.near),
            any().at_angle(self.way, self.near),
            any().facing(Direction::Z, 0.0),
            any().at_angle(Direction::X, 90.0),
            any().with_area(f.area()),
            any().with(FaceRule::Area {
                size: size.x * size.y,
                slack: 0.3 * size.x * size.y,
            }),
            radius(size.x, 0.4 * size.x),
            radius(5.0, 4.0),
            any().at_distance(0.0, f.center()),
            any().on_plane(self.level),
            any().within(self.some, self.other),
            any().within(self.low, self.some),
            any().beside(any().among([f])),
            any().beside(any().round()).flat(),
            any().numbered(f.number()),
            any()
                .facing(self.way, self.near)
                .or(any().round())
                .not(any().beside(any().cylinder())),
        ];
        for n in t.solid().face_names() {
            let whole = FaceName::feature(&n);
            all.push(any().named(whole.clone()));
            all.push(any().named(whole.end()));
        }
        all
    }

    fn edges(&self, t: &Topology<'_>) -> Vec<EdgeFinder> {
        let any = EdgeFinder::new;
        let face = FaceFinder::new;
        let size = self.size;
        let f = t.faces().iter().nth(self.face).expect("a face of a solid");
        let mut all = vec![
            any().straight(),
            any().round(),
            any().curved(),
            any().convex(),
            any().concave(),
            any().closed(),
            any().in_direction(self.way, self.near),
            any().in_direction(Direction::Z, 0.0),
            any().at_angle(self.way, self.near),
            any().with_length(size.x),
            any().with(EdgeRule::Length {
                size: size.y,
                slack: 0.5 * size.y,
            }),
            any().with(EdgeRule::Radius {
                size: 5.0,
                slack: 4.0,
            }),
            any().with_angle(60.0, 120.0),
            any().on_plane(self.level),
            any().within(self.some, self.other),
            any().within(self.some, self.high),
            any().beside(face().among([f])),
            any().between(face().flat(), face().round()),
            any().at_distance(0.0, corner_or(t, self.some)),
            any().straight().not(any().convex()).or(any().round()),
        ];
        if let Some(e) = t.edges().iter().nth(self.edge) {
            all.push(any().among([e]));
            all.push(any().with_length(e.length()));
        }
        all
    }
}

fn corner_or(t: &Topology<'_>, p: V3) -> V3 {
    t.vertices().iter().next().map_or(p, |v| v.at())
}

/// A place in the box of a solid or a little beside it
fn beside(s: &Solid, d: &mut Dice) -> V3 {
    let bounds = s.bounds();
    let size = bounds.high - bounds.low;
    let mut along = |low: f64, size: f64| low + size * d.between(-0.2, 1.2);
    let x = along(bounds.low.x, size.x);
    let y = along(bounds.low.y, size.y);
    let z = along(bounds.low.z, size.z);
    v3(x, y, z)
}

fn digest_searches(t: &Topology<'_>, asked: &Asked) -> String {
    let mut out = Vec::new();
    let mut say = |answer: Result<String, bloodcad_kernel::InspectError>| {
        out.push(answer.unwrap_or_else(|e| error(e.kind)));
    };
    for x in asked.faces(t) {
        say(t.find_faces(&x).map(|all| all.count().to_string()));
        for o in asked.orders() {
            say(t
                .first_face(&x, o)
                .map(|f| f.triangles()[0].row().to_string()));
        }
    }
    for x in asked.edges(t) {
        say(t.find_edges(&x).map(|all| all.count().to_string()));
        for o in asked.orders() {
            let sum = |e: &bloodcad_kernel::Edge| bits(e.center().dot(WEIGHTS)).to_string();
            say(t.first_edge(&x, o).map(sum));
        }
    }
    let f = t.faces().iter().nth(asked.face).expect("a face of a solid");
    let any = VertexFinder::new;
    for x in [
        any().within(asked.some, asked.other),
        any().beside(FaceFinder::new().among([f])),
        any().at(corner_or(t, asked.some)),
        any(),
    ] {
        say(t.find_vertices(&x).map(|all| all.count().to_string()));
        say(t
            .nearest_vertex(&x, asked.some)
            .map(|v| bits(v.at().dot(WEIGHTS)).to_string()));
    }
    let any = LoopFinder::new;
    for x in [
        any().with_edge_count(4),
        any().with(LoopRule::Length {
            size: asked.size.x,
            slack: asked.size.x,
        }),
        any().around(FaceFinder::new().round()),
    ] {
        say(t.find_loops(&x).map(|all| all.count().to_string()));
    }
    out.join(",")
}

pub(super) fn digest_solid(s: &Solid, seed: u64) -> String {
    let t = match s.topology() {
        Ok(t) => t,
        Err(e) => return error(e.kind),
    };
    let mut d = Dice::new(seed);
    let some = beside(s, &mut d);
    let mut out = vec![
        digest_faces(&t),
        digest_edges(&t),
        digest_corners(&t),
        digest_walks(&t),
        digest_answers(&t, some),
    ];
    digest_names(s, &t, &mut out);
    let Some(asked) = Asked::new(s, &t, &mut d, some) else {
        return "no plane".into();
    };
    out.push(digest_searches(&t, &asked));
    out.join(" ")
}

/// The parts of both solids of a case, with a name each, and of what the Booleans make of them
pub fn digest_parts(family: Family, seed: u64) -> String {
    let Ok(c) = Case::build(family, seed) else {
        return "unbuilt".into();
    };
    let (Ok(p), Ok(q)) = (c.p.named("p"), c.q.named("q")) else {
        return "unnamed".into();
    };
    let mut out = vec![
        format!("p {}", digest_solid(&p, seed)),
        format!("q {}", digest_solid(&q, seed)),
    ];
    let made = [
        ("union", p.union(&q)),
        ("cut", p.cut(&q)),
        ("intersect", p.intersect(&q)),
    ];
    for (n, made) in made {
        let s = match made {
            Ok(s) => s,
            Err(e) => {
                out.push(format!("{n} ShapeError.{:?}", e.kind));
                continue;
            }
        };
        out.push(format!("{n} {}", digest_solid(&s, seed)));
        let joined = digest_solid(&s.with_flush_faces_joined(), seed);
        out.push(format!("{n}-joined {joined}"));
        let new = s.with_new_faces_named("new", &p);
        let new = new.map_or_else(|_| "none".into(), |m| digest_solid(&m, seed));
        out.push(format!("{n}-new {new}"));
    }
    out.join(&format!("\n{} {seed} ", family.name()))
}
