//! One short text for each result, to compare two engines bit for bit

use std::fmt::Write as _;

use bloodcad_kernel::{Id, Solid};

use crate::answer::Answer;
use crate::arrays::{Array, Plan};
use crate::cases::{Case, Family};
use crate::chains::{CHAIN, Chain, Lined};

/// A number for a solid that changes with any bit of its points, corners and face numbers
pub fn digest_of(s: &Solid) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut add = |word: u64| {
        h = (h ^ word).wrapping_mul(0x100_0000_01b3);
        h ^= h >> 29;
    };
    for n in [s.points().len(), s.triangle_count(), s.face_count()] {
        add(n as u64);
    }
    for p in s.points() {
        // both zeros are the same place
        for x in [p.x, p.y, p.z] {
            add((x + 0.0).to_bits());
        }
    }
    for c in s.corners() {
        add(c.row() as u64);
    }
    for f in s.face_numbers() {
        add(f.index() as u64);
    }
    format!("{}:{h}", s.triangle_count())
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
        let made = Answer::from(part.combine(tool, op, bloodcad_kernel::Look::Changed));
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
