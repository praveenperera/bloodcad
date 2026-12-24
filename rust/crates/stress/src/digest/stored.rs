//! What the triangles of a part show after a file has held them

use bloodcad_kernel::{Affine, FaceNumber, Id, ShapeError, Solid, Sureness};

use super::Hash;
use super::features::digest_solid as digest_found;
use super::parts::digest_solid as digest_topology;
use crate::cases::{Case, Family};
use crate::machined::{Machined, MachinedPart};
use crate::stored::Digits;

/// The triangles of a part as a file holds them. Each fourth seed turns the part first
fn stored(s: &Solid, seed: u64) -> Result<Solid, ShapeError> {
    let digits = match seed % 4 {
        2 => Digits::Decimal(4),
        3 => Digits::Decimal(3),
        _ => Digits::Binary,
    };
    if seed % 4 == 1 {
        let turn = Affine::turn_x(13.0).then(Affine::turn_y(5.0));
        digits.of(&s.moved(turn)?)
    } else {
        digits.of(s)
    }
}

/// The surfaces that a search finds, the solid that has them on record, and the faces and features
/// of the triangles alone
fn digest_shown(s: &Solid, seed: u64) -> Result<String, ShapeError> {
    let read = stored(s, seed)?;
    let within = (seed % 8 >= 4).then_some(0.002);
    let found = read.find_surfaces(within)?;
    let mut h = Hash::new();
    let mut kinds = Vec::new();
    for f in &found {
        let is_sure = f.sureness == Sureness::Sure;
        let kind = h.surface(f.surface);
        let sure = if is_sure { "s" } else { "l" };
        kinds.push(format!("{kind}{sure}{}", f.facets));
        h.add(is_sure.into());
        h.number(f.off);
        h.number(f.sag);
        h.add(f.facets as u64);
        h.number(f.around);
        h.number(f.across);
        for t in &f.triangles {
            h.add(t.row() as u64);
        }
    }
    let known = read.with_surfaces_found(within)?;
    let mut v = Hash::new();
    for i in 0..known.face_count() {
        v.surface(known.surface(FaceNumber::new(i)).expect("a face number"));
    }
    for f in known.face_numbers() {
        v.add(f.index() as u64);
    }
    Ok(format!(
        "{} {} {} {} {} {}",
        read.triangle_count(),
        h.done("s", found.len()),
        kinds.join(" "),
        v.done("k", known.face_count()),
        digest_topology(&read, seed),
        digest_found(&read),
    ))
}

fn shown_or_error(s: &Solid, seed: u64) -> String {
    digest_shown(s, seed).unwrap_or_else(|e| format!("ShapeError.{:?}", e.kind))
}

/// Both solids of a case, their union and their cut, out of a file
pub fn digest_stored(family: Family, seed: u64) -> String {
    let Ok(Case { p, q, .. }) = Case::build(family, seed) else {
        return "unbuilt".into();
    };
    let mut out = vec![
        format!("p {}", shown_or_error(&p, seed)),
        format!("q {}", shown_or_error(&q, seed)),
    ];
    for (n, made) in [("union", p.union(&q)), ("cut", p.cut(&q))] {
        out.push(match made {
            Ok(s) => format!("{n} {}", shown_or_error(&s, seed)),
            Err(e) => format!("{n} ShapeError.{:?}", e.kind),
        });
    }
    out.join(" # ")
}

/// A part as a workshop makes them, out of a file
pub fn digest_files(family: Machined, seed: u64) -> String {
    match MachinedPart::build(family, seed) {
        Ok(made) => shown_or_error(&made.solid, seed),
        Err(e) => format!("ShapeError.{:?}", e.kind),
    }
}
