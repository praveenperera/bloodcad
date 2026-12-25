//! Writes lists of facts about a part, right and wrong ones, to compare judges with each other
//!
//! `cargo run --release -p bloodcad-check --example ask PART SEED COUNT OUT` writes `OUT.near.txt` with facts about places
//! where the part has something, `OUT.true.txt` with the same after the answers of this judge were taken over, and
//! `OUT.bad.txt` with broken lines. PART is an STL file, a folder of them, or one with parts.json. The same seed writes the same lists

#![expect(clippy::disallowed_methods, reason = "a test needs no last bit")]

use std::error::Error;
use std::fmt::Write as _;
use std::fs::{read_dir, read_to_string, write};
use std::path::{Path, PathBuf};

use bloodcad_check::{Limits, Model, Point, read_file};
use serde_json::Value;

/// Numbers that look random, by the method known as `SplitMix64`
struct Dice(u64);

impl Dice {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let z = (self.0 ^ self.0 >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let z = (z ^ z >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ z >> 31
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn one_in(&mut self, n: usize) -> bool {
        self.below(n) == 0
    }

    fn pick<'a, T>(&mut self, all: &'a [T]) -> &'a T {
        &all[self.below(all.len())]
    }

    fn between(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
}

struct Part {
    name: String,
    corners: Vec<[Point; 3]>,
    low: [f64; 3],
    high: [f64; 3],
}

struct Asker {
    dice: Dice,
    parts: Vec<Part>,
}

fn axes(p: Point) -> [f64; 3] {
    [p.x, p.y, p.z]
}

/// A number as someone would write it
fn number(x: f64) -> String {
    let short = (x * 1000.0).round() / 1000.0;
    format!("{}", if short == 0.0 { 0.0 } else { short })
}

fn numbers(all: &[f64]) -> String {
    all.iter().map(|&x| number(x)).collect::<Vec<_>>().join(" ")
}

impl Asker {
    /// A place on the part, near it or in the box around it
    fn place(&mut self, part: usize) -> [f64; 3] {
        let i = self.dice.below(self.parts[part].corners.len());
        let [a, b, c] = self.parts[part].corners[i].map(axes);
        let (low, high) = (self.parts[part].low, self.parts[part].high);
        match self.dice.below(6) {
            0 | 1 => a,
            2 => [0, 1, 2].map(|k| (a[k] + b[k] + c[k]) / 3.0),
            3 => [0, 1, 2].map(|k| (a[k] + b[k]) / 2.0),
            4 => [0, 1, 2].map(|k| (low[k] + high[k]) / 2.0),
            _ => [0, 1, 2].map(|k| self.dice.between(low[k] - 1.0, high[k] + 1.0)),
        }
    }

    /// The clause for an axis, and which of the three numbers of a place goes where
    fn along(&mut self) -> (&'static str, [usize; 3]) {
        *self.dice.pick(&[
            ("", [0, 1, 2]),
            ("along z ", [0, 1, 2]),
            ("along x ", [1, 2, 0]),
            ("along y ", [0, 2, 1]),
        ])
    }

    fn heights(&mut self, part: usize, axis: usize) -> [f64; 2] {
        let (low, high) = (self.parts[part].low[axis], self.parts[part].high[axis]);
        let (a, b) = (self.place(part)[axis], self.place(part)[axis]);
        match self.dice.below(4) {
            0 => [low, high],
            1 => [low, a],
            2 => [b, high],
            _ if a == b => [low, high],
            _ => [a, b],
        }
    }

    fn outline(&mut self, part: usize) -> String {
        let p = &self.parts[part];
        let wide = (p.high[0] - p.low[0]).max(1.0);
        let round = *self
            .dice
            .pick(&[3.0, 4.4, 5.0, 8.0, 10.0, wide, wide / 2.0]);
        let (u, v) = (self.dice.between(1.0, wide), self.dice.between(1.0, wide));
        match self.dice.below(10) {
            0..5 => format!("d {}", number(round)),
            5 => format!("r {}", number(round / 2.0)),
            6 => format!(
                "rect {} corner {}",
                numbers(&[u, v]),
                number(u.min(v) / 4.0)
            ),
            7 => format!("slot {}", numbers(&[u.max(v) + 1.0, u.min(v)])),
            8 => format!("hex {}", number(round)),
            _ => format!("ellipse {}", numbers(&[u, v])),
        }
    }

    fn within(&mut self) -> &'static str {
        self.dice
            .pick(&["", "", "", " within 0.02", " within 0.3", " within 1"])
    }

    /// A line about one part
    fn about_one(&mut self, part: usize) -> String {
        let p = self.place(part);
        let (along, [u, v, w]) = self.along();
        let [from, to] = self.heights(part, w);
        let range = format!("from {} to {}", number(from), number(to));
        let (at, within) = (numbers(&[p[u], p[v]]), self.within());
        let (low, high) = (self.parts[part].low, self.parts[part].high);
        let radius = p[u].hypot(p[v]);
        let axis = *self
            .dice
            .pick(&["x", "y", "z", "-x", "-y", "-z", "1 0 1", "1 2 3", "0 1 -1"]);
        match self.dice.below(24) {
            0 => format!("bounds {} to {}{within}", numbers(&low), numbers(&high)),
            1 => format!(
                "size {}{within}",
                numbers(&[0, 1, 2].map(|k| high[k] - low[k]))
            ),
            2 => format!("volume {}", number(self.dice.between(1.0, 9999.0))),
            3 => format!("bodies {}", self.dice.below(4)),
            4 => format!("tunnels {}", self.dice.below(6)),
            5 => format!("solid {along}at {at} {range}{within}"),
            6 => format!("{} at {}", self.dice.pick(&["solid", "air"]), numbers(&p)),
            7 => format!("air {along}at {at} from {} to out", number(from)),
            8 => format!(
                "solid from {} to {}{within}",
                numbers(&p),
                numbers(&self.place(part))
            ),
            9..12 => {
                let end = *self
                    .dice
                    .pick(&["", "", " flat", " through", " ring", " arc 90"]);
                let outline = self.outline(part);
                format!("hole {outline} {along}at {at} {range}{end}{within}")
            }
            12 | 13 => {
                let end = *self.dice.pick(&[
                    "",
                    "",
                    " flat",
                    " arc 90",
                    " arc 200",
                    " grown 0.5",
                    " grown -0.3",
                ]);
                let outline = self.outline(part);
                format!("post {outline} {along}at {at} {range}{end}{within}")
            }
            14 => format!(
                "wall {} at {}{within}",
                number(self.dice.between(0.5, 6.0)),
                numbers(&p)
            ),
            15 => format!("wall min {}", number(self.dice.between(0.2, 4.0))),
            16 => format!("face at {} facing {axis}{within}", numbers(&p)),
            17 => {
                let edge = *self.dice.pick(&[
                    "round 1",
                    "round 3",
                    "bevel 1",
                    "bevel 0.4",
                    "sharp",
                    "sharp",
                ]);
                format!("edge {edge} at {}{within}", numbers(&p))
            }
            18 | 19 => {
                let (axis, k) = *self.dice.pick(&[("x", 0), ("y", 1), ("z", 2)]);
                let more = *self.dice.pick(&[
                    " outlines 1",
                    " holes 0",
                    " outlines 1 holes 2",
                    " area min 5",
                ]);
                format!(
                    "cut {axis} {}{more}",
                    number(p[k] + self.dice.between(-0.3, 0.3))
                )
            }
            20 => {
                let (kind, around) = (
                    *self.dice.pick(&["farthest", "nearest"]),
                    numbers(&[low[u] + high[u], low[v] + high[v]].map(|x| x / 2.0)),
                );
                format!(
                    "{kind} r {} {along}at {around} {range}",
                    number(radius.max(0.1))
                )
            }
            21 => format!(
                "overhang max {} up {axis}",
                number(self.dice.between(0.0, 200.0))
            ),
            22 => format!(
                "bed min {} up {axis}",
                number(self.dice.between(0.0, 200.0))
            ),
            _ => {
                let (teeth, wide) = (2 + self.dice.below(30), number(self.dice.between(0.5, 5.0)));
                let (r, long) = (radius.max(1.0), (from - to).abs());
                if self.dice.one_in(2) {
                    format!(
                        "teeth {teeth} r {} wide {wide} {along}at 0 0 {range}",
                        number(r)
                    )
                } else {
                    format!(
                        "thread r {} rise {} wide 0.7 {along}at 0 0 {range}",
                        number(r),
                        number(long / 4.0 + 0.5)
                    )
                }
            }
        }
    }

    fn way(&mut self) -> String {
        let far = *self.dice.pick(&[0.3, 2.0, 15.0, 60.0]);
        let [x, y, z] = [0; 3].map(|_| {
            if self.dice.one_in(2) {
                0.0
            } else {
                self.dice.between(-far, far)
            }
        });
        let turn = format!(
            "turn {} around {} 0 0",
            self.dice.pick(&["90", "-45", "360", "7"]),
            self.dice.pick(&["x", "y", "z"])
        );
        match self.dice.below(4) {
            0 => turn,
            1 => format!("{turn} slide 0 0 {}", number(z + 1.0)),
            2 => format!(
                "slide {}",
                self.dice.pick(&["+-1 0 0", "0 +-2 0", "0 0 30", "0 0 -30"])
            ),
            _ => format!("slide {}", numbers(&[x + 0.1, y, z])),
        }
    }

    /// A line about two parts or all
    fn about_all(&mut self) -> String {
        let first = self.dice.below(self.parts.len());
        let second = (first + 1 + self.dice.below(self.parts.len() - 1)) % self.parts.len();
        let [a, b] = [first, second].map(|i| format!("\"{}\"", self.parts[i].name));
        let way = self.way();
        match self.dice.below(8) {
            0 => format!("gap {a} {b} {}", number(self.dice.between(0.0, 3.0))),
            1 => format!("gap {a} {b} min 0"),
            2 => format!("gap all min {}", self.dice.pick(&["0", "0.1", "1"])),
            3 => format!("gap {a} {b} min 0.1 when {a} {way}"),
            4 => format!("free {a} {way}"),
            5 => format!("free {a} {way} min 0.1 against {b}"),
            6 => format!("stopped {a} {way}"),
            _ => format!(
                "stopped {a} {way} after {} against {b}",
                number(self.dice.between(0.0, 5.0))
            ),
        }
    }

    fn list(&mut self, count: usize) -> String {
        let mut out = String::new();
        let is_several = self.parts.len() > 1;
        for _ in 0..count {
            let part = self.dice.below(self.parts.len());
            let line = if is_several && self.dice.one_in(4) {
                self.about_all()
            } else {
                self.about_one(part)
            };
            if is_several {
                let _ = writeln!(out, "part \"{}\"", self.parts[part].name);
            }
            let _ = writeln!(out, "{line}");
        }
        out
    }

    /// The line with something wrong in it
    fn broken(&mut self, line: &str) -> String {
        const STRAY: [&str; 24] = [
            "at", "from", "to", "within", "1%", "+-3", "times", "4", "step", "around", "z", "out",
            "-", "0", "along", "1e3", "2*", "(1", "min", "arc", "up", "\"", "0.5", "turned",
        ];
        let mut words: Vec<&str> = line.split(' ').collect();
        for _ in 0..=self.dice.below(2) {
            let i = self.dice.below(words.len());
            match self.dice.below(4) {
                0 if words.len() > 1 => {
                    words.remove(i);
                }
                1 => words.insert(i, words[self.dice.below(words.len())]),
                2 => words[i] = self.dice.pick::<&str>(&STRAY),
                _ => words.insert(i, self.dice.pick::<&str>(&STRAY)),
            }
        }
        words.join(" ")
    }
}

/// The words between two others, if both are there
fn amid<'a>(text: &'a str, before: &str, after: &str) -> Option<&'a str> {
    let rest = text.split_once(before)?.1;
    Some(rest.split_once(after).map_or(rest, |(words, _)| words))
}

/// A line with these words instead of what stands between two others
fn with(line: &str, before: &str, after: &str, words: &str) -> Option<String> {
    let old = amid(line, before, after)?;
    Some(line.replacen(&format!("{before}{old}"), &format!("{before}{words}"), 1))
}

/// The line with what the judge has found instead
fn corrected(line: &str, said: &str) -> Option<String> {
    let kind = line.split(' ').next()?;
    match kind {
        "volume" => Some(format!("volume {}", amid(said, "", " mm3")?)),
        "bodies" | "tunnels" => Some(format!("{kind} {said}")),
        "bed" => with(line, "min ", " up", amid(said, "", " mm2")?),
        "overhang" => with(line, "max ", " up", amid(said, "", " mm2")?),
        "wall" if said.starts_with("the wall is") => {
            with(line, "wall ", " at", amid(said, "the wall is ", " mm")?)
        }
        "gap" => {
            let far = amid(said, " are ", " mm apart")?;
            let room = if line.contains("min") {
                format!("min {far}")
            } else {
                far.to_owned()
            };
            let names: Vec<&str> = line.splitn(4, ' ').collect();
            let when = line
                .split_once(" when ")
                .map_or_else(String::new, |(_, way)| format!(" when {way}"));
            Some(format!("gap {} {} {room}{when}", names[1], names.get(2)?))
        }
        "farthest" | "nearest" => with(line, " r ", " ", amid(said, "surface is r ", " at")?),
        "edge" => Some(line.replacen(
            amid(line, "edge ", " at")?,
            &format!("round {}", amid(said, "radius of ", " or")?),
            1,
        )),
        "hole" | "post" => {
            if let Some(ends) = amid(said, "goes from ", ", not") {
                // an end that slopes has two heights, and any between them is right
                let height = |t: &str| t.split("..").next().map(str::to_owned);
                let (from, to) = ends.split_once(" to ")?;
                let old = format!(
                    "from {} to {}",
                    amid(line, " from ", " to ")?,
                    amid(line, " to ", " ")?
                );
                return Some(line.replacen(
                    &old,
                    &format!("from {} to {}", height(from)?, height(to)?),
                    1,
                ));
            }
            let real = said
                .split_once("There is one of ")
                .or_else(|| said.split_once("nearest there is "))?
                .1;
            let (outline, at) = real.split_once(" at ")?;
            let place: Vec<&str> = at.split(['|', '\n']).next()?.split(", ").collect();
            let old = amid(line, " at ", " from")?;
            let along =
                amid(line, "along ", " at").map_or_else(String::new, |a| format!("along {a} "));
            let rest = line.split_once(old)?.1;
            Some(format!(
                "{kind} {outline} {along}at {}{rest}",
                place.join(" ")
            ))
        }
        "solid" | "air" => {
            let ends =
                amid(said, "goes from ", ", and").or_else(|| amid(said, "goes from ", ". "))?;
            let old = amid(line, " from ", " within")?;
            Some(line.replacen(old, ends, 1))
        }
        "stopped" => {
            let far = said.split_once(" after ")?.1.split(' ').next()?;
            with(line, " after ", " ", far)
        }
        _ => None,
    }
}

/// The list with all answers taken over that a line can take
fn closer(path: &Path, list: &str) -> Result<String, Box<dyn Error>> {
    let judged = Model::load(path, &Limits::USUAL)?.measure(list)?;
    let mut lines: Vec<String> = list.lines().map(str::to_owned).collect();
    let mut answers = judged.told.lines();
    while let Some(asked) = answers.next() {
        let Some(number) = asked
            .strip_prefix("FAIL")
            .and_then(|a| a.trim().split(' ').next()?.parse::<usize>().ok())
        else {
            continue;
        };
        let Some(better) = answers
            .next()
            .and_then(|said| corrected(&lines[number - 1], said.trim()))
        else {
            continue;
        };
        lines[number - 1] = better;
    }
    Ok(lines.join("\n") + "\n")
}

/// The list without the lines that this judge cannot read. A heading without lines is one of them
fn readable(path: &Path, list: &str) -> Result<String, Box<dyn Error>> {
    let mut list = list.to_owned();
    loop {
        let Err(bad) = Model::load(path, &Limits::USUAL)?.measure(&list) else {
            return Ok(list);
        };
        let gone: Vec<usize> = bad.all().map(|b| b.line as usize).collect();
        let left = list
            .lines()
            .enumerate()
            .filter(|(i, _)| !gone.contains(&(i + 1)));
        list = left.fold(String::new(), |all, (_, l)| all + l + "\n");
    }
}

type Placement = [f64; 12];

const STILL: Placement = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0];

/// A part of a list with the files of its bodies, and where it belongs
struct Listed {
    name: String,
    files: Vec<PathBuf>,
    place: Placement,
}

fn alone(path: &Path) -> Result<Listed, Box<dyn Error>> {
    let name = path
        .file_stem()
        .ok_or("a file has a name")?
        .to_string_lossy()
        .into_owned();
    Ok(Listed {
        name,
        files: vec![path.to_owned()],
        place: STILL,
    })
}

fn listed(path: &Path) -> Result<Vec<Listed>, Box<dyn Error>> {
    if path.is_file() {
        return Ok(vec![alone(path)?]);
    }
    if let Ok(text) = read_to_string(path.join("parts.json")) {
        let list: Value = serde_json::from_str(&text)?;
        let mut out = Vec::new();
        for part in list["parts"].as_array().ok_or("the list has parts")? {
            let whole = std::slice::from_ref(part);
            let bodies = part["bodies"].as_array().map_or(whole, Vec::as_slice);
            let files = bodies
                .iter()
                .filter_map(|b| Some(path.join(b["mesh"].as_str()?)))
                .collect();
            let name = part["id"].as_str().ok_or("a part has a name")?.to_owned();
            let place = serde_json::from_value(part["assembly_transform"].clone())?;
            out.push(Listed { name, files, place });
        }
        return Ok(out);
    }
    let mut files: Vec<PathBuf> = read_dir(path)?
        .map(|e| e.map(|e| e.path()))
        .collect::<Result<_, _>>()?;
    files.retain(|p| p.extension().is_some_and(|e| e == "stl"));
    files.sort();
    files.iter().map(|p| alone(p)).collect()
}

fn placed(m: &Placement, p: Point) -> Point {
    let at = |k: usize| p.x * m[k] + p.y * m[k + 3] + p.z * m[k + 6] + m[k + 9];
    Point::new(at(0), at(1), at(2))
}

/// The lowest and the highest corner of some triangles
fn box_around(corners: &[[Point; 3]]) -> [[f64; 3]; 2] {
    let all = || corners.iter().flatten().copied().map(axes);
    [
        all().fold([f64::INFINITY; 3], |low, p| {
            [0, 1, 2].map(|k| low[k].min(p[k]))
        }),
        all().fold([f64::NEG_INFINITY; 3], |high, p| {
            [0, 1, 2].map(|k| high[k].max(p[k]))
        }),
    ]
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [path, seed, count, out] = args.as_slice() else {
        return Err("usage: ask PART SEED COUNT OUT".into());
    };
    let path = Path::new(path);
    let mut parts = Vec::new();
    for Listed { name, files, place } in listed(path)? {
        let mut corners = Vec::new();
        for file in files {
            for m in read_file(&file, &Limits::USUAL)? {
                corners.extend(m.mesh.faces().map(|t| t.map(|p| placed(&place, p))));
            }
        }
        let [low, high] = box_around(&corners);
        parts.push(Part {
            name,
            corners,
            low,
            high,
        });
    }
    let mut asker = Asker {
        dice: Dice(seed.parse()?),
        parts,
    };
    let count = count.parse()?;
    let list = asker.list(count);
    let near = readable(path, &list)?;
    let mut right = near.clone();
    for _ in 0..3 {
        right = readable(path, &closer(path, &right)?)?;
    }
    let bad: Vec<String> = list
        .lines()
        .map(|l| {
            if l.starts_with("part") {
                l.to_owned()
            } else {
                asker.broken(l)
            }
        })
        .collect();
    write(format!("{out}.near.txt"), near)?;
    write(format!("{out}.true.txt"), right)?;
    write(format!("{out}.bad.txt"), bad.join("\n") + "\n")?;
    Ok(())
}
