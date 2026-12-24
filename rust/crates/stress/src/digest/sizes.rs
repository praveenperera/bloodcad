//! What a solid weighs in at, and the outlines of its faces

use bloodcad_kernel::{Direction, Loop, SkinErrorKind, Solid, V2};

use super::Hash;
use super::parts::error;
use crate::cases::{Case, Family};

/// The same places as different kinds of errors, by the names that both engines know
fn skin_error(kind: SkinErrorKind) -> String {
    match kind {
        SkinErrorKind::OffSurface | SkinErrorKind::OnEdge => "NoFace".into(),
        SkinErrorKind::Shape(_) => "Shape".into(),
        other => format!("{other:?}"),
    }
}

impl Hash {
    fn line(&mut self, l: &Loop) {
        for c in l.curves() {
            let V2 { x, y } = c.from_point();
            self.number(x);
            self.number(y);
        }
    }
}

fn digest_mass(s: &Solid) -> Vec<String> {
    let mut volume = Hash::new();
    let p = s.volume_props();
    volume.number(p.volume);
    volume.place(p.center);
    let i = p.inertia;
    for x in [i.xx, i.yy, i.zz, i.xy, i.xz, i.yz] {
        volume.number(x);
    }
    let mut skin = Hash::new();
    let p = s.surface_props();
    skin.number(p.area);
    skin.place(p.center);
    let mut main = Hash::new();
    let b = s.main_box();
    main.place(b.center);
    for (axis, size) in b.axes.into_iter().zip(b.size) {
        main.place(axis.vector());
        main.number(size);
    }
    vec![
        volume.done("volume", 0),
        skin.done("skin", 0),
        main.done("box", 0),
    ]
}

/// The outline of each face around the middle of its first triangle, with two directions as up
fn digest_outlines(s: &Solid) -> Vec<String> {
    let t = match s.topology() {
        Ok(t) => t,
        Err(e) => return vec![error(e.kind)],
    };
    let mut wires = Hash::new();
    let edges = match t.linear_props() {
        Ok(p) => {
            wires.number(p.length);
            wires.place(p.center);
            wires.done("wires", 0)
        }
        Err(e) => error(e.kind),
    };
    let mut out = vec![edges];
    for f in t.faces() {
        let [a, b, c] = s.triangle(f.triangles()[0]);
        let at = (a + b + c) * (1.0 / 3.0);
        for up in [Direction::Z, Direction::X] {
            out.push(match s.face_outline_at(at, up) {
                Ok(o) => {
                    let mut h = Hash::new();
                    h.line(o.outline());
                    h.done("", o.outline().curves().len())
                }
                Err(e) => skin_error(e.kind),
            });
        }
    }
    out
}

fn digest_solid(s: &Solid) -> String {
    let mut out = digest_mass(s);
    out.extend(digest_outlines(s));
    out.join(" ")
}

/// Weight, balance and outlines of both solids of a case, and of what the Booleans make of them
pub fn digest_sizes(family: Family, seed: u64) -> String {
    let Ok(Case { p, q, .. }) = Case::build(family, seed) else {
        return "unbuilt".into();
    };
    let mut out = vec![
        format!("p {}", digest_solid(&p)),
        format!("q {}", digest_solid(&q)),
    ];
    for (n, made) in [
        ("union", p.union(&q)),
        ("cut", p.cut(&q)),
        ("intersect", p.intersect(&q)),
    ] {
        out.push(match made {
            Ok(s) => format!("{n} {}", digest_solid(&s)),
            Err(e) => format!("{n} ShapeError.{:?}", e.kind),
        });
    }
    out.join(&format!("\n{} {seed} ", family.name()))
}
