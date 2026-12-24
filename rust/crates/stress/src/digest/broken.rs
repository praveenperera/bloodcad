//! What a repair does to damaged triangles

use bloodcad_kernel::{Mesh, MeshFaults, RepairErrorKind, RepairReport, ShapeErrorKind};

use super::{Hash, digest_of};
use crate::broken::{BrokenPart, Damage};

impl Hash {
    fn count(&mut self, n: usize) {
        self.add(n as u64);
    }

    fn report(&mut self, r: &RepairReport) {
        self.count(r.welded);
        self.number(r.farthest_move);
        for n in [r.collapsed, r.copies, r.split_edges, r.flipped] {
            self.count(n);
        }
        if let Some(cut) = r.cut {
            self.number(cut.area);
            self.count(cut.open_holes);
        }
        for h in &r.holes {
            self.place(h.center);
            for x in [h.width, h.area, h.volume_doubt] {
                self.number(x);
            }
        }
        for p in &r.dropped {
            self.place(p.center);
            self.number(p.volume);
            self.count(p.triangles);
        }
        self.count(r.joined);
        self.add(r.was_closed.into());
        for x in [
            r.volume_before,
            r.volume_after,
            r.volume_doubt,
            r.area_before,
            r.area_after,
        ] {
            self.number(x);
        }
    }
}

/// The word that Blood has for the reason
fn reason(kind: RepairErrorKind) -> String {
    match kind {
        RepairErrorKind::HoleTooWide { .. } | RepairErrorKind::HoleTooRagged { .. } => {
            "HoleTooLarge".into()
        }
        RepairErrorKind::UncertainVolume { .. } => "UncertainVolume".into(),
        RepairErrorKind::Shape(ShapeErrorKind::Nothing) => "Nothing".into(),
        RepairErrorKind::Shape(_) => "CrossesItself".into(),
        other => format!("{other:?}"),
    }
}

fn digest_faults(m: &Mesh) -> String {
    let MeshFaults {
        open_edges,
        crowded_edges,
        turned_edges,
        collapsed,
    } = m.faults();
    format!("{open_edges} {crowded_edges} {turned_edges} {collapsed}")
}

/// The faults of a damaged part, its repaired solid and the report
pub fn digest_broken(damage: Damage, seed: u64) -> String {
    let part = match BrokenPart::build(damage, seed) {
        Ok(part) => part,
        Err(e) => return format!("unbuilt ShapeError.{:?}", e.kind),
    };
    let faults = digest_faults(&part.mesh);
    match part.mesh.repair(&part.options) {
        Ok(made) => {
            let mut h = Hash::new();
            h.report(&made.report);
            let counts = made.report.holes.len() + made.report.dropped.len();
            format!(
                "{faults} {} {}",
                digest_of(&made.solid),
                h.done("r", counts)
            )
        }
        Err(e) => format!("{faults} InspectError.{}", reason(e.kind)),
    }
}
