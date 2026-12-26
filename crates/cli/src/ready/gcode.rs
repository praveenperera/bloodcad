//! Where a slicer puts plastic, read from its G-code

use std::collections::BTreeMap;

/// A straight line of plastic
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    pub from: [f64; 2],
    pub to: [f64; 2],
    pub width: f64,
    pub height: f64,
    /// One over air can be thicker than its layer
    pub is_over_air: bool,
    /// The number of its filament, from 1
    pub slot: u32,
}

/// A layer of one object. Others on the plate can have layers of another height, or at other heights
#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    pub top: f64,
    pub height: f64,
    pub lines: Vec<Line>,
}

/// What a plate has of one object
#[derive(Clone, Debug, PartialEq)]
pub struct Printed {
    pub name: String,
    pub layers: Vec<Layer>,
}

/// Lines over air
const OVER_AIR: [&str; 3] = ["Bridge", "Internal Bridge", "Overhang wall"];

/// The height of a layer whose lines and settings do not tell it, in mm
const USUAL_HEIGHT: f64 = 0.2;

/// Whether lines are no part of a body. Ironing goes over a layer that is there, with much thinner lines
fn is_beside_the_body(feature: &str) -> bool {
    ["Support", "Brim", "Ironing"]
        .iter()
        .any(|own| feature.starts_with(own))
        || feature == "Custom"
}

/// The lines of an object by the height of their layer, in millionths of a mm
type Tops = BTreeMap<i64, (f64, Vec<Line>)>;

/// Reads the layers of every object on a plate, by its number there from 0
///
/// OrcaSlicer writes the object, width and height of the lines as comments. Supports are no part of a body, and layers that only
/// have those are left out. What this does not know how to read is an error, since plastic would be missing without a word
pub fn read_objects(gcode: &str) -> Result<BTreeMap<usize, Printed>, String> {
    let mut objects: BTreeMap<usize, (String, Tops)> = BTreeMap::new();
    let mut now: Option<usize> = None;
    let [mut x, mut y, mut e] = [0.0, 0.0, 0.0];
    let [mut top, mut width, mut height] = [0.0, 0.0, 0.0];
    let mut slot = 1;
    let mut feature = "";
    let mut usual = USUAL_HEIGHT;
    for line in gcode.lines() {
        if let Some(comment) = line.strip_prefix(';') {
            let number = |text: &str| plain_number(text).ok_or_else(|| unreadable(line));
            if let Some(value) = comment.strip_prefix("Z:") {
                top = number(value)?;
            } else if let Some(value) = comment.strip_prefix("WIDTH:") {
                width = number(value)?;
            } else if let Some(value) = comment.strip_prefix("HEIGHT:") {
                height = number(value)?;
            } else if let Some(value) = comment.strip_prefix("TYPE:") {
                feature = value;
            } else if let Some(value) = comment.strip_prefix(" layer_height = ") {
                usual = number(value)?;
            } else if comment.starts_with(" stop printing object ") {
                now = None;
            } else if let Some(own) = comment.strip_prefix(" printing object ") {
                let (name, number) = own
                    .rsplit_once(" copy ")
                    .and_then(|(own, _)| own.rsplit_once(" id:"))
                    .ok_or_else(|| unreadable(line))?;
                let number: usize = number.parse().map_err(|_| unreadable(line))?;
                let known = objects
                    .entry(number)
                    .or_insert_with(|| (name.into(), Tops::new()));
                if known.0 != name {
                    return Err(format!(
                        "the G-code calls object {number} {} and {name}",
                        known.0
                    ));
                }
                now = Some(number);
            }
            continue;
        }
        let code = line.split(';').next().unwrap_or_default();
        let mut words = code.split_ascii_whitespace();
        let Some(command) = words.next() else {
            continue;
        };
        if let Some(tool) = command.strip_prefix('T') {
            // larger ones are commands of some printers, and no filament
            if let Ok(tool @ 0..1000) = tool.parse::<u32>() {
                slot = tool + 1;
            }
            continue;
        }
        match command {
            "G0" | "G1" | "G92" => {}
            "G2" | "G3" => return Err("the G-code has arcs, which this does not read".into()),
            "M83" | "G91" => {
                return Err("the G-code counts from line to line, which this does not read".into());
            }
            _ => continue,
        }
        let [mut to_x, mut to_y, mut to_e] = [x, y, e];
        for word in words {
            let place = match word.as_bytes()[0] {
                b'X' => &mut to_x,
                b'Y' => &mut to_y,
                b'E' => &mut to_e,
                _ => continue,
            };
            // these words are of one letter, so the rest begins behind it
            *place = plain_number(&word[1..]).ok_or_else(|| unreadable(line))?;
        }
        if command == "G92" {
            e = to_e;
            continue;
        }
        if let Some(number) = now
            && to_e > e
            && (to_x != x || to_y != y)
            && !is_beside_the_body(feature)
        {
            if !(top > 0.0 && height > 0.0 && width > 0.0) {
                return Err("the G-code has lines without a height or a width".into());
            }
            let own = objects.get_mut(&number).ok_or_else(|| unreadable(line))?;
            let key = (top * 1e6).round() as i64;
            own.1.entry(key).or_insert((top, Vec::new())).1.push(Line {
                from: [x, y],
                to: [to_x, to_y],
                width,
                height,
                is_over_air: OVER_AIR.contains(&feature),
                slot,
            });
        }
        [x, y, e] = [to_x, to_y, to_e];
    }
    if objects.is_empty() {
        return Err("the G-code does not tell which object its lines belong to".into());
    }
    let printed = objects.into_iter().map(|(number, (name, tops))| {
        let layers = with_heights(tops, usual);
        (number, Printed { name, layers })
    });
    Ok(printed.collect())
}

fn unreadable(line: &str) -> String {
    let short: String = line.chars().take(80).collect();
    format!("the G-code has the line {short:?}, which this does not read")
}

/// A number of digits, so that nothing is ever infinite or no number
fn plain_number(text: &str) -> Option<f64> {
    let is_plain = |own: u8| own.is_ascii_digit() || matches!(own, b'.' | b'-');
    let text = text.trim();
    let value: f64 = text.bytes().all(is_plain).then(|| text.parse().ok())??;
    value.is_finite().then_some(value)
}

/// The height of a layer is that of its lines. Lines over air can be thicker, so where there are no others the next layer tells it
fn with_heights(tops: Tops, usual: f64) -> Vec<Layer> {
    let mut next = usual;
    let mut layers: Vec<Layer> = tops
        .into_values()
        .rev()
        .map(|(top, lines)| {
            let own = lines.iter().filter(|own| !own.is_over_air);
            next = own.map(|own| own.height).reduce(f64::min).unwrap_or(next);
            Layer {
                top,
                height: next,
                lines,
            }
        })
        .collect();
    layers.reverse();
    layers
}

#[cfg(test)]
mod tests {
    use super::read_objects;

    #[test]
    fn each_object_gets_the_lines_that_are_part_of_it() {
        let gcode = "\
;Z:0.2
;HEIGHT:0.2
;WIDTH:0.5
; printing object my lid id:1 copy 0
;TYPE:Outer wall
G1 X0 Y0 F600
G1 X10 Y0 E1
G1 X10 Y5 E1 ; a move
T1
G1 X0 Y5 E2.5
;TYPE:Support
G1 X50 Y5 E3
; stop printing object my lid id:1 copy 0
G1 X0 Y0 E4
G92 E0
;Z:0.6
;HEIGHT:0.4
; printing object base id:0 copy 0
;TYPE:Bridge
G1 X1 Y0 E0.1
; layer_height = 0.16
";
        let objects = read_objects(gcode).unwrap();
        let lid = &objects[&1];
        assert_eq!(lid.name, "my lid");
        assert_eq!(lid.layers.len(), 1);
        let lines: Vec<_> = lid.layers[0]
            .lines
            .iter()
            .map(|own| (own.from, own.to, own.slot))
            .collect();
        assert_eq!(
            lines,
            [([0.0, 0.0], [10.0, 0.0], 1), ([10.0, 5.0], [0.0, 5.0], 2)]
        );
        // only a bridge is there, so the settings tell how high the layer is
        let base = &objects[&0].layers[0];
        assert_eq!((base.top, base.height), (0.6, 0.16));
        assert!(base.lines[0].is_over_air);
    }

    #[test]
    fn what_cannot_be_read_is_an_error_and_no_empty_answer() {
        let start =
            ";Z:0.2\n;HEIGHT:0.2\n;WIDTH:0.4\n; printing object a id:0 copy 0\n;TYPE:Outer wall\n";
        for (line, wanted) in [
            ("G2 X1 Y1 I1 J0 E1", "arcs"),
            ("M83", "from line to line"),
            ("G1 X1e9 E1", "does not read"),
            ("G1 Xnan E1", "does not read"),
            ("; printing object b id:0 copy 0", "calls object 0 a and b"),
        ] {
            let error = read_objects(&format!("{start}{line}\n")).unwrap_err();
            assert!(error.contains(wanted), "{line}: {error}");
        }
        assert!(
            read_objects("G1 X1 E1\n")
                .unwrap_err()
                .contains("which object")
        );
        let without = "; printing object a id:0 copy 0\n;TYPE:Outer wall\nG1 X1 E1\n";
        assert!(
            read_objects(without)
                .unwrap_err()
                .contains("without a height")
        );
    }
}
