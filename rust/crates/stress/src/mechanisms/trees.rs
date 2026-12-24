//! Boxes in a tree of places, and the planes and axes of a plate with a bore

use bloodcad_kernel::{
    Affine, Assembly, BoxPosition, ChosenEdges, ChosenFaces, MateGeometry, Meeting, ORIGIN,
    Placement, RoundOptions, Side, Solid, Tolerance, Triangle, V3, block, cylinder, v3,
};

use super::MechanismVerdict;
use super::boxes::{AXES, Placed};
use crate::dice::Dice;
use crate::digest::{Hash, digest_of};

const NAMES: [&str; 7] = ["all", "a", "b", "c", "d", "e", "f"];

/// How far a point may be from where its places put it, in mm
const EXACT: f64 = 1e-9;

/// A box in the tree, the node that it hangs on, and its places there and on the bed
struct Node {
    size: V3,
    parent: usize,
    at: Affine,
    bed: Affine,
}

/// Three to six boxes, some of them flush, hidden in each other or far away
fn nodes(seed: u64) -> Vec<Node> {
    let mut d = Dice::new(seed);
    let count = 2 + d.row(5);
    (1..=count)
        .map(|own| {
            let size = [(); 3].map(|()| d.between(0.5, 12.0));
            let parent = d.row(own);
            let (turned, by, bed) = (d.place(12.0), d.shift(12.0), d.place(90.0));
            Node {
                size: v3(size[0], size[1], size[2]),
                parent,
                at: if d.one_in(3) {
                    Affine::shift(by)
                } else {
                    turned
                },
                bed,
            }
        })
        .collect()
}

fn tree_below(nodes: &[Node], own: usize) -> Assembly {
    let start = Assembly::new(NAMES[own]).expect("a good name");
    let start = match own.checked_sub(1) {
        None => start,
        Some(row) => {
            let n = &nodes[row];
            let solid = block(n.size, BoxPosition::Corner(ORIGIN)).expect("a box has a size");
            let [at, bed] =
                [n.at, n.bed].map(|m| Placement::try_from(m).expect("a turn and a move"));
            start
                .with_shape(solid)
                .with_placement(at)
                .with_print_placement(bed)
        }
    };
    let own_children = (1..=nodes.len()).filter(|&k| nodes[k - 1].parent == own);
    own_children.fold(start, |tree, k| {
        tree.with_child(tree_below(nodes, k))
            .expect("every name is new")
    })
}

/// The place of a box in the finished object
fn world(nodes: &[Node], own: usize) -> Affine {
    match own.checked_sub(1) {
        None => Affine::IDENTITY,
        Some(row) => nodes[row].at.then(world(nodes, nodes[row].parent)),
    }
}

pub(super) fn digest_tree(seed: u64) -> String {
    let tree = tree_below(&nodes(seed), 0);
    let mut out = Vec::new();
    for p in tree.placed_parts().expect("all places are near") {
        out.push(format!("{} {}", p.name, digest_of(&p.solid)));
    }
    let mut h = Hash::new();
    for p in tree.print_parts().expect("all places are near") {
        out.push(digest_of(&p.mesh));
        for x in p.on_plate.numbers().iter().chain(&p.in_assembly.numbers()) {
            h.add((x + 0.0).to_bits());
        }
    }
    out.push(h.value().to_string());
    for f in tree.part_fits(1.0).expect("a good reach") {
        let how = match f.meeting {
            Meeting::Overlaps { volume } => format!("in {}", volume.to_bits()),
            Meeting::Apart { gap } => format!("off {}", gap.to_bits()),
            Meeting::Unclear => "at".into(),
        };
        out.push(format!("{} {} {how}", f.first, f.second));
    }
    out.join(" ")
}

pub(super) fn judge_tree(seed: u64) -> MechanismVerdict {
    let nodes = nodes(seed);
    let tree = tree_below(&nodes, 0);
    let mut v = MechanismVerdict::default();
    let placed = |name: &str| {
        let own = NAMES.iter().position(|n| *n == name).expect("a known name");
        Placed {
            size: nodes[own - 1].size,
            at: world(&nodes, own),
        }
    };
    let corners = |b: &Placed| -> Vec<V3> {
        let corner = |k: usize| {
            let [x, y, z] = [0, 1, 2].map(|i| f64::from(u8::from(k >> i & 1 == 1)));
            b.at.point(v3(x * b.size.x, y * b.size.y, z * b.size.z))
        };
        (0..8).map(corner).collect()
    };
    let is_at = |s: &Solid, want: &[V3]| {
        let has = |p: &V3| s.points().iter().any(|q| (*q - *p).len() <= EXACT);
        s.points().len() == want.len() && want.iter().all(has)
    };
    let parts = tree.placed_parts().expect("all places are near");
    v.check(parts.len() == nodes.len(), || "a part is missing".into());
    for p in &parts {
        let want = corners(&placed(&p.name));
        v.check(is_at(&p.solid, &want), || {
            format!("{} is elsewhere", p.name)
        });
    }
    for p in tree.print_parts().expect("all places are near") {
        let low = p.mesh.bounds().low.z;
        v.check(low == 0.0, || format!("{} prints from {low}", p.name));
        let there = p.mesh.moved(p.in_assembly.map()).expect("places are near");
        let want = corners(&placed(&p.name));
        v.check(is_at(&there, &want), || {
            format!("{} comes back wrong", p.name)
        });
    }
    let fits = tree.part_fits(1.0).expect("a good reach");
    for (i, a) in parts.iter().enumerate() {
        for b in &parts[i + 1..] {
            let room = placed(&a.name).room_to(&placed(&b.name));
            let names = format!("{} and {}", a.name, b.name);
            let found = fits
                .iter()
                .find(|f| f.first == a.name && f.second == b.name)
                .map(|f| f.meeting);
            let holds = match found {
                // their boxes along the axes are farther apart than the reach
                None => room > 0.0,
                Some(Meeting::Apart { gap }) => room > 0.0 && gap >= room - EXACT,
                Some(Meeting::Overlaps { volume }) => room < 0.0 && volume > 0.0,
                Some(Meeting::Unclear) => room.abs() < 1e-4,
            };
            v.check(holds, || {
                format!("{names}: {found:?} with a room of {room}")
            });
        }
    }
    v
}

/// A plate with a bore through it, before and after a move
struct Bored {
    flat: Solid,
    moved: Solid,
    lean: Affine,
    size: V3,
    at: V3,
    radius: f64,
}

impl Bored {
    fn new(seed: u64) -> Self {
        let mut d = Dice::new(seed);
        let radius = d.tiny(-0.5, 1.5);
        let [x, y, z] = [(); 3].map(|()| radius * d.between(0.5, 6.0));
        let size = v3(2.0 * radius + x, 2.0 * radius + y, z);
        let at = v3(
            radius + x * d.between(0.1, 0.9),
            radius + y * d.between(0.1, 0.9),
            -radius,
        );
        let options = RoundOptions {
            at,
            tolerance: Tolerance::new((radius / 100.0).max(0.001), 25.0).expect("in range"),
            ..RoundOptions::default()
        };
        let lean = d.place(100.0);
        let flat = block(size, BoxPosition::Corner(ORIGIN))
            .and_then(|s| s.cut(&cylinder(radius, z + 2.0 * radius, options)?))
            .expect("the bore goes through the plate");
        Self {
            moved: flat.moved(lean).expect("the plate stays near"),
            flat,
            lean,
            size,
            at,
            radius,
        }
    }

    /// How far a point of the upright plate is from the axis of the bore
    fn off_axis(&self, p: V3) -> f64 {
        bloodcad_kernel::trig::hypot(p.x - self.at.x, p.y - self.at.y)
    }

    fn faces(&self, is_on: impl Fn(V3) -> bool) -> ChosenFaces {
        let on = |t: &Triangle| self.flat.triangle(*t).into_iter().all(&is_on);
        let all: Vec<Triangle> = self.flat.triangles().filter(on).collect();
        self.moved.choose_faces(&all).expect("the face is there")
    }

    fn edges(&self, is_on: impl Fn(V3) -> bool) -> ChosenEdges {
        let s = &self.flat;
        let at = |h: Side| s.points()[s.corners()[h]];
        let on = |h: &Side| is_on(at(*h)) && is_on(at(h.after()));
        let all: Vec<Side> = s.corners().ids().filter(on).collect();
        self.moved.choose_edges(&all).expect("the edge is there")
    }

    /// The top, the wall of the bore, its lower rim and an upper edge
    fn found(&self) -> [Result<MateGeometry, String>; 4] {
        let on_wall = |p: V3| (self.off_axis(p) - self.radius).abs() < 1e-3 * self.radius;
        let is = |a: f64, b: f64| (a - b).abs() < 1e-6;
        let [x, z] = [self.size.x, self.size.z];
        [
            self.moved.mate_faces(&self.faces(|p| is(p.z, z))),
            self.moved.mate_faces(&self.faces(on_wall)),
            self.moved
                .mate_edges(&self.edges(|p| is(p.z, 0.0) && on_wall(p))),
            self.moved
                .mate_edges(&self.edges(|p| is(p.z, z) && is(p.x, x))),
        ]
        .map(|made| made.map_err(|e| format!("{e:?}")))
    }
}

pub(super) fn digest_axes(seed: u64) -> String {
    let part = Bored::new(seed);
    let mut out = vec![digest_of(&part.moved)];
    for made in part.found() {
        let mut h = Hash::new();
        let mut put = |v: V3| {
            for x in [v.x, v.y, v.z] {
                h.add((x + 0.0).to_bits());
            }
        };
        match made {
            Ok(MateGeometry::Flat(p)) => {
                put(p.origin());
                put(p.normal().vector());
            }
            Ok(MateGeometry::Line(a)) => {
                put(a.through);
                put(a.direction.vector());
            }
            Ok(MateGeometry::Point(p)) => put(p),
            Err(e) => {
                out.push(e);
                continue;
            }
        }
        out.push(h.value().to_string());
    }
    out.join(" ")
}

pub(super) fn judge_axes(seed: u64) -> MechanismVerdict {
    let part = Bored::new(seed);
    let mut v = MechanismVerdict::default();
    let [top, wall, rim, edge] = part.found();
    let up = part.lean.vector(AXES[2]);
    let (x, y, z) = (part.size.x, part.size.y, part.size.z);
    let (ax, ay) = (part.at.x, part.at.y);
    // an axis can point either way, and its place is the middle of its length
    let mut line = |what: &str, made: &Result<MateGeometry, String>, at: V3, along: V3| {
        let holds = match made {
            Ok(MateGeometry::Line(a)) => {
                (a.through - part.lean.point(at)).len() < 1e-4
                    && a.direction.vector().cross(along).len() < 1e-4
            }
            _ => false,
        };
        v.check(holds, || format!("{what} gives {made:?}"));
    };
    line("the bore", &wall, v3(ax, ay, z / 2.0), up);
    line("the rim", &rim, v3(ax, ay, 0.0), up);
    let across = part.lean.vector(AXES[1]);
    line("the edge", &edge, v3(x, y / 2.0, z), across);
    let is_flat = matches!(&top, Ok(MateGeometry::Flat(p))
        if (p.normal().vector() - up).len() < EXACT
            && (p.origin() - part.lean.point(v3(ax, ay, z))).dot(up).abs() < EXACT);
    v.check(is_flat, || format!("the top gives {top:?}"));
    v
}
