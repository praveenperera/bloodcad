//! The parts of `models/ladder` in the language, against the frozen results of the reference

use std::collections::HashMap;
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, TAU};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::{env, fs, iter, thread};

use feruscad_check::{Limits, Point, read_file};
use feruscad_compare::{
    Asked, AskedOfCases, CaseAnswer, Finding, Frozen, Held, Limit, Outcome, Sameness, Subject,
    Value, Verdict, What, against,
};
use feruscad_trig::{atan2, cos, hypot, sin, sin_cos_degrees};
use tempfile::TempDir;

fn squared(x: f64) -> f64 {
    x * x
}

/// The limits that the reference sets for its own ports, in crates/compare/README.md
fn asked() -> AskedOfCases {
    AskedOfCases {
        files: Asked {
            surface: Limit::Most(0.02),
            precision: "0.001".parse().expect("a precision"),
            bounds: Limit::Most(USUAL),
            center: Limit::Most(USUAL),
            volume: Limit::Most(0.1),
            area: Limit::Most(0.5),
            pose: Limit::Most(0.001),
            settings: Sameness::Same,
            faces: Sameness::Any,
            bytes: Sameness::Any,
        },
        angle: Limit::Most(0.001),
        reasons: Sameness::Any,
    }
}

/// How far a side of a box or a middle may be from the reference, in mm
const USUAL: f64 = 0.01;

/// How far a part may be from an exact value, in mm
const EXACT: f64 = 0.003;
/// How far such a value may be from the reference, in mm
const COARSE: f64 = 0.02;

/// A part that the reference does not decide alone, because its files differ there from the request
///
/// Three things have to hold in its place: every value here that follows from the words of the
/// request, all else within the usual limits, and the facts of the request in the checker of the
/// reference, `verify/ladder/check.ts` on the branch `legacy-blood`. That one runs by hand, so the
/// entry says when all of them held, and a change of the model asks for a new run
struct Listed {
    case: &'static str,
    /// Why the reference differs
    reason: &'static str,
    /// How many facts held, and on which day
    facts: (usize, &'static str),
    values: Vec<Exact>,
}

/// A value where the reference is off by more than the usual limits
struct Exact {
    body: &'static str,
    value: ExactValue,
}

enum ExactValue {
    /// A side of the box around a body: x, y and z of its lowest corner, then of its highest
    Side { which: usize, at: f64 },
    /// The middle of the volume
    Center([f64; 3]),
    /// A place of the reference that is not on the surface, and how far it is from there
    Beside { place: [f64; 3], apart: f64 },
    /// How far the volume or the area may be from the reference, in percent, where no words give
    /// its value
    Share { what: What, most: f64 },
}

const TOP: usize = 5;
const BACK: usize = 4;

/// None of the exact numbers comes from the engine
fn listed() -> [Listed; 6] {
    // the tongue ends at 76 degrees. It is the inner 1.1 mm of a wall of 2.4 mm, whose outer radius
    // grows from 26 mm at 42 degrees to 34 mm at 138 degrees, around a middle that is 330 mm from
    // the axle
    let outer = 26.0 + 8.0 * (76.0 - 42.0) / (138.0 - 42.0);
    let tongue = (330.0 + outer - (2.4 - 1.1)) * sin_cos_degrees(76.0).0;
    let one = |body, value| vec![Exact { body, value }];
    [
        Listed {
            case: "bike-fender",
            reason: "the facets of the reference end 0.0115 mm below the end of the tongue",
            facts: (37, "Dec 24, 2026"),
            values: one(
                "front",
                ExactValue::Side {
                    which: TOP,
                    at: tongue,
                },
            ),
        },
        // the pad ends 3 mm below the ellipses of the handle, measured square to them. It reaches
        // farthest back where the round corner of its lower layer begins to turn, at z = 25.75
        Listed {
            case: "tool-grip",
            reason: "the facets of the reference end 0.0099 mm behind the pad",
            facts: (19, "Dec 24, 2026"),
            values: one(
                "pad",
                ExactValue::Side {
                    which: BACK,
                    at: -0.7241,
                },
            ),
        },
        // the areas of the room and of the wall around it follow from the spiral, those of the pipe
        // from its corners, and all of them add up to this middle. The way out starts at y = 0, and
        // below that the wall follows the spiral
        Listed {
            case: "blower",
            reason: "the wall of the reference is 0.0054 mm too thick on average, as the facets of its room lie inside of the spiral. It starts the way out 1 mm too early, so its wall has a round corner around (45, -1) where none belongs, from y = -1.67 to -1, and two places are on that. The test holds the whole outside of this one to the spiral",
            facts: (65, "Dec 24, 2026"),
            values: vec![
                Exact {
                    body: "housing",
                    value: ExactValue::Center([11.7966, 17.1597, 9.0729]),
                },
                Exact {
                    body: "housing",
                    value: ExactValue::Beside {
                        place: [47.4, -1.0, 0.0],
                        apart: 0.0488,
                    },
                },
                Exact {
                    body: "housing",
                    value: ExactValue::Beside {
                        place: [47.350956, -1.446408, 24.4],
                        apart: 0.0293,
                    },
                },
            ],
        },
        // the flange is 4 mm thick, from x = 45 to 49. Without a disk of 0.01 mm and 1665 mm2 the
        // middle lies here
        Listed {
            case: "hose-elbow",
            reason: "the reference lets the flange start 0.01 mm earlier than the request says, so that it meets the pipe",
            facts: (26, "Dec 24, 2026"),
            values: one("part", ExactValue::Center([20.4609, 0.0, 25.6423])),
        },
        // the distance to the nearest point of the half ellipses that the request gives for each
        // place along the spine, found by a search on that formula alone
        Listed {
            case: "scraper-handle",
            reason: "the skin of the reference bulges out before its end, up to 0.0885 mm near 124 mm along the spine. The test holds the whole skin of this one to the formula",
            facts: (42, "Dec 24, 2026"),
            values: one(
                "skin",
                ExactValue::Beside {
                    place: [112.97634, 13.583833, -43.49755],
                    apart: 0.0642,
                },
            ),
        },
        // nothing in the request says how the feet of so few teeth make room for the tips of the
        // ring. The sun and the ring have the same cuts in both
        Listed {
            case: "planetary-gearbox",
            reason: "the feet of the planets give way to the tips of the ring, and those of the reference have more than even a cutting rack would leave: 0.561 of the circle at 8.2 mm for 0.508 here and 0.520 of the rack. That makes the outline of the planets 17 mm longer in each cut. The test holds the ring, the sun and all teeth from 8.9 mm outward",
            facts: (39, "Dec 24, 2026"),
            values: vec![
                Exact {
                    body: "part",
                    value: ExactValue::Share {
                        what: What::Volume,
                        most: 0.4,
                    },
                },
                Exact {
                    body: "part",
                    value: ExactValue::Share {
                        what: What::Area,
                        most: 1.0,
                    },
                },
            ],
        },
    ]
}

impl std::fmt::Display for Listed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self {
            case,
            reason,
            facts: (facts, day),
            ..
        } = self;
        write!(
            f,
            "{case} (listed as {reason}. All {facts} facts held on {day})"
        )
    }
}

/// The corners of a box, or a place, as numbers
fn numbers(value: &Value) -> Vec<f64> {
    let of = |at: &Point| [at.x, at.y, at.z];
    match value {
        Value::Box([low, high]) => [of(low), of(high)].concat(),
        Value::Place(at) => of(at).to_vec(),
        other => panic!("{other:?} has no place"),
    }
}

impl ExactValue {
    fn what(&self) -> What {
        match self {
            Self::Side { .. } => What::Bounds,
            Self::Center(_) => What::Center,
            Self::Beside { .. } => What::SurfaceThere,
            Self::Share { what, .. } => *what,
        }
    }

    /// Whether a finding is right by the exact value. Whatever else it holds keeps its usual limit
    fn holds(&self, finding: &Finding) -> bool {
        let sides = || {
            let [reference, own] = finding.sides.as_ref().expect("both sides");
            (numbers(reference), numbers(own))
        };
        match self {
            Self::Side { which, at } => {
                let (reference, own) = sides();
                (0..6).all(|side| {
                    let most = if side == *which { COARSE } else { USUAL };
                    (own[side] - reference[side]).abs() <= most
                }) && (own[*which] - at).abs() <= EXACT
            }
            Self::Center(at) => {
                let (reference, own) = sides();
                far(&own, at) <= EXACT && far(&own, &reference) <= COARSE
            }
            Self::Beside { apart, .. } => {
                let found = finding.apart.expect("a distance");
                (found.by - apart).abs() <= EXACT
            }
            Self::Share { most, .. } => finding.apart.expect("a distance").by <= *most,
        }
    }
}

fn far(a: &[f64], b: &[f64]) -> f64 {
    let squares = a.iter().zip(b).map(|(a, b)| (a - b) * (a - b));
    squares.sum::<f64>().sqrt()
}

/// The places of a body on the surface of the reference
fn places<'a>(frozen: &'a mut Frozen, case: &str, body: &str) -> &'a mut Vec<[f64; 3]> {
    let case = frozen.cases.iter_mut().find(|own| own.id.as_str() == case);
    let Some(Outcome::Built(built)) = case.map(|own| &mut own.outcome) else {
        panic!("the reference has built it");
    };
    let mut bodies = built.parts.iter_mut().flat_map(|part| &mut part.bodies);
    let body = bodies.find(|own| own.name == body);
    &mut body.expect("a body").places
}

/// The one finding of a kind about a body of a case
fn finding<'a>(all: &'a mut [CaseAnswer], case: &str, body: &str, what: What) -> &'a mut Finding {
    let case = all.iter_mut().find(|own| own.id == case);
    let groups = &mut case.expect("a case").groups;
    let group = groups
        .iter_mut()
        .find(|own| matches!(&own.about, Subject::Body { body: name, .. } if name == body));
    let findings = &mut group.expect("a body").findings;
    let mut found = findings.iter_mut().filter(|own| own.what == what);
    found.next().expect("a finding")
}

/// Compares the parts in a folder, those with exact values by these
fn compared(mut frozen: Frozen, placed: &Path, is_here: impl Fn(&str) -> bool) -> Vec<CaseAnswer> {
    let answers = |frozen: &Frozen, is_chosen: &dyn Fn(&str) -> bool| {
        let all = against(frozen, placed, None, is_chosen, &asked(), &Limits::USUAL);
        all.expect("an answer").cases
    };
    let listed = listed();
    // a place that is not on the surface is judged alone, so that it hides no other one
    let mut beside = Vec::new();
    for on in &listed {
        for own in &on.values {
            if let ExactValue::Beside { place, .. } = &own.value {
                let mut alone = frozen.clone();
                *places(&mut alone, on.case, own.body) = vec![*place];
                let mut all = answers(&alone, &|id| id == on.case);
                let found = finding(&mut all, on.case, own.body, own.value.what());
                assert!(own.value.holds(found), "{on}: {found:#?}");
                beside.push((on, own.body, *place));
            }
        }
    }
    for (on, body, place) in beside {
        let all = places(&mut frozen, on.case, body);
        let before = all.len();
        all.retain(|at| far(at, &place) > 0.0001);
        assert_eq!(all.len(), before - 1, "{on}: {place:?} is there");
    }
    let mut all = answers(&frozen, &is_here);
    for on in &listed {
        for own in &on.values {
            if !matches!(own.value, ExactValue::Beside { .. }) {
                let found = finding(&mut all, on.case, own.body, own.value.what());
                assert!(own.value.holds(found), "{on}: {found:#?}");
                found.held = Held::Holds;
            }
        }
    }
    all
}

/// One run of the command
type Run<'a> = Box<dyn FnOnce() + Send + 'a>;

/// Does all runs, only as many at once as there are processors. Each has a limit on its time, and with all of them side by side a slow
/// machine would give each one too little of it
fn in_turn(runs: Vec<Run<'_>>) {
    let at_once = thread::available_parallelism().map_or(1, usize::from);
    let count = runs.len();
    let waiting = Mutex::new(runs);
    let next = || waiting.lock().expect("the runs").pop();
    let good: usize = thread::scope(|scope| {
        let workers: Vec<_> = (0..at_once)
            .map(|_| {
                scope.spawn(|| {
                    // a failed run is told by its panic, and the others go on
                    iter::from_fn(next)
                        .map(|run| thread::scope(|own| own.spawn(run).join().is_ok()))
                        .filter(|good| *good)
                        .count()
                })
            })
            .collect();
        workers
            .into_iter()
            .map(|own| own.join().expect("a worker"))
            .sum()
    });
    assert_eq!(good, count, "runs that ended well");
}

/// Runs the command on a model, which must end well
fn run(name: &str, command: &mut Command) {
    let output = command.output().expect("the command runs");
    assert!(
        output.status.success(),
        "{name}: {}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

/// Checks a model at both ends of its sizes
fn check(model: &Path, name: &str) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_feruscad"));
    run(name, command.args(["check", "--ends"]).arg(model));
}

/// Builds a model and puts its parts where the comparison looks for them
fn export(model: &Path, name: &str, out: &Path) {
    let files = out.join("files").join(name);
    let mut command = Command::new(env!("CARGO_BIN_EXE_feruscad"));
    run(
        name,
        command.args(["export", "--out"]).arg(&files).arg(model),
    );
    let placed = out.join("placed").join(name);
    fs::create_dir_all(&placed).expect("a folder");
    for entry in fs::read_dir(files.join("assembled")).expect("the parts in their places") {
        let entry = entry.expect("a part");
        let name = entry.file_name().into_string().expect("a name");
        // a body of several has the name of its part in front, which the reference leaves out
        let stem = name.strip_suffix(".stl").expect("a surface");
        let body = stem.rsplit('.').next().unwrap_or(stem);
        fs::copy(entry.path(), placed.join(format!("{body}.stl"))).expect("a copy");
    }
}

/// How far the outside of the skin of the scraper is from the half ellipses of the request at most, square to the spine, with the
/// number of facets that were measured
///
/// Looks at each corner and at the middle of each facet from 1 mm behind the front to 1 mm before the end of the spine
fn off_the_skin(file: &Path) -> (f64, usize) {
    // the spine turns by 45 degrees around a line that is this far below the front
    let bend = 160.0;
    let end = bend * FRAC_PI_4;
    // along the spine, to the side, and up from it
    let along = |at: Point| {
        let up = hypot(at.x, at.z + bend) - bend;
        [bend * atan2(at.x, at.z + bend), at.y, up]
    };
    let off = |[s, side, up]: [f64; 3]| {
        let t = s / end;
        let wide = 11.0 + 3.0 * squared(2.0 * t - 1.0);
        let high = if up >= 0.0 {
            12.0
        } else {
            14.0 - 1.5 * cos(4.0 * TAU * t)
        };
        let from = |way: f64| hypot(wide * cos(way) - side.abs(), high * sin(way) - up.abs());
        let mut best = 0.0;
        let mut step = FRAC_PI_2 / 64.0;
        for at in 1..=64 {
            let way = step * f64::from(at);
            best = if from(way) < from(best) { way } else { best };
        }
        while step > 1e-7 {
            step /= 2.0;
            for way in [best - step, best + step] {
                best = if from(way) < from(best) { way } else { best };
            }
        }
        from(best)
    };
    // the holes of the two pins go through the skin
    let on_pin = |at: &Point| {
        [8.0, 18.0]
            .iter()
            .any(|x| (hypot(at.x - x, at.z) - 1.6).abs() < 0.02)
    };

    let meshes = read_file(file, &Limits::USUAL).expect("the skin");
    let mut most = 0.0_f64;
    let mut facets = 0;
    for corners in meshes[0].mesh.faces() {
        let third = |of: fn(&Point) -> f64| corners.iter().map(of).sum::<f64>() / 3.0;
        let middle = Point {
            x: third(|at| at.x),
            y: third(|at| at.y),
            z: third(|at| at.z),
        };
        let places = [corners[0], corners[1], corners[2], middle].map(along);
        let is_inside = hypot(places[3][1], places[3][2]) < 9.5;
        let is_between = places.iter().all(|at| at[0] >= 1.0 && at[0] <= end - 1.0);
        if is_inside || !is_between || corners.iter().all(on_pin) {
            continue;
        }
        facets += 1;
        most = places.into_iter().map(off).fold(most, f64::max);
    }
    (most, facets)
}

/// The outside of the wall of the blower, seen from above
struct Wall {
    /// How far it is from its 2.4 mm at most
    off: f64,
    /// How far the corner where the way out starts is from it
    corner: f64,
    facets: usize,
}

/// Measures the wall against the outline of the room that the request gives: a spiral, and a straight way out from y = 0 on
///
/// Looks at the corners of each facet and at the middles of its sides, away from the posts of the screws and before the pipe
fn wall_of_the_blower(file: &Path) -> Wall {
    let far = |turn: f64| 33.0 + turn / 30.0;
    let on = |far: f64, turn: f64| {
        let (sin, cos) = sin_cos_degrees(turn);
        [far * cos, far * sin]
    };
    let apart = |a: [f64; 2], b: [f64; 2]| hypot(a[0] - b[0], a[1] - b[1]);
    // nothing for a place in the room
    let from_room = |at: [f64; 2]| {
        let turn = atan2(at[1], at[0]).to_degrees().rem_euclid(360.0);
        let way_out = hypot(at[0] - at[0].clamp(23.0, 45.0), at[1].min(0.0));
        if hypot(at[0], at[1]) < far(turn) {
            return 0.0;
        }
        let from = |turn: f64| apart(at, on(far(turn), turn));
        let nearer = |best: f64, turn: f64| if from(turn) < from(best) { turn } else { best };
        let mut best = [0.0, 360.0].into_iter().fold(turn, nearer);
        let mut step = 8.0;
        while step > 1e-7 {
            step /= 2.0;
            // a step may have to be taken more than once
            for _ in 0..4 {
                let beside = [best - step, best + step].map(|turn| turn.clamp(0.0, 360.0));
                best = beside.into_iter().fold(best, nearer);
            }
        }
        way_out.min(from(best))
    };
    let round = [110.0, 200.0, 290.0].map(|turn| on(far(turn) + 5.0, turn));
    let posts = [&round[..], &[[50.0, 40.0], [18.0, 44.0]]].concat();
    let corner = [47.4, 0.0];

    let meshes = read_file(file, &Limits::USUAL).expect("the housing");
    let mut wall = Wall {
        off: 0.0,
        corner: f64::INFINITY,
        facets: 0,
    };
    for corners in meshes[0].mesh.faces() {
        let is_there = |at: &Point| {
            let is_free = posts.iter().all(|post| apart(*post, [at.x, at.y]) > 4.01);
            is_free && at.y < 49.99 && at.z > -0.001 && at.z < 24.401
        };
        let [a, b, c] = corners.map(|at| [at.x, at.y]);
        let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        let middle = [0, 1].map(|i| (a[i] + b[i] + c[i]) / 3.0);
        // the wall stands upright, and its inner side is the room
        if area.abs() > 1e-4 || !corners.iter().all(is_there) || from_room(middle) < 1.2 {
            continue;
        }
        wall.facets += 1;
        for (from, to) in [(a, b), (b, c), (c, a)] {
            let half = [0, 1].map(|i| f64::midpoint(from[i], to[i]));
            for at in [from, half] {
                wall.off = wall.off.max((from_room(at) - 2.4).abs());
            }
            let along = [to[0] - from[0], to[1] - from[1]];
            let square = squared(along[0]) + squared(along[1]);
            if square > 0.0 {
                let share = (corner[0] - from[0]) * along[0] + (corner[1] - from[1]) * along[1];
                let share = (share / square).clamp(0.0, 1.0);
                let nearest = [0, 1].map(|i| from[i] + share * along[i]);
                wall.corner = wall.corner.min(apart(corner, nearest));
            }
        }
    }
    wall
}

/// The closed outlines of a part in a level cut
fn outlines(file: &Path, height: f64) -> Vec<Vec<[f64; 2]>> {
    let meshes = read_file(file, &Limits::USUAL).expect("the part");
    let mut next = HashMap::new();
    let key = |at: [f64; 2]| at.map(f64::to_bits);
    for corners in meshes[0].mesh.faces() {
        let mut ends = [None; 2];
        for (from, to) in [(0, 1), (1, 2), (2, 0)].map(|(i, k)| (corners[i], corners[k])) {
            let is_down = from.z > height;
            if is_down == (to.z > height) {
                continue;
            }
            // from the lower end, so that both facets at an edge get the same place to the last bit
            let (low, high) = if is_down { (to, from) } else { (from, to) };
            let share = (height - low.z) / (high.z - low.z);
            let at = [(low.x, high.x), (low.y, high.y)].map(|(a, b)| a + share * (b - a));
            ends[usize::from(!is_down)] = Some(at);
        }
        if let [Some(from), Some(to)] = ends
            && key(from) != key(to)
        {
            next.insert(key(from), to);
        }
    }
    let mut all = Vec::new();
    while let Some(first) = next.keys().next().copied() {
        let mut outline = Vec::new();
        let mut at = first;
        while let Some(to) = next.remove(&at) {
            outline.push(to);
            at = key(to);
        }
        assert_eq!(at, first, "an outline is closed");
        all.push(outline);
    }
    all
}

/// The area and the length of outlines, as far as they are farther than `least` from a middle
fn outside_of(least: f64, middle: [f64; 2], outline: &[[f64; 2]]) -> [f64; 2] {
    let mut sum = [0.0; 2];
    for (i, to) in outline.iter().enumerate() {
        let from = outline[(i + outline.len() - 1) % outline.len()];
        let [p, q] = [from, *to].map(|at| [at[0] - middle[0], at[1] - middle[1]]);
        let d = [q[0] - p[0], q[1] - p[1]];
        let a = squared(d[0]) + squared(d[1]);
        let b = p[0] * d[0] + p[1] * d[1];
        let c = squared(p[0]) + squared(p[1]) - squared(least);
        // where the side crosses the circle
        let root = (b * b - a * c).max(0.0).sqrt();
        let crossings = [(-b - root) / a, (-b + root) / a].map(|t| t.clamp(0.0, 1.0));
        for (start, end) in [
            (0.0, crossings[0]),
            (crossings[0], crossings[1]),
            (crossings[1], 1.0),
        ] {
            let on = |t: f64| [p[0] + t * d[0], p[1] + t * d[1]];
            let (u, v, half) = (on(start), on(end), on(f64::midpoint(start, end)));
            if end > start && hypot(half[0], half[1]) > least {
                let cross = u[0] * v[1] - u[1] * v[0];
                let turn = atan2(cross, u[0] * v[0] + u[1] * v[1]);
                sum[0] += (cross - squared(least) * turn) / 2.0;
                sum[1] += (end - start) * a.sqrt();
            }
        }
    }
    sum
}

/// Compares the teeth of the planetary gearbox with cuts of the reference, but for the feet of the planets
///
/// Only the three planets have a middle of their own. They are compared from 8.9 mm outward, and all else as a whole
fn check_teeth(file: &Path) {
    // area and length of all but the planets, then of the planets from 8.9 mm outward, measured on the file of the reference
    let cuts = [
        (2.03, [1750.2583, 771.1067], [105.6649, 196.0857]),
        (7.51, [1750.1647, 771.0698], [105.6098, 195.6961]),
    ];
    for (height, rest, planets) in cuts {
        let mut found = [[0.0; 2]; 2];
        let mut count = [0; 2];
        for outline in outlines(file, height) {
            let sum = outline
                .iter()
                .fold([0.0; 2], |sum, at| [sum[0] + at[0], sum[1] + at[1]]);
            let turn = (atan2(sum[1], sum[0]) / (TAU / 3.0)).round() * (TAU / 3.0);
            let middle = [20.625 * cos(turn), 20.625 * sin(turn)];
            let far = outline
                .iter()
                .map(|at| hypot(at[0] - middle[0], at[1] - middle[1]));
            let is_planet = far.fold(0.0, f64::max) < 11.0;
            let own = if is_planet {
                outside_of(8.9, middle, &outline)
            } else {
                outside_of(0.0, [0.0; 2], &outline)
            };
            let kind = usize::from(is_planet);
            count[kind] += 1;
            found[kind] = [found[kind][0] + own[0], found[kind][1] + own[1]];
        }
        // the ring and the sun with its hole, and each planet with its bore
        assert_eq!(count, [4, 6], "outlines at {height}");
        for (found, wanted) in found.into_iter().zip([rest, planets]) {
            // how far the one outline is from the other on average
            let apart = (found[0] - wanted[0]).abs() / wanted[1];
            let longer = (found[1] / wanted[1] - 1.0).abs();
            assert!(
                apart < USUAL && longer < 0.005,
                "{found:?} for {wanted:?} at {height}"
            );
        }
    }
}

#[test]
fn the_ladder_agrees_with_the_reference() {
    let rust = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut models = Vec::new();
    for entry in fs::read_dir(rust.join("models/ladder")).expect("the models") {
        let path = entry.expect("a model").path();
        if path.extension().is_none_or(|end| end != "fcad") {
            continue;
        }
        let name = path.file_stem().expect("a name").to_string_lossy();
        models.push((name.into_owned(), path.clone()));
    }
    assert!(models.len() >= 47, "{models:?}");

    let out = TempDir::new().expect("a folder");
    let out_path = out.path();
    let runs = models.iter().flat_map(|(name, path)| {
        let (first, second) = (
            move || check(path, name),
            move || export(path, name, out_path),
        );
        [Box::new(first) as Run<'_>, Box::new(second)]
    });
    in_turn(runs.collect());

    let frozen = Frozen::read(&rust.join("reference/ladder.json")).expect("the frozen results");
    let is_here = |id: &str| models.iter().any(|(name, _)| name == id);
    let placed = out.path().join("placed");
    check_teeth(&placed.join("planetary-gearbox/part.stl"));
    let wall = wall_of_the_blower(&placed.join("blower/housing.stl"));
    assert!(
        wall.off < EXACT,
        "the wall of the blower is {} mm off",
        wall.off
    );
    assert!(
        wall.corner < EXACT,
        "the wall is {} mm from its corner",
        wall.corner
    );
    assert!(wall.facets > 400, "{} facets of the wall", wall.facets);
    let (most, facets) = off_the_skin(&placed.join("scraper-handle/skin.stl"));
    assert!(
        most < 0.01 && facets > 50_000,
        "{most} mm off the skin at {facets} facets"
    );
    let all = compared(frozen, &placed, is_here);
    assert_eq!(all.len(), models.len());
    for case in all {
        let agrees = matches!(case.verdict(), Verdict::Agree { .. });
        assert!(agrees, "{}: {case:#?}", case.id);
    }
}
