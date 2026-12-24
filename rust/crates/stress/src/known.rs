//! Parts whose features are known from how they were made, to judge what the finder says

mod bars;

use std::f64::consts::PI;

use bloodcad_kernel::trig::{cos, tan};
use bloodcad_kernel::{
    Affine, Affine2, BoxPosition, FeatureKind, HoleEnd, Loop, ORIGIN, OutlineShape, Profile,
    RectanglePosition, RingOptions, RoundStep, RowEnd, ShapeError, Solid, Tolerance, V3, block,
    extrude, revolve, sphere, v2, v3,
};

use crate::dice::Dice;
use crate::stored::Digits;

/// A family of such parts
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Known {
    /// A plate with one hole, slot, pocket, boss or post in each of 15 fields
    Plates,
    /// A turned shaft of cylinders and cones, some with a bore of several widths
    Shafts,
    /// Such a plate after a binary file has held it
    PlatesFromFile,
    /// Such a shaft after a binary file has held it
    ShaftsFromFile,
    /// A plate with 15 holes, slots and windows, most of them with a bar across
    Bars,
}

/// What the finder said about one part
#[derive(Clone, Debug, Default)]
pub struct KnownVerdict {
    /// Features that the part has
    pub features: usize,
    /// What it did not find, found wrong or made up
    pub faults: Vec<String>,
}

/// Where the finder gets a part from
#[derive(Clone, Copy)]
enum Source {
    Built,
    File,
}

impl Source {
    fn hold(self, s: &Solid) -> Result<Solid, ShapeError> {
        match self {
            Self::Built => Ok(s.clone()),
            Self::File => Digits::Binary.of(s),
        }
    }

    /// The largest error of a size or a place, in mm or degrees
    ///
    /// Facets lie farther off than this, so the finder has to go by the surfaces, and for a file by
    /// those that it fits
    fn slack(self) -> f64 {
        match self {
            Self::Built => 1e-6,
            Self::File => 1e-3,
        }
    }
}

/// The distance between the middles of two fields
const FIELD: f64 = 16.0;

/// The kind of a feature, and its place with the way of its axis
type Made = (FeatureKind, V3, V3);

impl Known {
    /// Every family
    pub const ALL: [Self; 5] = [
        Self::Plates,
        Self::Shafts,
        Self::PlatesFromFile,
        Self::ShaftsFromFile,
        Self::Bars,
    ];

    /// The name on the command line
    pub fn name(self) -> &'static str {
        match self {
            Self::Plates => "plates",
            Self::Shafts => "shafts",
            Self::PlatesFromFile => "plates-from-file",
            Self::ShaftsFromFile => "shafts-from-file",
            Self::Bars => "bars",
        }
    }
}

/// Makes the part of a seed and judges what the finder says about it. Fails where the kernel refuses
/// to make the part
pub fn known_judge(family: Known, seed: u64) -> Result<KnownVerdict, ShapeError> {
    let mut d = Dice::new(seed);
    match family {
        Known::Plates => plate(&mut d, Source::Built),
        Known::Shafts => shaft(&mut d, Source::Built),
        Known::PlatesFromFile => plate(&mut d, Source::File),
        Known::ShaftsFromFile => shaft(&mut d, Source::File),
        Known::Bars => bars::barred(&mut d),
    }
}

/// The word for a kind with all that is not a number, and its numbers
fn numbers(kind: FeatureKind) -> (String, Vec<f64>) {
    let text = format!("{kind:?}");
    let (mut words, mut found) = (String::new(), Vec::new());
    let is_part = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_');
    for piece in text.split_inclusive(|c| !is_part(c)) {
        match piece.trim_end_matches(|c| !is_part(c)).parse::<f64>() {
            Ok(x) => found.push(x),
            Err(_) => words.push_str(piece),
        }
    }
    (words, found)
}

fn is_like(a: FeatureKind, b: FeatureKind, slack: f64) -> bool {
    // the finder takes the length of a rounded edge from the area of its facets
    if let (
        FeatureKind::Round {
            radius,
            inner,
            length,
        },
        FeatureKind::Round {
            radius: r,
            inner: i,
            length: l,
        },
    ) = (a, b)
    {
        return inner == i && (radius - r).abs() < slack && (length / l - 1.0).abs() < 0.01;
    }
    let ((words, sizes), (other, others)) = (numbers(a), numbers(b));
    let near = |(x, y): (&f64, &f64)| (x - y).abs() < slack;
    words == other && sizes.len() == others.len() && sizes.iter().zip(&others).all(near)
}

/// Compares the list of the finder with the features that a part has
fn judged(s: &Solid, made: &[Made], high: f64, slack: f64) -> KnownVerdict {
    judged_of(s, made, high, slack, |_| true)
}

/// Compares only features of some kinds
fn judged_of(
    s: &Solid,
    made: &[Made],
    high: f64,
    slack: f64,
    is_asked: impl Fn(FeatureKind) -> bool,
) -> KnownVerdict {
    let mut verdict = KnownVerdict {
        features: made.len(),
        faults: Vec::new(),
    };
    let t = match s.topology() {
        Ok(t) => t,
        Err(e) => {
            verdict.faults.push(format!("no topology: {e}"));
            return verdict;
        }
    };
    let mut left: Vec<Made> = made.to_vec();
    for f in t.features().iter().filter(|f| is_asked(f.kind())) {
        let fits = |&(kind, at, way): &Made| {
            let axis = f.axis().map_or(way, |a| a.vector());
            let lies = (f.at() - at).len() < slack && (axis - way).len() < slack;
            // both ends of a hole that is open at both can be its mouth
            let is_even = match kind {
                FeatureKind::Hole { mouth, floor, .. } => mouth == floor,
                _ => kind.goes_through() == Some(true),
            };
            let turned =
                is_even && (f.at() - (at + way * high)).len() < slack && (axis + way).len() < slack;
            // an inner corner is found somewhere along its edge, looking either way
            let is_corner = matches!(kind, FeatureKind::Round { .. });
            is_like(f.kind(), kind, slack) && (lies || turned || is_corner)
        };
        match left.iter().position(fits) {
            Some(i) => {
                left.swap_remove(i);
            }
            None => verdict.faults.push(format!("made up: {f}")),
        }
    }
    let missed = left
        .iter()
        .map(|(kind, at, _)| format!("missed: {kind} at {at:?}"));
    verdict.faults.extend(missed);
    verdict
}

/// A solid of revolution around z from its half outline of radii and heights
fn lathed(points: &[[f64; 2]]) -> Result<Solid, ShapeError> {
    let points: Vec<_> = points.iter().map(|&[r, z]| v2(r, z)).collect();
    let profile = Profile::new(Loop::polygon(&points)?)?;
    revolve(&profile, 360.0, Tolerance::default())
}

fn prism(outline: Loop, turn: f64, height: f64) -> Result<Solid, ShapeError> {
    let turned = outline.moved(Affine2::turn(turn))?;
    extrude(&Profile::new(turned)?, height, Tolerance::default())
}

fn plate(d: &mut Dice, from: Source) -> Result<KnownVerdict, ShapeError> {
    let high = d.between(4.0, 12.0);
    let size = v3(5.0 * FIELD, 3.0 * FIELD, high);
    let mut part = block(size, BoxPosition::Corner(ORIGIN))?;
    let mut made: Vec<Made> = Vec::new();
    for field in 0..15 {
        let (column, line) = ((field % 5) as f64, (field / 5) as f64);
        let near = |d: &mut Dice, at: f64| (at + 0.5) * FIELD + d.between(-0.7, 0.7);
        let at = v3(near(d, column), near(d, line), high);
        let (tool, kinds, adds) = field_work(d, high)?;
        let tool = tool.moved(Affine::shift(at))?;
        part = if adds {
            part.union(&tool)?
        } else {
            part.cut(&tool)?
        };
        let way = if adds { 1.0 } else { -1.0 };
        made.extend(
            kinds
                .into_iter()
                .map(|(kind, off)| (kind, at + off, v3(0.0, 0.0, way))),
        );
    }
    let to = d.place(80.0);
    for m in &mut made {
        m.1 = to.point(m.1);
        m.2 = to.vector(m.2);
    }
    let part = from.hold(&part.moved(to)?)?;
    Ok(judged(&part, &made, high, from.slack()))
}

/// What one field of a plate gets: a tool with its mouth or foot in the origin, the features that it
/// leaves with their places, and whether it is added
type Work = (Solid, Vec<(FeatureKind, V3)>, bool);

fn field_work(d: &mut Dice, high: f64) -> Result<Work, ShapeError> {
    let r = d.between(0.8, 3.0);
    let through = d.one_in(2);
    let deep = if through {
        high
    } else {
        d.between(0.2, 0.7) * high
    };
    // tools go this far beyond a face
    let (over, end) = (1.0, if through { deep + 1.0 } else { deep });
    let hole = |mouth, floor| FeatureKind::Hole {
        radius: r,
        depth: deep,
        mouth,
        floor,
    };
    let end_of = |floor| if through { HoleEnd::Open } else { floor };
    let kind = d.pick(10);
    // the wall under a head has to stay
    let head = r * d.between(1.3, 2.0);
    let alone = |kind| vec![(kind, ORIGIN)];
    Ok(match kind {
        0 => {
            let tool = lathed(&[[0.0, -end], [r, -end], [r, over], [0.0, over]])?;
            (
                tool,
                alone(hole(HoleEnd::Open, end_of(HoleEnd::Flat))),
                false,
            )
        }
        1 => {
            let half = d.between(40.0, 70.0);
            let tip = r / tan(half * PI / 180.0);
            // a plate that is thinner than the hole with its tip has a hole through it
            if through || end + tip > high - 0.1 {
                return field_work(d, high);
            }
            let tool = lathed(&[[0.0, -deep - tip], [r, -deep], [r, over], [0.0, over]])?;
            let floor = HoleEnd::Pointed {
                degrees: 2.0 * half,
            };
            (tool, alone(hole(HoleEnd::Open, floor)), false)
        }
        2 => {
            let step = 0.3 * deep;
            let tool = lathed(&[
                [0.0, -end],
                [r, -end],
                [r, -step],
                [head, -step],
                [head, over],
                [0.0, over],
            ])?;
            let mouth = HoleEnd::Counterbore {
                radius: head,
                depth: step,
            };
            (tool, alone(hole(mouth, end_of(HoleEnd::Flat))), false)
        }
        3 => {
            let step = head - r;
            if step > 0.8 * deep {
                return field_work(d, high);
            }
            let tool = lathed(&[
                [0.0, -end],
                [r, -end],
                [r, -step],
                [head, 0.0],
                [head, over],
                [0.0, over],
            ])?;
            let mouth = HoleEnd::Countersink {
                radius: head,
                degrees: 90.0,
            };
            (tool, alone(hole(mouth, end_of(HoleEnd::Flat))), false)
        }
        4 => {
            if through || deep + r > high - 0.1 {
                return field_work(d, high);
            }
            let ball = RingOptions {
                at: v3(0.0, 0.0, -deep),
                ..RingOptions::default()
            };
            let tool = lathed(&[[0.0, -deep], [r, -deep], [r, over], [0.0, over]])?
                .union(&sphere(r, ball)?)?;
            (tool, alone(hole(HoleEnd::Open, HoleEnd::Ball)), false)
        }
        5 => {
            let length = 2.0 * r + d.between(1.0, 7.0);
            let outline = Loop::soft_rectangle(length, 2.0 * r, r, r)?;
            let tool = prism(outline, d.between(0.0, 180.0), end + over)?;
            let slot = FeatureKind::Slot {
                width: 2.0 * r,
                length,
                depth: deep,
                through,
                open: false,
            };
            (lowered(&tool, end)?, alone(slot), false)
        }
        6 | 7 => {
            let (a, b) = (d.between(2.0, 10.0), d.between(2.0, 8.0));
            let round = if kind == 7 { 0.2 * a.min(b) } else { 0.0 };
            let outline = if kind == 7 {
                Loop::soft_rectangle(a, b, round, round)?
            } else {
                Loop::rectangle(a, b, RectanglePosition::default())?
            };
            let tool = prism(outline, d.between(0.0, 180.0), end + over)?;
            let shape = rectangle(a, b);
            let mut all = alone(FeatureKind::Pocket {
                shape,
                depth: deep,
                through,
            });
            if round > 0.0 {
                let corner = FeatureKind::Round {
                    radius: round,
                    inner: true,
                    length: deep,
                };
                all.extend([(corner, ORIGIN); 4]);
            }
            (lowered(&tool, end)?, all, false)
        }
        8 => {
            let sides = [3, 5, 6, 8][d.row(4)];
            // flat to flat, or twice the way to a side
            let circle = d.between(1.5, 5.5);
            let across = 2.0 * circle * cos(PI / sides as f64);
            let outline = Loop::polysides(circle, sides, 0.0)?;
            let tool = prism(outline, d.between(0.0, 180.0), end + over)?;
            let pocket = FeatureKind::Pocket {
                shape: OutlineShape::Regular { sides, across },
                depth: deep,
                through,
            };
            (lowered(&tool, end)?, alone(pocket), false)
        }
        _ => {
            let height = d.between(1.0, 9.0);
            // the foot reaches into the plate
            if through {
                let tool = lathed(&[[0.0, -1.0], [r, -1.0], [r, height], [0.0, height]])?;
                let boss = FeatureKind::Boss { radius: r, height };
                (tool, alone(boss), true)
            } else {
                let (a, b) = (d.between(2.0, 10.0), d.between(2.0, 8.0));
                let outline = Loop::rectangle(a, b, RectanglePosition::default())?;
                let tool = prism(outline, d.between(0.0, 180.0), height + 1.0)?;
                let shape = rectangle(a, b);
                let post = FeatureKind::Post { shape, height };
                (lowered(&tool, 1.0)?, alone(post), true)
            }
        }
    })
}

fn rectangle(a: f64, b: f64) -> OutlineShape {
    OutlineShape::Rectangle {
        width: a.min(b),
        length: a.max(b),
    }
}

fn lowered(s: &Solid, by: f64) -> Result<Solid, ShapeError> {
    s.moved(Affine::shift(v3(0.0, 0.0, -by)))
}

/// The half outline of steps that follow each other from the height 0 on, from radius to radius
fn outline_of(steps: &[RoundStep]) -> Vec<[f64; 2]> {
    let (mut points, mut z) = (vec![[0.0, 0.0]], 0.0);
    for s in steps {
        points.push([s.from, z]);
        z += s.length;
        points.push([s.to, z]);
    }
    points.push([0.0, z]);
    // a cone starts where the cylinder before it ends
    points.dedup();
    points
}

/// Steps of random widths. Neighbors differ, and a cone runs from the step before it to another width
fn some_steps(d: &mut Dice, low: f64, high: f64, length: Option<f64>) -> Vec<RoundStep> {
    let count = 1 + d.row(5);
    let mut steps: Vec<RoundStep> = Vec::new();
    let mut last = 0.0;
    while steps.len() < count {
        let size = d.between(low, high);
        if (size - last).abs() < 0.05 * (high - low) {
            continue;
        }
        let was_cone = steps.last().is_some_and(|s| s.from != s.to);
        let is_cone = !steps.is_empty() && !was_cone && d.one_in(3);
        let from = if is_cone { last } else { size };
        steps.push(RoundStep {
            from,
            to: size,
            length: d.between(1.0, 12.0),
        });
        last = size;
    }
    if let Some(length) = length {
        let sum: f64 = steps.iter().map(|s| s.length).sum();
        for s in &mut steps {
            s.length *= length / sum;
        }
    }
    steps
}

fn shaft(d: &mut Dice, from: Source) -> Result<KnownVerdict, ShapeError> {
    let steps = some_steps(d, 4.0, 15.0, None);
    let length: f64 = steps.iter().map(|s| s.length).sum();
    let mut part = lathed(&outline_of(&steps))?;
    let mut rows = vec![(false, steps)];
    if d.one_in(2) {
        let bore = some_steps(d, 0.5, 3.0, Some(length));
        // its ends lie in those of the shaft, which leaves a sharp rim at each
        let mut points = outline_of(&bore);
        points[0][1] = -1.0;
        points.insert(1, [bore[0].from, -1.0]);
        let last = bore[bore.len() - 1].to;
        points.pop();
        points.extend([[last, length + 1.0], [0.0, length + 1.0]]);
        part = part.cut(&lathed(&points)?)?;
        rows.push((true, bore));
    }
    let part = from.hold(&part.moved(d.place(80.0))?)?;
    let slack = from.slack();
    let mut verdict = KnownVerdict {
        features: rows.iter().map(|(_, steps)| steps.len()).sum(),
        faults: Vec::new(),
    };
    let t = match part.topology() {
        Ok(t) => t,
        Err(e) => {
            verdict.faults.push(format!("no topology: {e}"));
            return Ok(verdict);
        }
    };
    let all = t.features();
    for (hollow, steps) in &rows {
        let same = |found: &[RoundStep]| {
            let near = |(a, b): (&RoundStep, &RoundStep)| {
                let gaps = [a.from - b.from, a.to - b.to, a.length - b.length];
                gaps.iter().all(|g| g.abs() < slack)
            };
            found.len() == steps.len() && found.iter().zip(steps).all(near)
        };
        let found = all.iter().filter_map(|f| f.row()).find(|r| {
            r.hollow == *hollow && (same(&r.steps) || same(&(*r).clone().turned().steps))
        });
        match found {
            None => {
                let list: Vec<String> = all.iter().map(ToString::to_string).collect();
                let list = list.join(", ");
                verdict
                    .faults
                    .push(format!("no row {hollow} {steps:?} among: {list}"));
            }
            Some(r) => {
                if r.ends != [RowEnd::Level; 2] || (r.around - 360.0).abs() > slack {
                    verdict
                        .faults
                        .push(format!("ends {:?} {}", r.ends, r.around));
                }
                if (r.length() - length).abs() > slack {
                    verdict.faults.push(format!("length {}", r.length()));
                }
            }
        }
    }
    Ok(verdict)
}
