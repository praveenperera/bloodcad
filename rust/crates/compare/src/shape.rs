//! Two bodies: whether they are sound, what they hold, their sizes, and how far their surfaces are apart

use bloodcad_check::{Bounds, Mesh, Point, Report, Verdict};

use crate::asked::{Asked, Limit, Sameness};
use crate::finding::{Apart, Finding, Held, Unit, Value, What};

/// Compares two bodies. `shift` is taken off the second one first, when it is known to lie somewhere else
pub(crate) fn compare(
    first: &Mesh,
    second: &Mesh,
    shift: Option<Point>,
    asked: &Asked,
) -> Vec<Finding> {
    let moved = shift.map(|by| second.shifted(by * -1.0));
    let second = moved.as_ref().unwrap_or(second);
    let is_same = first.count() == second.count() && first.faces().eq(second.faces());
    let (a, b) = if is_same {
        let report = first.report();
        (report.clone(), report)
    } else {
        rayon::join(|| first.report(), || second.report())
    };
    let mut out = vec![sound(&a, &b), triangles(&a, &b, is_same)];
    out.extend(counts(&a, &b));
    out.extend(surfaces(first, second, is_same, asked));
    out.push(bounds(What::Bounds, a.bounds, b.bounds, asked.bounds));
    let sums = Some([Value::Number(a.sum), Value::Number(b.sum)]);
    out.push(match open(&a, &b) {
        Some(why) => Finding::undecided(What::Volume, sums, why, asked.volume),
        None => share(What::Volume, a.sum, b.sum, asked.volume),
    });
    out.push(share(What::Area, first.area(), second.area(), asked.area));
    out
}

/// Two numbers whose difference counts as a share of the first one
pub(crate) fn share(what: What, first: f64, second: f64, limit: Limit) -> Finding {
    let by = if first == second {
        0.0
    } else {
        100.0 * ((second - first) / first).abs()
    };
    let apart = Apart {
        by,
        unit: Unit::Percent,
        at: None,
        places: None,
    };
    Finding::near(
        what,
        Some([Value::Number(first), Value::Number(second)]),
        apart,
        limit,
    )
}

/// Two boxes, and the largest move of one of their sides
pub(crate) fn bounds(what: What, first: Bounds, second: Bounds, limit: Limit) -> Finding {
    let (low, high) = (second.low - first.low, second.high - first.high);
    let by = [low.x, low.y, low.z, high.x, high.y, high.z]
        .iter()
        .fold(0.0_f64, |most, d| most.max(d.abs()));
    let apart = Apart {
        by,
        unit: Unit::Millimeters,
        at: None,
        places: None,
    };
    let of = |b: Bounds| Value::Box([b.low, b.high]);
    Finding::near(what, Some([of(first), of(second)]), apart, limit)
}

/// Both have to be sound. When neither is, they do not agree about anything that can be made
fn sound(a: &Report, b: &Report) -> Finding {
    let told = |r: &Report| match r.verdict() {
        Verdict::Clean(_) => "sound".to_owned(),
        Verdict::Faulty(all) => {
            let all: Vec<String> = all.iter().map(ToString::to_string).collect();
            all.join(", ")
        }
        Verdict::NotChecked(why) => format!("not checked, as {why}"),
    };
    let finding = Finding::same(
        What::Sound,
        Value::Text(told(a)),
        Value::Text(told(b)),
        Sameness::Same,
    );
    match (a.is_clean(), b.is_clean()) {
        (true, true) => finding,
        // the same fault on both sides is the same text, and still no part that can be made
        _ => Finding {
            held: Held::Fails,
            ..finding
        },
    }
}

fn triangles(a: &Report, b: &Report, is_same: bool) -> Finding {
    let finding = Finding::told(
        What::Triangles,
        Value::Count(a.triangles as u64),
        Value::Count(b.triangles as u64),
    );
    if is_same {
        finding.with_key("the same ones")
    } else {
        finding
    }
}

/// Why the volume and the number of solids say nothing
fn open(a: &Report, b: &Report) -> Option<String> {
    match (a.edges.has_passed(), b.edges.has_passed()) {
        (true, true) => None,
        (false, true) => Some("the first surface is open".to_owned()),
        (true, false) => Some("the second surface is open".to_owned()),
        (false, false) => Some("both surfaces are open".to_owned()),
    }
}

/// Numbers without a tolerance. A part with one hole less is another part, whatever its volume is
fn counts(a: &Report, b: &Report) -> [Finding; 3] {
    // each closed surface has two of points - edges + triangles, and two less for each tunnel
    let tunnels = |r: &Report| (2 * (r.pieces + r.hollows) as i64 - r.euler) / 2;
    let why = open(a, b);
    let finding = |what, first: i64, second: i64| {
        let value = |n: i64| u64::try_from(n).map_or(Value::Number(n as f64), Value::Count);
        match &why {
            Some(why) => Finding::undecided(
                what,
                Some([value(first), value(second)]),
                why.clone(),
                Limit::Most(0.0),
            ),
            None => Finding::same(what, value(first), value(second), Sameness::Same),
        }
    };
    [
        finding(What::Solids, a.pieces as i64, b.pieces as i64),
        finding(What::Hollows, a.hollows as i64, b.hollows as i64),
        finding(What::Tunnels, tunnels(a), tunnels(b)),
    ]
}

/// The distance in both directions, as a hole that is missing shows in one of them only
fn surfaces(first: &Mesh, second: &Mesh, is_same: bool, asked: &Asked) -> [Finding; 2] {
    let finding = |what, of: &Mesh, to: &Mesh| {
        let apart = |by, at, places| Apart {
            by,
            unit: Unit::Millimeters,
            at,
            places,
        };
        if is_same {
            return Finding::near(what, None, apart(0.0, None, None), asked.surface);
        }
        match of.deviation(to, asked.spacing.mm()) {
            Ok(far) => {
                let apart = apart(far.largest, Some(far.at), Some(far.samples));
                Finding::near(what, None, apart, asked.surface)
            }
            Err(why) => Finding::undecided(what, None, why.to_string(), asked.surface),
        }
    };
    [
        finding(What::SurfaceThere, first, second),
        finding(What::SurfaceBack, second, first),
    ]
}
