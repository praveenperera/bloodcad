//! Lines that change with any bit of a gear

use feruscad_kernel::{
    Gear, GearDrive, GearError, GearGeometry, GearKind, GearMesh, GearSpec, GearWarning, ORIGIN,
    PartMove, PlanetaryGear, mesh_gears,
};

use super::drives::{RackCase, RackMade, StepCase, make_bevel, make_set, make_train, make_worm};
use super::{GearCase, Pair};
use crate::digest::{Hash, digest_of};

pub(in super::super) fn hash_of(numbers: impl IntoIterator<Item = f64>) -> u64 {
    let mut h = Hash::new();
    for x in numbers {
        h.add((x + 0.0).to_bits());
    }
    h.value()
}

fn geometry_text(g: &GearGeometry) -> String {
    let numbers = [
        g.pitch_radius(),
        g.base_radius(),
        g.tip_radius(),
        g.root_radius(),
        g.pressure_angle(),
        g.half_tooth_angle(),
        g.tip_pressure_angle(),
        g.flank_radius(),
        g.tooth_thickness(),
        g.undercut(),
    ];
    hash_of(numbers).to_string()
}

fn made_text(made: &Result<Gear, GearError>) -> String {
    match made {
        Ok(g) => digest_of(&g.solid),
        Err(_) => "refused".into(),
    }
}

/// The error as the reference prints it
fn refused(e: GearError) -> String {
    // the reference does not tell the size that would fit
    let name = match e {
        GearError::BoreTooLarge { .. } => "BoreTooLarge".into(),
        GearError::WallTooThin { .. } => "WallTooThin".into(),
        e => format!("{e:?}"),
    };
    format!("refused GearError.{name}")
}

pub(in super::super) fn digest_gear(seed: u64) -> String {
    let case = GearCase::new(seed);
    match GearGeometry::new(case.spec, case.kind()) {
        Ok(g) => format!("{} {}", geometry_text(&g), made_text(&case.make())),
        Err(e) => refused(e),
    }
}

pub(in super::super) fn moves_text(moves: &[PartMove]) -> String {
    let numbers = moves.iter().flat_map(|m| {
        let (at, way, ratio) = match *m {
            PartMove::Turn { around, ratio } => (around.through, around.direction, ratio),
            PartMove::Slide { along, ratio } => (ORIGIN, along, ratio),
        };
        let way = way.vector();
        [at.x, at.y, at.z, way.x, way.y, way.z, ratio]
    });
    hash_of(numbers).to_string()
}

fn mesh_text(m: &GearMesh) -> String {
    let numbers = [
        m.center_distance,
        m.working_angle,
        m.contact,
        m.tip_cut,
        m.foot_relief.unwrap_or(-1.0),
    ];
    let place = hash_of(m.place.numbers());
    format!("{} {place} {}", hash_of(numbers), moves_text(&[m.follow]))
}

pub(in super::super) fn digest_mesh(seed: u64) -> String {
    let p = Pair::new(seed);
    let external = |spec: GearSpec| GearGeometry::new(spec, GearKind::External);
    let first = match external(p.first) {
        Ok(g) => g,
        Err(e) => return refused(e),
    };
    let second = if p.is_ring {
        GearGeometry::new(p.second, GearKind::Internal)
    } else {
        external(p.second)
    };
    let second = match second {
        Ok(g) => g,
        Err(e) => return refused(e).replace("refused", "refused second"),
    };
    match mesh_gears(&first, &second, p.thickness) {
        Ok(m) => mesh_text(&m),
        Err(e) => refused(e),
    }
}

fn drive_text(d: &GearDrive) -> String {
    format!(
        "{} {} {} {} {}",
        digest_of(&d.first),
        digest_of(&d.second),
        hash_of(d.place.numbers()),
        moves_text(&[d.follow]),
        hash_of([d.tooth, d.contact])
    )
}

const REFUSED: &str = "refused";

pub(in super::super) fn digest_rack(seed: u64) -> String {
    match RackCase::new(seed).make() {
        RackMade::Refused(_) => REFUSED.into(),
        RackMade::Alone(rack) => format!("{} no gear", digest_of(&rack.solid)),
        RackMade::Apart(rack, e) => format!("{} GearError.{e:?}", digest_of(&rack.solid)),
        RackMade::Drive(d) => drive_text(&d),
    }
}

pub(in super::super) fn digest_bevel(seed: u64) -> String {
    let Ok(g) = make_bevel(seed) else {
        return REFUSED.into();
    };
    let numbers = g.cone_angles.into_iter().chain(g.apex);
    format!("{} {}", drive_text(&g.drive), hash_of(numbers))
}

pub(in super::super) fn digest_worm(seed: u64) -> String {
    let Ok(w) = make_worm(seed) else {
        return REFUSED.into();
    };
    let halves = match w.worm_halves() {
        Ok([a, b]) => format!("{} {}", digest_of(&a), digest_of(&b)),
        Err(_) => REFUSED.into(),
    };
    let numbers = [w.lead, w.lead_angle, w.reduction()];
    format!("{} {} {halves}", drive_text(&w.drive), hash_of(numbers))
}

fn train_text(t: &PlanetaryGear) -> String {
    let mut numbers = vec![
        t.sun_contact,
        t.ring_contact,
        t.layout.center_distance(),
        t.layout.working_angle(),
        t.layout.reduction(),
    ];
    for p in t.layout.planet_placements() {
        numbers.push(p.degrees);
        numbers.extend(p.placement.numbers());
    }
    numbers.extend(t.ring_placement.numbers());
    if let Some(s) = t.stress {
        numbers.extend(
            [s.sun, s.planet, s.ring]
                .map(|t| [t.bending, t.concentration])
                .concat(),
        );
    }
    for w in &t.warnings {
        numbers.extend(match *w {
            GearWarning::LowSunContact { ratio } => [1.0, ratio],
            GearWarning::LowRingContact { ratio } => [2.0, ratio],
            GearWarning::UndercutSun { shortfall } => [3.0, shortfall],
            GearWarning::UndercutPlanet { shortfall } => [4.0, shortfall],
            GearWarning::StressIgnoresShift => [5.0, 0.0],
            GearWarning::UnevenShift { by } => [6.0, by],
        });
    }
    format!(
        "{} {} {} {} {} {}",
        digest_of(&t.sun.solid),
        digest_of(&t.planet.solid),
        digest_of(&t.ring.solid),
        geometry_text(&t.planet.geometry),
        geometry_text(&t.ring.geometry),
        hash_of(numbers)
    )
}

pub(in super::super) fn digest_train(seed: u64) -> String {
    make_train(seed).map_or_else(|_| REFUSED.into(), |t| train_text(&t))
}

pub(in super::super) fn digest_set(seed: u64) -> String {
    let Ok(s) = make_set(seed) else {
        return REFUSED.into();
    };
    format!("{} {}", train_text(&s.train), hash_of([s.gap, s.play]))
}

pub(in super::super) fn digest_steps(seed: u64) -> String {
    let case = StepCase::new(seed);
    let Ok(g) = case.make() else {
        return REFUSED.into();
    };
    format!(
        "{} {} {} {}",
        digest_of(&g.crank),
        digest_of(&g.wheel),
        hash_of(g.place.numbers()),
        hash_of(case.turns.map(|t| g.wheel_turn(t)))
    )
}
