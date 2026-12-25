//! A plate that shows the gaps and allowances of a printer

use feruscad::{
    Design, Direction, Length, Loop, Part, Plane, Point3, Printer, Result, Solid, edges, mm,
};

use crate::{Inputs, Model};

/// A gauge with slots and holes in steps, a key, and feet to try in them
///
/// Every number on it counts hundredths of a millimeter. `docs/printers.md` says how to read it
#[derive(Clone, Copy, Debug)]
pub struct Calibration {
    /// Diameter of a drill bit or a metal rod, as a caliper reads it
    pub rod: Length,
}

/// The side of the square key and of the feet, in mm
const KEY: f64 = 8.0;

/// From one slot to the next, in mm
const PITCH: f64 = 12.0;

/// Slots in a row
const COLUMNS: i32 = 7;

/// From one row to the next, with room for the numbers, in mm
const ROW: f64 = 16.0;

/// How thick the gauge is, in mm
const THICK: f64 = 5.0;

/// The first layers spread and would narrow every slot, so each one is this much wider at the bed,
/// in mm
const MOUTH: f64 = 0.6;

/// How deep the numbers are, in mm
const ENGRAVED: f64 = 0.6;

/// How far behind the gauge the key and the feet lie, in mm
const BEHIND: f64 = 48.0;

/// Middle and size of the strokes of a digit, in mm: top, top left, top right, middle, bottom left,
/// bottom right and bottom. They do not touch
const STROKES: [[f64; 4]; 7] = [
    [0.0, 2.0, 1.2, 0.6],
    [-0.9, 1.0, 0.6, 1.2],
    [0.9, 1.0, 0.6, 1.2],
    [0.0, 0.0, 1.2, 0.6],
    [-0.9, -1.0, 0.6, 1.2],
    [0.9, -1.0, 0.6, 1.2],
    [0.0, -2.0, 1.2, 0.6],
];

/// From one digit to the next, in mm
const DIGIT: f64 = 3.4;

/// Which strokes a letter of a number has
fn strokes_of(letter: char) -> [u8; 7] {
    *match letter {
        '0' => b"1110111",
        '1' => b"0010010",
        '2' => b"1011101",
        '3' => b"1011011",
        '4' => b"0111010",
        '5' => b"1101011",
        '6' => b"1101111",
        '7' => b"1010010",
        '8' => b"1111111",
        '9' => b"1111011",
        // the sign of a number below zero
        _ => b"0001000",
    }
}

/// The tools that engrave a number around a point of a level face
fn engraving(number: i32, x: f64, y: f64, face: f64) -> Result<Vec<Solid>> {
    let text = number.to_string();
    let first = x - (text.len() as f64 - 1.0) * DIGIT / 2.0;
    let mut out = Vec::new();
    for (i, letter) in text.chars().enumerate() {
        let from = first + i as f64 * DIGIT;
        for (is_there, [dx, dy, width, height]) in strokes_of(letter).into_iter().zip(STROKES) {
            if is_there == b'1' {
                let at = (mm(from + dx), mm(y + dy), mm(face));
                out.push(Solid::block(mm(width), mm(height), mm(2.0 * ENGRAVED), at)?);
            }
        }
    }
    Ok(out)
}

/// A length from hundredths of a millimeter
fn hundredths(count: i32) -> Length {
    mm(f64::from(count) / 100.0)
}

/// A square block around an upright line, between two heights in mm
fn post(side: Length, x: f64, from: f64, to: f64) -> Result<Solid> {
    let middle = (mm(x), mm(BEHIND), mm((from + to) / 2.0));
    Solid::block(side, side, mm(to - from), middle)
}

impl Calibration {
    /// Square slots in the two rows at the back, for the key, and round holes in front for the rod
    fn gauge(&self) -> Result<Solid> {
        let mut holes = Vec::new();
        let mut numbers = Vec::new();
        for i in 0..2 * COLUMNS {
            let x = (f64::from(i % COLUMNS) - f64::from(COLUMNS - 1) / 2.0) * PITCH;
            let y = if i < COLUMNS { 1.5 } else { 0.5 } * ROW;
            let gap = 5 * i - 10;
            let side = mm(KEY) + 2.0 * hundredths(gap);
            holes.push(Loop::rectangle(side, side)?.moved((mm(x), mm(y)))?);
            let more = 5 * i;
            let radius = (self.rod + hundredths(more)) / 2.0;
            holes.push(Loop::circle(radius)?.moved((mm(x), mm(y - 2.0 * ROW)))?);
            for (number, row) in [(gap, y), (more, y - 2.0 * ROW)] {
                numbers.extend(engraving(number, x, row - KEY / 2.0 - 3.5, THICK)?);
            }
        }
        let (width, depth) = (f64::from(COLUMNS) * PITCH + 4.0, 4.0 * ROW + 2.0);
        let outline = Loop::rectangle(mm(width), mm(depth))?.moved((mm(0.0), mm(-2.0)))?;
        let plate = outline.with_holes(&holes)?.extrude(mm(THICK))?;

        // the rims of all holes at the bed, and not the outline
        let bed = Plane::facing(Point3::ORIGIN, Direction::Z)?;
        let near = |sign: f64| {
            let (x, y) = (width / 2.0 - 0.5, depth / 2.0 - 0.5);
            (mm(sign * x), mm(sign * y - 2.0), mm(sign * 0.1))
        };
        let rims = edges().on_plane(bed).within(near(-1.0), near(1.0));
        let open = plate.chamfer(&plate.find_edges(&rims)?, mm(MOUTH))?;
        open.cut_all(&numbers)
    }

    /// A key with a grip, which lies on the bed so that the key itself has no first layer
    fn key() -> Result<Solid> {
        post(mm(14.0), -43.0, 0.0, 5.0)?.join(&post(mm(KEY), -43.0, 4.0, 18.0)?)
    }

    /// A block whose first layer is narrower by so many hundredths of a millimeter on each side
    fn foot(i: i32, printer: &Printer) -> Result<Solid> {
        let relief = 5 * i;
        let x = f64::from(i) * 11.0 - 26.0;
        let mut foot = post(mm(KEY), x, 0.0, 10.0)?;
        if relief > 0 {
            let layer = printer.first_layer().in_mm();
            let narrow = post(mm(KEY) - 2.0 * hundredths(relief), x, 0.0, 1.0)?;
            foot = post(mm(KEY), x, layer, 10.0)?.join(&narrow)?;
        }
        foot.cut_all(&engraving(relief, x, BEHIND, 10.0)?)
    }
}

impl Model for Calibration {
    const NAME: &str = "calibration";

    fn read(inputs: &mut Inputs) -> Result<Self> {
        Ok(Self {
            rod: inputs.length("rod", mm(5.0), mm(3.0)..=mm(8.0))?,
        })
    }

    fn build(&self, printer: &Printer) -> Result<Design> {
        // between the strokes of a digit is 0.1 mm of material, and it does not matter whether that
        // prints
        let engraved =
            |name: &str, solid: &Solid| Part::new(name, solid)?.with_least_width(Length::ZERO);
        let mut parts = vec![
            engraved("gauge", &self.gauge()?)?,
            Part::new("key", &Self::key()?)?,
        ];
        for i in 0..COLUMNS {
            let foot = Self::foot(i, printer)?;
            parts.push(engraved(&format!("foot-{}", 5 * i), &foot)?);
        }
        Design::new(printer, parts, vec![], vec![])
    }
}
