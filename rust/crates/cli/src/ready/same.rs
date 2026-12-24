//! Compares what a file gives to a slicer with what the slicer made of it

use std::collections::BTreeMap;

use bloodcad_check::{Body, Item, Point, Project, Settings};

use super::cover::Placed;

/// How far a corner may lie elsewhere, as both files round, in mm
const SLACK: f64 = 0.01;

/// Names that a slicer uses for its own books. The filament is compared by itself
const BOOKS: [&str; 6] = [
    "name",
    "matrix",
    "extruder",
    "thumbnail",
    "source_",
    "identify_id",
];

/// Every way in which a slicer's project differs from the file that it opened
pub fn differences(given: &Project, opened: &Project) -> Vec<String> {
    let mut out = Vec::new();
    if given.plates.len() != opened.plates.len() {
        let [own, wanted] = [opened, given].map(|own| own.plates.len());
        out.push(format!("it has {own} plates, expected {wanted}"));
    }
    if given.items.len() != opened.items.len() {
        let [own, wanted] = [opened, given].map(|own| names(own.items.iter()));
        out.push(format!("it has the parts {own}, expected {wanted}"));
        return out;
    }
    // both list the parts in the same order
    for (wanted, own) in given.items.iter().zip(&opened.items) {
        part_differences(wanted, own, &mut out);
    }
    for (number, (wanted, own)) in given.plates.iter().zip(&opened.plates).enumerate() {
        if wanted.items != own.items || own.missing > 0 || wanted.missing > 0 {
            let of = |project: &Project, items: &[usize]| {
                names(items.iter().filter_map(|&at| project.items.get(at)))
            };
            out.push(format!(
                "plate {} has {}, expected {}",
                number + 1,
                of(opened, &own.items),
                of(given, &wanted.items)
            ));
        }
    }
    out
}

fn names<'a>(items: impl Iterator<Item = &'a Item>) -> String {
    let names: Vec<&str> = items.map(|own| own.name.as_str()).collect();
    if names.is_empty() {
        "nothing".into()
    } else {
        names.join(", ")
    }
}

fn part_differences(wanted: &Item, own: &Item, out: &mut Vec<String>) {
    let name = &wanted.name;
    if own.name != *name {
        out.push(format!("{name} is named {}", own.name));
    }
    if wanted.bodies.len() != own.bodies.len() {
        let [has, wants] = [own, wanted].map(|own| own.bodies.len());
        out.push(format!("{name} has {has} bodies, expected {wants}"));
        return;
    }
    settings_lost(name, &wanted.settings, &own.settings, out);
    for (body, opened) in wanted.bodies.iter().zip(&own.bodies) {
        let is_alone = wanted.bodies.len() == 1;
        let label = if is_alone {
            name.clone()
        } else {
            format!("{name}, {}", body.name)
        };
        if !is_alone && opened.name != body.name {
            out.push(format!("{label} is named {}", opened.name));
        }
        // a slicer writes the first one for a part that names none
        let slots = [slot(own, opened), slot(wanted, body)];
        match slots {
            [Ok(has), Ok(wants)] if has != wants => {
                out.push(format!("{label} has filament {has}, expected {wants}"));
            }
            [Err(why), _] | [_, Err(why)] => out.push(format!("{label}: {why}")),
            _ => {}
        }
        settings_lost(&label, &body.settings, &opened.settings, out);
        let [here, there] = [opened, body].map(|own| own.mesh.bounds());
        let [has, wants] = [here.size(), there.size()];
        if !is_near(has, wants) {
            let (has, wants) = (place(has), place(wants));
            out.push(format!("{label} is {has} mm, expected {wants} mm"));
        } else if !is_near(here.low, there.low) {
            let (has, wants) = (place(here.low), place(there.low));
            out.push(format!("{label} starts at {has}, expected {wants}"));
        }
        if !is_same_paint(&body.painted, &opened.painted) {
            let [has, wants] = [opened, body].map(|own| paint_text(&own.painted));
            out.push(format!("{label} has {has} of paint, expected {wants}"));
        }
    }
}

/// Every setting that the file gives has to be there with its value
fn settings_lost(label: &str, wanted: &Settings, own: &Settings, out: &mut Vec<String>) {
    for (key, value) in wanted {
        if BOOKS.iter().any(|book| key.starts_with(book)) {
            continue;
        }
        let has = own.get(key);
        if has != Some(value) {
            let has = has.map_or("not set", String::as_str);
            out.push(format!("{label}: {key} is {has}, expected {value}"));
        }
    }
}

fn is_near(a: Point, b: Point) -> bool {
    [a.x - b.x, a.y - b.y, a.z - b.z]
        .iter()
        .all(|own| own.abs() < SLACK)
}

fn place(at: Point) -> String {
    let round = |own: f64| (own * 1e3).round() / 1e3;
    format!("{} x {} x {}", round(at.x), round(at.y), round(at.z))
}

type Paint = BTreeMap<String, f64>;

fn is_same_paint(a: &Paint, b: &Paint) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|((brush, area), (other, there))| {
            brush == other && (area - there).abs() <= 1e-3 * area.max(1.0)
        })
}

fn paint_text(own: &Paint) -> String {
    let all: Vec<String> = own
        .iter()
        .map(|(brush, area)| format!("{area:.2} mm² {brush}"))
        .collect();
    if all.is_empty() {
        "nothing".into()
    } else {
        all.join(", ")
    }
}

/// The filament of a body, or that of its part, or the first one
fn slot(item: &Item, body: &Body) -> Result<u32, String> {
    for own in [&body.settings, &item.settings] {
        let Some(text) = own.get("extruder") else {
            continue;
        };
        match text.parse() {
            // it follows its part
            Ok(0) => {}
            Ok(slot) => return Ok(slot),
            Err(_) => return Err(format!("{text:?} is no number of a filament")),
        }
    }
    Ok(1)
}

/// The filament of a triangle that is painted all over, by the text of its brush strokes
fn painted_slot(brush: &str) -> Option<u32> {
    let digit = |text: &str| {
        u32::from_str_radix(text, 16)
            .ok()
            .filter(|_| text.len() == 1)
    };
    if let Some(own) = brush.strip_suffix("FC") {
        return Some(digit(own)? + 18);
    }
    if let Some(own) = brush.strip_suffix('C').filter(|own| !own.is_empty()) {
        return Some(digit(own)? + 3);
    }
    match digit(brush)? {
        4 => Some(1),
        8 => Some(2),
        _ => None,
    }
}

/// The parts of a plate where they stand on its bed
pub fn placed(project: &Project, plate: usize, bed: [f64; 2]) -> Result<Vec<Part>, String> {
    let own = project
        .plates
        .get(plate)
        .ok_or_else(|| format!("the file has no plate {}", plate + 1))?;
    // the app shows the plates in rows, each a fifth of the bed from the next
    let count = project.plates.len();
    let columns = (1..=count).find(|own| own * own >= count).unwrap_or(1);
    let shift = Point::new(
        -1.2 * bed[0] * (plate % columns) as f64,
        1.2 * bed[1] * (plate / columns) as f64,
        0.0,
    );
    let items = own.items.iter().filter_map(|&at| project.items.get(at));
    let parts = items.map(|item| {
        let bodies = item.bodies.iter().map(|body| {
            let name = if item.bodies.len() == 1 {
                item.name.clone()
            } else {
                format!("{}, {}", item.name, body.name)
            };
            let paint = body.painted.keys().map(|brush| {
                painted_slot(brush).ok_or_else(|| {
                    format!("{name} has the paint {brush}, which this does not read")
                })
            });
            Ok(Placed {
                slot: slot(item, body)?,
                paint: paint.collect::<Result<_, String>>()?,
                triangles: body.mesh.shifted(shift).faces().collect(),
                name,
            })
        });
        let setting = |key: &str| item.settings.get(key).map(String::as_str);
        Ok(Part {
            name: item.name.clone(),
            decides_supports: setting("enable_support").is_some(),
            has_raft: setting("raft_layers").is_some_and(|own| own != "0"),
            bodies: bodies.collect::<Result<_, String>>()?,
        })
    });
    parts.collect()
}

/// A part on a plate
pub struct Part {
    pub name: String,
    /// The model says whether it gets supports, so nobody has to guess
    pub decides_supports: bool,
    pub has_raft: bool,
    pub bodies: Vec<Placed>,
}

#[cfg(test)]
mod tests {
    use super::painted_slot;

    #[test]
    fn a_brush_of_every_filament_is_read_and_a_divided_one_is_not() {
        for (brush, slot) in [
            ("4", 1),
            ("8", 2),
            ("0C", 3),
            ("EC", 17),
            ("0FC", 18),
            ("EFC", 32),
        ] {
            assert_eq!(painted_slot(brush), Some(slot), "{brush}");
        }
        for brush in ["", "0", "C", "FC", "1", "483C", "+C"] {
            assert_eq!(painted_slot(brush), None, "{brush}");
        }
    }
}
