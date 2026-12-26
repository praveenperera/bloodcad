//! One short text for each result, to compare two engines bit for bit

mod broken;
mod edited;
mod features;
mod fields;
mod files;
mod frames;
mod free;
mod laid;
mod parts;
mod pictures;
mod repeated;
mod shells;
mod sizes;
mod skins;
mod steps;
mod stored;
mod stretched;
mod swept;
mod thinned;
mod trimmed;
mod walls;

use std::fmt::Write as _;

use feruscad_kernel::{
    Affine, Bounds, ChamferSize, Curve, Drawing, EdgeError, EdgeTrouble, Growth, Id, LargestEdge,
    LayerHeight, LongestBridge, NoEdgeRoom, OverhangAngle, OverhangHold, OverhangPlace, ShapeError,
    Solid, V3, v3,
};

use crate::answer::Answer;
use crate::arrays::{Array, Plan};
use crate::cases::{Case, Family};
use crate::chains::{CHAIN, Chain, Lined};
use crate::drawings::{Flat, Sizes, Work};
use crate::edges::CaseError;
use crate::edges::family::{Edges, Worked};

pub use broken::digest_broken;
pub use edited::digest_edited;
pub use features::{digest_features, digest_machined};
pub use fields::digest_grown;
pub use files::digest_file;
pub use frames::digest_frame;
pub use free::digest_free;
pub use laid::digest_laid;
pub use parts::digest_parts;
pub use pictures::digest_picture;
pub use repeated::digest_repeated;
pub use shells::{digest_any_shells, digest_mixed, digest_shells};
pub use sizes::digest_sizes;
pub use skins::{
    digest_grip, digest_inlay, digest_nozzle, digest_skin, digest_texture, digest_wire,
};
pub use steps::digest_steps;
pub use stored::{digest_found, digest_stored};
pub use stretched::digest_stretched;
pub use swept::{digest_made, digest_swept};
pub use thinned::digest_thinned;
pub use trimmed::digest_trimmed;
pub use walls::digest_walls;

/// A number that changes with any bit of what is added to it
pub(crate) struct Hash(u64);

impl Hash {
    pub(crate) fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }

    pub(crate) fn add(&mut self, word: u64) {
        self.0 = (self.0 ^ word).wrapping_mul(0x100_0000_01b3);
        self.0 ^= self.0 >> 29;
    }

    pub(crate) fn value(&self) -> u64 {
        self.0
    }
}

/// A number for a solid that changes with any bit of its points, corners and face numbers
pub fn digest_of(s: &Solid) -> String {
    let mut h = Hash::new();
    for n in [s.points().len(), s.triangle_count(), s.face_count()] {
        h.add(n as u64);
    }
    for p in s.points() {
        // both zeros are the same place
        for x in [p.x, p.y, p.z] {
            h.add((x + 0.0).to_bits());
        }
    }
    for c in s.corners() {
        h.add(c.row() as u64);
    }
    for f in s.face_numbers() {
        h.add(f.index() as u64);
    }
    format!("{}:{}", s.triangle_count(), h.0)
}

/// Three texts for a solid: its points and triangles, its face numbers, and how many faces it has
///
/// So that a change to the faces does not hide whether the shape is still the same
fn digest_shape(s: &Solid) -> String {
    let mut shape = Hash::new();
    for n in [s.points().len(), s.triangle_count()] {
        shape.add(n as u64);
    }
    for p in s.points() {
        for x in [p.x, p.y, p.z] {
            shape.add((x + 0.0).to_bits());
        }
    }
    for c in s.corners() {
        shape.add(c.row() as u64);
    }
    let mut numbers = Hash::new();
    numbers.add(s.face_count() as u64);
    for f in s.face_numbers() {
        numbers.add(f.index() as u64);
    }
    let found = s.topology();
    let found = found.map_or_else(|_| "none".into(), |t| t.faces().len().to_string());
    format!("{}:{}/{}/{found}", s.triangle_count(), shape.0, numbers.0)
}

fn digest_answer(a: &Answer) -> String {
    match a {
        Answer::Solid(s) => digest_of(s),
        Answer::Nothing => "ShapeError.Nothing".into(),
        Answer::Refused(kind) => format!("ShapeError.{kind:?}"),
    }
}

/// The two solids of a case and their union, cut and intersection
pub fn digest_pair(family: Family, seed: u64) -> String {
    let c = match Case::build(family, seed) {
        Ok(c) => c,
        Err(e) => return format!("unbuilt ShapeError.{:?}", e.kind),
    };
    let made = [c.p.union(&c.q), c.p.cut(&c.q), c.p.intersect(&c.q)]
        .map(|made| digest_answer(&made.into()));
    format!("{} {} {}", digest_of(&c.p), digest_of(&c.q), made.join(" "))
}

/// The results of all steps of a chain
pub fn digest_chain(family: Family, seed: u64) -> String {
    let Ok(mut chain) = Chain::new(family, seed) else {
        return "unbuilt".into();
    };
    let mut out = Vec::new();
    let mut part = chain.first.p.clone();
    for _ in 0..CHAIN {
        let (tool, op) = chain.next_step();
        let made = Answer::from(part.combine(tool, op, feruscad_kernel::Look::Changed));
        out.push(digest_answer(&made));
        if let Answer::Solid(s) = made {
            part = s;
        }
    }
    let Some(Lined { part, blocks }) = Lined::new(&chain.first, seed) else {
        return "lineless".into();
    };
    for b in &blocks {
        for made in [part.cut(b), part.union(b), b.union(&part)] {
            out.push(digest_answer(&made.into()));
        }
    }
    out.join(" ")
}

/// The part that the steps of a plan leave
pub fn digest_array(family: Array, seed: u64) -> String {
    let mut out = String::new();
    match Plan::new(family, seed).solid(family, seed) {
        Ok(Some(s)) => out.push_str(&digest_of(&s)),
        Ok(None) => out.push_str("Nothing"),
        Err(e) => write!(out, "ShapeError.{:?}", e.kind).expect("a text takes everything"),
    }
    out
}

/// Any number of a curve, in the order of its fields
fn curve_numbers(c: Curve) -> Vec<f64> {
    let (points, turn) = match c {
        Curve::Line { from, to } => (vec![from, to], None),
        Curve::Bezier { from, a, b, to } => (vec![from, a, b, to], None),
        Curve::Arc {
            from,
            to,
            center,
            u,
            v,
            start,
            sweep,
        } => (vec![from, to, center, u, v], Some([start, sweep])),
    };
    let places = points.into_iter().flat_map(|p| [p.x, p.y]);
    places.chain(turn.into_iter().flatten()).collect()
}

fn digest_drawing(d: &Drawing) -> String {
    let mut h = Hash::new();
    let mut count = 0;
    for p in d.profiles() {
        h.add(p.loops().len() as u64);
        for l in p.loops() {
            h.add(l.curves().len() as u64);
            count += l.curves().len();
            for x in l.curves().iter().flat_map(|&c| curve_numbers(c)) {
                h.add((x + 0.0).to_bits());
            }
        }
    }
    format!("{count}:{}", h.0)
}

/// Both drawings of a seed and everything that is made of them
pub fn digest_flat(family: Flat, seed: u64) -> String {
    let pair = match family.pair(seed) {
        Ok(pair) => pair,
        Err(e) => return format!("unbuilt {:?}", e.kind),
    };
    let width = Sizes::new(seed).width;
    let made = Work::ALL.map(|work| match work.of(&pair, width) {
        Ok(d) => digest_drawing(&d),
        Err(e) => format!("{:?}", e.kind),
    });
    let [a, b] = pair.map(|d| digest_drawing(&d));
    format!("{a} {b} {}", made.join(" "))
}

/// The bits of a number, with both zeros as the same
fn bits(x: f64) -> u64 {
    (x + 0.0).to_bits()
}

fn digest_edge_error(e: &CaseError) -> String {
    let NoEdgeRoom {
        place: p,
        why,
        largest,
    } = match e {
        CaseError::Edge(EdgeError::NoRoom(room)) => room,
        CaseError::Edge(EdgeError::Shape(e)) | CaseError::Shape(e) => {
            return format!("ShapeError.{:?}", e.kind);
        }
        CaseError::Edge(e) => return format!("{e:?}"),
        CaseError::Pick(e) => return format!("{:?}", e.kind),
        CaseError::Sweep(e) => return format!("{e:?}"),
    };
    let why = match *why {
        EdgeTrouble::Bend(r) => format!("Bend,{}", bits(r)),
        EdgeTrouble::Narrow(w) => format!("Narrow,{}", bits(w)),
        EdgeTrouble::Together => "Together".into(),
        EdgeTrouble::NotSeen => "NotSeen".into(),
    };
    let largest = match *largest {
        LargestEdge::Radius { radius, .. } => format!("Radius,{}", bits(radius)),
        LargestEdge::Chamfer { size, .. } => match size {
            ChamferSize::Even(on) => format!("Even,{}", bits(on)),
            ChamferSize::Uneven { on, across } => {
                format!("Uneven,{},{}", bits(on), bits(across))
            }
            ChamferSize::Angled { on, degrees } => {
                format!("Angled,{},{}", bits(on), bits(degrees))
            }
        },
        LargestEdge::InPlaceOf { asked, radius } => {
            format!("InPlaceOf,{},{}", bits(asked), bits(radius))
        }
        LargestEdge::Every(share) => format!("Every,{}", bits(share)),
        LargestEdge::NotFound => "NotFound".into(),
        LargestEdge::Unsure => "Unsure".into(),
    };
    let [x, y, z] = [p.x, p.y, p.z].map(bits);
    format!("NoEdgeRoom,{x},{y},{z},{why},{largest}")
}

/// The solids of a family of edges, each before and after the work
pub fn digest_edges(family: Edges, seed: u64) -> String {
    let made = match family.results(seed) {
        Ok(made) => made,
        Err(e) => return format!("unbuilt {e}"),
    };
    let one = |Worked { solid, made }: &Worked| {
        let made = made.as_ref().map_or_else(digest_edge_error, digest_shape);
        format!("{}={made}", digest_of(solid))
    };
    made.iter().map(one).collect::<Vec<_>>().join(" ")
}

/// The hash of some numbers, with how many things they describe
struct Things {
    count: usize,
    numbers: Hash,
}

impl Things {
    fn new(count: usize) -> Self {
        Self {
            count,
            numbers: Hash::new(),
        }
    }

    fn with(mut self, numbers: impl IntoIterator<Item = f64>) -> Self {
        for x in numbers {
            self.numbers.add((x + 0.0).to_bits());
        }
        self
    }

    fn done(self) -> String {
        format!("{}:{}", self.count, self.numbers.0)
    }
}

fn place_of(p: V3) -> [f64; 3] {
    [p.x, p.y, p.z]
}

fn box_numbers(b: Bounds) -> impl Iterator<Item = f64> {
    [b.low, b.high].into_iter().flat_map(place_of)
}

fn digest_places(places: &[OverhangPlace]) -> String {
    let numbers = places
        .iter()
        .flat_map(|p| std::iter::once(p.area).chain(box_numbers(p.bounds)));
    Things::new(places.len()).with(numbers).done()
}

/// Everything that a part on the bed is measured for, in one short text for each measure
pub fn digest_print(s: &Solid, angle: OverhangAngle, layer: LayerHeight) -> String {
    let one = |x: f64| Things::new(1).with([x]).done();
    let reach = match s.overhang_reach(angle, Some(layer)) {
        None => "none".into(),
        Some(OverhangHold::Loose { at }) => {
            format!("loose{}", Things::new(0).with(place_of(at)).done())
        }
        Some(OverhangHold::Reaches { far, at }) => {
            Things::new(1).with([far]).with(place_of(at)).done()
        }
    };
    let starts = s.air_starts(angle, layer);
    let mut air = Things::new(starts.len());
    for a in &starts {
        air = air
            .with(box_numbers(a.bounds))
            .with([a.length, a.area, a.gap]);
        air.numbers.add(u64::from(a.growth == Growth::Free));
        air = air.with([a.overhang]);
    }
    let points = s.held_from_bed(angle);
    let mut held = Things::new(points.len());
    for p in &points {
        held.numbers.add(p.triangle.row() as u64);
        held = held.with(place_of(p.at));
    }
    [
        one(s.bed_contact()),
        one(s.overhang(angle)),
        one(s.overhang_above_itself(angle)),
        one(s.first_layer_area(layer)),
        reach,
        digest_places(&s.overhang_in_need(angle, Some(layer), LongestBridge::USUAL)),
        digest_places(&s.overhang_places(angle)),
        air.done(),
        held.done(),
    ]
    .join(" ")
}

/// A solid that stands on the bed, after a turn around x in degrees
fn on_bed(s: &Solid, turn: f64) -> Result<Solid, ShapeError> {
    let turned = if turn == 0.0 {
        s.clone()
    } else {
        s.moved(Affine::turn_x(turn))?
    };
    turned.moved(Affine::shift(v3(0.0, 0.0, -turned.bounds().low.z)))
}

/// How both solids of a case and their union would print, as they are and leaned over
///
/// With faces that hang from 40 degrees on and layers of 0.2 mm
pub fn digest_printing(family: Family, seed: u64) -> String {
    let (Ok(angle), Ok(layer)) = (OverhangAngle::new(40.0), LayerHeight::new(0.2)) else {
        return "unmeasured".into();
    };
    let Ok(c) = Case::build(family, seed) else {
        return "unbuilt".into();
    };
    let union = c.p.union(&c.q).ok();
    let mut out = String::new();
    for s in [Some(c.p), Some(c.q), union].into_iter().flatten() {
        for turn in [0.0, 35.0] {
            out.push_str(" | ");
            match on_bed(&s, turn) {
                Ok(s) => out.push_str(&digest_print(&s, angle, layer)),
                Err(_) => out.push_str("refused"),
            }
        }
    }
    out.trim_start().to_owned()
}
