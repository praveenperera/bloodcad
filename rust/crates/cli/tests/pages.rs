//! Every program, command and answer on the pages for people who make parts

use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::{iter, thread};

use tempfile::TempDir;

const QUICK: Page = Page {
    name: "quick.md",
    text: include_str!("../../../docs/quick.md"),
};

const START: Page = Page {
    name: "start.md",
    text: include_str!("../../../docs/start.md"),
};

const AGENTS: Page = Page {
    name: "agents.md",
    text: include_str!("../../../docs/agents.md"),
};

const LIMITS: Page = Page {
    name: "limits.md",
    text: include_str!("../../../docs/limits.md"),
};

const RECIPES: Page = Page {
    name: "recipes.md",
    text: include_str!("../../../docs/recipes.md"),
};

/// What a page tells somebody to type that a test cannot run, since it changes the machine or needs a network
const BY_HAND: [&str; 5] = [
    "git clone https://github.com/praveenperera/bloodcad",
    "cd bloodcad/rust",
    "cargo install --locked --path crates/cli",
    "bloodcad ready bitstand.bcad",
    "bloodcad ready ledge.bcad",
];

/// It is used by itself from the place on where the page has it
const PROFILE: &str = "printer.json";

/// A part with one hole, as somebody else would send it
const BRACKET: &str = r#"//! A plate with a hole in its middle

/// Along x
input width: Length = 60mm in 50mm..=70mm

fn build() -> Result<Design> {
    let plate = box(width, depth: 30mm, height: 6mm, center: (30mm, 15mm, 3mm))?
    let plate = plate.drill(at: (30mm, 15mm, 6mm), way: -Z, radius: 2.5mm)?
    design(parts: [part("bracket", plate)?])
}
"#;

#[derive(Clone, Copy)]
struct Page {
    name: &'static str,
    text: &'static str,
}

/// What stands between two fences
struct Block {
    /// Behind the first fence: what it is, and the file that it goes into
    kind: &'static str,
    file: Option<&'static str>,
    text: &'static str,
}

impl Page {
    fn blocks(&self) -> Vec<Block> {
        let mut rest = self.text;
        iter::from_fn(|| {
            let start = rest.find("```")?;
            let (head, body) = rest[start + 3..].split_once('\n').expect("a line");
            let (text, after) = body.split_once("```").expect("the end of the block");
            rest = after;
            let mut words = head.split_whitespace();
            Some(Block {
                kind: words.next().unwrap_or_default(),
                file: words.next(),
                text,
            })
        })
        .collect()
    }

    /// The text without its blocks
    fn prose(&self) -> String {
        self.text.split("```").step_by(2).collect()
    }

    /// Every piece of code in the sentences and tables
    fn code(&self) -> Vec<String> {
        let prose = self.prose();
        let code = prose.split('`').skip(1).step_by(2);
        code.map(str::to_owned).collect()
    }

    /// A folder with all files that the page names, but for a profile, which changes every size in the folder
    fn folder(&self) -> Folder {
        let folder = Folder::new();
        for block in self.blocks() {
            if let Some(file) = block.file.filter(|own| *own != PROFILE) {
                folder.write(file, block.text.as_bytes());
            }
        }
        folder
    }
}

struct Folder(TempDir);

impl Folder {
    /// With the files of others that the pages work on
    fn new() -> Self {
        let folder = Self(TempDir::new().expect("a folder"));
        folder.write(
            "letters.ttf",
            include_bytes!("../../../../fonts/inter/Inter-Bold-subset.ttf"),
        );
        folder.write(
            "motor.step",
            include_bytes!("../../bloodcad/tests/samples/motor.step"),
        );
        folder
    }

    fn path(&self) -> &Path {
        self.0.path()
    }

    fn write(&self, name: &str, bytes: &[u8]) {
        fs::write(self.path().join(name), bytes).expect("a file");
    }

    /// The exit code of the command and what it prints
    fn run<'a>(&self, words: impl IntoIterator<Item = &'a str>) -> (i32, String) {
        self.told(Command::new(env!("CARGO_BIN_EXE_bloodcad")).args(words))
    }

    /// The same for a line of a page, in a shell as somebody would type it
    fn typed(&self, line: &str) -> (i32, String) {
        assert!(line.starts_with("bloodcad "), "{line} is not tested");
        let command = Path::new(env!("CARGO_BIN_EXE_bloodcad"));
        let folder = command.parent().expect("its folder");
        let old = std::env::var_os("PATH").unwrap_or_default();
        let all = iter::once(folder.to_owned()).chain(std::env::split_paths(&old));
        let path = std::env::join_paths(all).expect("a path");
        self.told(Command::new("sh").args(["-c", line]).env("PATH", path))
    }

    fn told(&self, command: &mut Command) -> (i32, String) {
        let output = command.current_dir(self.path()).output();
        let output = output.expect("the command runs");
        let text = String::from_utf8([output.stdout, output.stderr].concat()).expect("text");
        (output.status.code().expect("an exit code"), text)
    }
}

/// Runs a task for each value on several threads, since each one waits for a command
fn for_each<T: Sync>(all: &[T], task: impl Fn(&T) + Sync) {
    let next = AtomicUsize::new(0);
    let threads = thread::available_parallelism().map_or(1, usize::from);
    thread::scope(|scope| {
        for _ in 0..threads.min(all.len()) {
            scope.spawn(|| {
                while let Some(one) = all.get(next.fetch_add(1, Ordering::Relaxed)) {
                    task(one);
                }
            });
        }
    });
}

/// Whether a line of a page is one of the answer. Two dots at its end leave out the rest
fn is_line(shown: &str, real: &str) -> bool {
    match shown.strip_suffix("..") {
        Some(start) => real.starts_with(start),
        None => shown == real.trim_end(),
    }
}

/// Finds the lines of a page in an answer, one right behind the other. A line of two dots leaves some out
fn assert_shows(answer: &str, shown: &str) {
    let mut real = answer.lines();
    let mut may_skip = false;
    for line in shown.lines() {
        if line == ".." {
            may_skip = true;
            continue;
        }
        let is_there = if may_skip {
            real.any(|own| is_line(line, own))
        } else {
            real.next().is_some_and(|own| is_line(line, own))
        };
        assert!(is_there, "no line {line:?} there in\n{answer}");
        may_skip = false;
    }
    let left: Vec<&str> = real.collect();
    assert!(
        may_skip || left.is_empty(),
        "the page leaves out {left:#?} without two dots"
    );
}

#[test]
fn a_line_that_is_not_in_the_answer_is_seen() {
    let answer = "part a: 1\nholds b\nok, checked in 2 ms\n";
    assert_shows(answer, "part a: 1\n..\nok, ..\n");
    for wrong in [
        "part a: 2\n..\n",
        "part a: 1\nok, ..\n",
        "part a: 1\n",
        "..\nok\n",
        "..\nok, ..\nholds b\n",
    ] {
        assert!(
            std::panic::catch_unwind(|| assert_shows(answer, wrong)).is_err(),
            "{wrong}"
        );
    }
}

/// Every program is in the usual form, holds, and also does with each size at both ends of its range. It
/// may refuse a size itself, in its own words. A warning has to stand on the page, behind the program
fn assert_programs(page: Page, count: usize) {
    let folder = page.folder();
    let blocks = page.blocks();
    let programs: Vec<(&str, &str)> = blocks
        .iter()
        .enumerate()
        .filter(|(_, block)| block.kind == "bcad")
        .map(|(i, block)| {
            let answer = blocks[i + 1..].iter().find(|next| next.kind != "sh");
            let shown = answer.filter(|next| next.kind == "text");
            let file = block.file.expect("a program has a name");
            (file, shown.map_or("", |next| next.text))
        })
        .collect();
    assert_eq!(programs.len(), count, "{}", page.name);
    if programs.iter().any(|(file, _)| *file == "drilled.bcad") {
        folder.write("bracket.bcad", BRACKET.as_bytes());
        let (exit, text) = folder.run(["export", "bracket.bcad", "--out", "given"]);
        assert_eq!(exit, 0, "{text}");
        fs::copy(
            folder.path().join("given/parts/bracket.stl"),
            folder.path().join("bracket.stl"),
        )
        .expect("the part of somebody else");
    }
    for_each(&programs, |(file, shown)| {
        let (exit, text) = folder.run(["fmt", "--check", file]);
        assert_eq!(exit, 0, "{file} is not in the usual form: {text}");

        let (exit, text) = folder.run(["check", file]);
        assert_eq!(exit, 0, "{file}: {text}");
        for line in text.lines().filter(|line| line.starts_with("warn")) {
            let is_shown = shown.lines().any(|own| own != ".." && is_line(own, line));
            assert!(is_shown, "{file}: {line}");
        }

        let (_, text) = folder.run(["check", file, "--ends"]);
        for line in text.lines() {
            let is_open = line.starts_with("fails") || line.starts_with("not_");
            let is_error = line.starts_with("error") && !line.starts_with("error[refused]");
            assert!(!is_open && !is_error, "{file}: {text}");
        }
    });
}

/// Every command runs, and prints what the page shows. One that is refused says so on the page
fn assert_commands(page: Page) {
    let folder = page.folder();
    let mut asked: Option<Vec<(i32, String)>> = None;
    for block in page.blocks() {
        match block.kind {
            "sh" => {
                assert_fine(asked.take());
                let lines = block.text.trim().lines().map(str::trim);
                let lines = lines.filter(|line| !BY_HAND.contains(line));
                asked = Some(lines.map(|line| folder.typed(line)).collect());
            }
            "text" => {
                let answers = asked.take().expect("a command before its answer");
                let is_refused = block.text.contains("\nrefused") || block.text.contains("error[");
                assert_eq!(answers.iter().any(|(exit, _)| *exit != 0), is_refused);
                let all: String = answers.into_iter().map(|(_, text)| text).collect();
                assert_shows(&all, block.text);
            }
            _ if block.file == Some(PROFILE) => {
                assert_fine(asked.take());
                folder.write(PROFILE, block.text.as_bytes());
            }
            _ => {}
        }
    }
    assert_fine(asked);

    for code in page.code() {
        if BY_HAND.contains(&code.as_str()) {
            continue;
        }
        if code.starts_with("bloodcad ") {
            let (exit, text) = folder.typed(&code);
            assert_eq!(exit, 0, "{code}: {text}");
        } else if code.starts_with("cargo ") {
            panic!("{code} is not tested");
        }
    }
}

fn assert_fine(answers: Option<Vec<(i32, String)>>) {
    for (exit, text) in answers.into_iter().flatten() {
        assert_eq!(exit, 0, "{text}");
    }
}

/// Every call is written as `bloodcad calls` lists it
fn assert_calls(page: Page) {
    let (_, all) = Folder::new().run(["calls"]);
    for block in page.blocks().iter().filter(|block| block.kind == "calls") {
        for line in block.text.lines() {
            assert!(all.lines().any(|own| is_line(line, own)), "{line}");
        }
    }
}

/// Every link leads to a file, and to a heading in it if it names one
fn assert_links(page: Page) {
    let docs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs");
    for link in page.prose().split("](").skip(1) {
        let link = link.split(')').next().expect("the end of a link");
        if link.starts_with("https://") {
            continue;
        }
        let (file, heading) = link.split_once('#').unwrap_or((link, ""));
        let file = if file.is_empty() { page.name } else { file };
        let path = docs.join(file);
        assert!(path.exists(), "{}: {link}", page.name);
        if !heading.is_empty() {
            let text = fs::read_to_string(&path).expect("a page");
            assert!(headings(&text).any(|own| own == heading), "{link}");
        }
    }
}

/// The headings of a page as a link names them
fn headings(text: &str) -> impl Iterator<Item = String> {
    text.lines()
        .filter(|line| line.starts_with('#'))
        .map(|line| {
            line.trim_start_matches('#')
                .trim()
                .to_lowercase()
                .chars()
                .filter(|c| c.is_alphanumeric() || *c == ' ' || *c == '-')
                .map(|c| if c == ' ' { '-' } else { c })
                .collect()
        })
}

#[test]
fn quick_makes_a_part() {
    assert!(QUICK.text.lines().count() <= 250);
    assert_programs(QUICK, 1);
    assert_commands(QUICK);
    assert_calls(QUICK);
    assert_links(QUICK);
}

#[test]
fn recipes_make_their_parts() {
    assert_programs(RECIPES, 35);
    assert_commands(RECIPES);
    assert_links(RECIPES);
}

#[test]
fn start_makes_a_part_and_a_gauge() {
    assert_programs(START, 2);
    assert_commands(START);
    assert_links(START);
}

#[test]
fn start_names_the_files_of_an_export() {
    let folder = START.folder();
    let (exit, text) = folder.run(["export", "bitstand.bcad"]);
    assert_eq!(exit, 0, "{text}");
    let table = START.text.split("## Write the files").nth(1);
    let table = table.and_then(|rest| rest.split("\n## ").next());
    let files = table.expect("the files").lines();
    let files = files.filter_map(|line| line.strip_prefix("| `")?.split('`').next());
    let files: Vec<&str> = files.collect();
    assert_eq!(files.len(), 6);
    for file in files {
        assert!(
            folder.path().join("out/bitstand").join(file).is_file(),
            "{file}"
        );
    }

    let (exit, text) = folder.run(["check", "bitstand.bcad", "bits=5"]);
    assert!(
        exit == 0 && text.contains("\nstale out/bitstand/parts/stand.stl"),
        "{text}"
    );
}

/// Without a profile the printer has the values of the table, and a profile keeps to the rules below it
#[test]
fn start_knows_the_values_of_a_printer() {
    let is = |call: &str, size: &str| {
        format!("ensure(abs({call} - {size}) < 0.000001mm, \"another value\")?\n")
    };
    let row = |name: &str| {
        let start = format!("| `{name}` | ");
        let mut rows = START.text.lines().filter(|line| line.starts_with(&start));
        let cells = rows.next().expect("the value in the table").split(" | ");
        cells.last().expect("its default").trim_end_matches(" |")
    };
    let mut lines = String::from("let b = a\n");
    for fit in ["Press", "Snug", "Sliding", "Loose"] {
        let gap = row(&fit.to_lowercase()).replace(' ', "");
        lines += &is(&format!("printer.gap(.{fit})"), &gap);
    }
    let more = row("hole_allowance_mm").replace(' ', "");
    lines += &is("printer.hole(6mm)", &format!("(6mm + {more})"));
    assert_eq!(row("bed_mm"), "256 x 256 x 256 mm");
    lines += &is("printer.bed().x", "256mm");
    lines += &is("printer.bed().y", "256mm");
    lines += &is("printer.bed().z", "256mm");
    let (exit, text) = on_a_plate(&lines);
    assert_eq!(exit, 0, "{text}");

    let folder = START.folder();
    for (fits, is_right) in [
        (
            r#""press": -0.05, "snug": 0.03, "sliding": 0.03, "loose": 0.4"#,
            true,
        ),
        (r#""snug": 0.029"#, false),
        (r#""snug": 0.15, "sliding": 0.1"#, false),
    ] {
        let profile =
            format!(r#"{{ "format": "kit-printer", "version": 1, "fits_mm": {{ {fits} }} }}"#);
        folder.write("own.json", profile.as_bytes());
        let (exit, text) = folder.run(["check", "bitstand.bcad", "--printer", "own.json"]);
        assert_eq!(exit, if is_right { 0 } else { 2 }, "{fits}: {text}");
    }
}

/// The number of a slot or hole times 0.05 mm is its gap
#[test]
fn the_gauge_of_start_has_the_steps_that_it_says() {
    let blocks = START.blocks();
    let gauge = blocks.iter().find(|block| block.file == Some("gauge.bcad"));
    let gauge = gauge.expect("the gauge").text;
    let measure = "
    for i in 0..9 {
        let gap = (slots[i].bounds().width - 10mm) / 2
        ensure(abs(gap - i * 0.05mm) < 0.000001mm, \"another gap\")?
        let hole = plate.find_feature(features().holes().through().with_radius((rod + i * 0.05mm) / 2))?
        ensure(abs(hole.at().x - (7.5mm + i * 15mm)) < 0.000001mm, \"another place\")?
    }
";
    let (start, end) = gauge.split_once("    let key = box(").expect("the key");
    let folder = Folder::new();
    let text = format!("{start}{measure}    let key = box({end}");
    folder.write("measured.bcad", text.as_bytes());
    let (exit, text) = folder.run(["check", "measured.bcad", "rod=5.98mm"]);
    assert_eq!(exit, 0, "{text}");
}

#[test]
fn agents_says_what_a_run_tells() {
    assert_programs(AGENTS, 1);
    assert_commands(AGENTS);
    assert_links(AGENTS);

    let folder = AGENTS.folder();
    let (_, calls) = folder.run(["calls"]);
    assert!(calls.lines().count() > 1700);
    // a task finds its program without the list at the top of the recipes
    let (exit, text) = folder.run(["guide", "hinge"]);
    assert!(
        exit == 0 && text.starts_with("(recipes.md#a-hinge-with-a-pin)"),
        "{text}"
    );
    let (exit, text) = folder.run(["export", "ledge.bcad"]);
    assert_eq!(exit, 0, "{text}");

    // a warning in the object, and the change that takes both away
    let (exit, json) = folder.run(["check", "ledge.bcad", "--json"]);
    let json: serde_json::Value = serde_json::from_str(&json).expect("one object");
    let answers = json["report"]["answers"].as_array().expect("the answers");
    let warnings = answers.iter().filter(|own| own["is_warning"] == true);
    assert_eq!((exit, warnings.count()), (0, 2));

    let report = fs::read(folder.path().join("out/ledge/report.json"));
    let report = serde_json::from_slice(&report.expect("the report of the export"));
    let report: serde_json::Value = report.expect("one object");
    let answers = report["answers"].as_array().expect("the answers");
    let warnings = answers.iter().filter(|own| own["is_warning"] == true);
    assert_eq!(warnings.count(), 2);

    let text = AGENTS
        .blocks()
        .iter()
        .find(|own| own.kind == "bcad")
        .expect("a program")
        .text;
    let (old, new) = (
        r#"part("ledge", body)?"#,
        r#"part("ledge", body, print: turn(180deg, around: X))?"#,
    );
    assert!(AGENTS.text.contains(new) && text.contains(old));
    folder.write("ledge.bcad", text.replace(old, new).as_bytes());
    let (exit, text) = folder.run(["check", "ledge.bcad"]);
    assert!(exit == 0 && !text.contains("warning"), "{text}");

    for (words, code) in [
        (["check", "ledge.bcad", "width=1mm"], 1),
        (["check", "ledge.bcad", "--what"], 2),
        (["check", "no.bcad", "--ends"], 2),
    ] {
        assert_eq!(folder.run(words).0, code, "{words:?}");
    }
}

/// Each number of the page has a part right before it, and one right behind it
#[test]
fn limits_are_where_the_page_says() {
    assert_programs(LIMITS, 0);
    assert_commands(LIMITS);
    assert_links(LIMITS);

    let block = |x: &str, y: &str, z: &str| {
        format!("box(width: {x}, depth: {y}, height: {z}, center: (0mm, 0mm, {z} / 2))?")
    };
    // a ball or bar that starts at another height
    let above = |x: &str, y: &str, z: &str, from: &str| {
        format!("{}.moved((0mm, 0mm, {from}))?", block(x, y, z))
    };
    let post = |side: &str, height: &str| block(side, side, height);
    let cone = |degrees: &str| {
        let top = format!("10mm + 20mm * tan(90deg - {degrees})");
        format!("cone(bottom: 10mm, top: {top}, height: 20mm, at: (0mm, 0mm, 0mm))?")
    };
    // a wall on a plate, and one that starts on the bed
    let rib = |wide: &str| format!("a.join({})?", above("30mm", wide, "6mm", "4mm"));
    let on_bed = |wide: &str| {
        let round = "cylinder(radius: 8mm, height: 5mm, at: (0mm, 0mm, 0mm))?";
        format!("{round}.join({})?", block("40mm", wide, "3mm"))
    };
    // a ledge at one side of a block, so long and so far out
    let ledge = |long: &str, out: &str| {
        let ledge = format!(
            "box(width: {long}, depth: 5mm + {out}, height: 5mm, center: (0mm, 10mm + {out} / 2, 9mm))?"
        );
        format!("{}.join({ledge})?", block("25mm", "25mm", "10mm"))
    };
    let roof = |wide: &str| {
        format!(
            "{}.cut({})?",
            block("50mm", "30mm", "20mm"),
            above(wide, "32mm", "12mm", "-1mm")
        )
    };
    let hole = |across: &str| {
        let hole = format!(
            "cylinder_along(radius: {across} / 2, from: (0mm, -11mm, 10mm), to: (0mm, 11mm, 10mm))?"
        );
        format!("{}.cut({hole})?", post("20mm", "20mm"))
    };
    let round_foot = |radius: &str| {
        let block = block("40mm", "30mm", "10mm");
        format!("{block}.fillet(edges().beside(faces().facing(-Z)), radius: {radius})?")
    };
    // a weight far beside a foot that is wide enough by itself
    let leaning = |height: &str| {
        let arm = format!(
            "box(width: 60mm, depth: 12mm, height: 5mm, center: (30mm, 0mm, {height} - 2.5mm))?"
        );
        format!("{}.join({arm})?", post("12mm", height))
    };
    let feet = |side: &str| {
        let foot = block(side, side, "2mm");
        format!("{foot}.join({})?", above("8mm", "8mm", "4mm", "1mm"))
    };
    let hollow = |high: &str| {
        format!(
            "{}.cut({})?",
            post("20mm", "20mm"),
            above("10mm", "10mm", high, "5mm")
        )
    };

    let cases = [
        ("overhang", cone("40.1deg"), cone("39.9deg")),
        ("overhang", roof("20mm"), roof("20.1mm")),
        ("overhang", ledge("25mm", "0.6mm"), ledge("25mm", "0.62mm")),
        ("overhang", ledge("10mm", "1mm"), ledge("10mm", "1.02mm")),
        ("overhang", ledge("10mm", "1mm"), ledge("10.1mm", "1mm")),
        ("overhang", hole("8.5mm"), hole("9mm")),
        ("overhang", round_foot("2mm"), round_foot("3mm")),
        ("body-width", rib("0.51mm"), rib("0.49mm")),
        ("body-width", on_bed("0.56mm"), on_bed("0.54mm")),
        ("foot", post("5mm", "25mm"), post("4.9mm", "25mm")),
        ("foot", post("10mm", "50mm"), post("9.9mm", "50mm")),
        ("foot", post("15mm", "130mm"), post("14.8mm", "130mm")),
        ("foot", leaning("25mm"), leaning("26mm")),
        ("hollows", hollow("20mm"), hollow("10mm")),
    ];
    for_each(&cases, |(id, fine, warned)| {
        assert_eq!(judged(fine, id), "holds", "{fine}");
        assert_eq!(judged(warned, id), "warning", "{warned}");
    });

    let refused = [
        ("contact", feet("3.2mm"), feet("3.1mm")),
        (
            "bed",
            block("256mm", "10mm", "9mm"),
            block("257mm", "10mm", "9mm"),
        ),
        // from corner to corner the bed has 362 mm
        (
            "bed",
            block("9mm", "256mm", "9mm"),
            block("340mm", "9mm", "9mm"),
        ),
        (
            "bodies",
            format!("a.join({})?", above("9mm", "9mm", "9mm", "5mm")),
            format!("a.join({})?", above("9mm", "9mm", "9mm", "5.1mm")),
        ),
    ];
    for_each(&refused, |(id, fine, fails)| {
        assert_eq!(judged(fine, id), "holds", "{fine}");
        assert_eq!(judged(fails, id), "fails", "{fails}");
    });
}

/// What the check of this name says about a shape
fn judged(shape: &str, id: &str) -> &'static str {
    let (exit, text) = on_a_plate(&format!("let b = {shape}"));
    let name = format!(" {id}:p: ");
    let line = text.lines().find(|line| line.contains(&name));
    let line = line.unwrap_or_else(|| panic!("{shape} has no {id}: {text}"));
    match (exit, line.starts_with("holds "), line.starts_with("warns ")) {
        (0, true, false) => "holds",
        (0, false, true) => "warning",
        (1, false, false) => "fails",
        _ => panic!("{shape}: {text}"),
    }
}

/// Two parts with a gap, and the ends of what a run and a design may take
#[test]
fn limits_knows_what_stops_a_design() {
    let two = |gap: &str, fit: &str| {
        asked(&format!(
            "let block = box(width, depth: 9mm, height: 9mm, center: (0mm, 0mm, 4.5mm))?
            let (a, b) = (part(\"a\", block)?, part(\"b\", block.moved((width + {gap}, 0mm, 0mm))?)?)
            design(parts: [a, b], {fit})"
        ))
    };
    let asks = "fits: [clearance(a, b, 0.2mm)?]";
    for (gap, is_right) in [
        ("0.185mm", true),
        ("0.215mm", true),
        ("0.175mm", false),
        ("0.225mm", false),
    ] {
        let (exit, text) = two(gap, asks);
        assert_eq!(exit == 0, is_right, "{gap}: {text}");
        assert_eq!(text.contains("\nfails clearance:a+b"), !is_right, "{text}");
    }
    let (exit, text) = two("-1mm", "fits: []");
    assert!(exit == 1 && text.contains("\nfails overlap:a+b"), "{text}");

    let limits = bloodcad_lang::Limits::default();
    assert_eq!(limits.time.as_secs(), 120);
    assert_eq!(
        (limits.triangles, limits.memory),
        (4_000_000, 4_000_000_000)
    );

    let plate = "let a = box(width, depth: 9mm, height: 9mm, center: (0mm, 0mm, 4.5mm))?";
    let many = |count: usize| {
        asked(&format!(
            "{plate}\ndesign(parts: for i in 1..={count} {{ part(\"p{{i}}\", a.moved((0mm, 10mm * i, 0mm))?, plate: i)? }})"
        ))
    };
    let (exit, text) = many(36);
    assert_eq!(exit, 0, "{text}");
    let (exit, text) = many(37);
    assert!(exit == 1 && text.contains("36"), "{text}");
}

/// What nobody warns about, and how the model takes an overhang that is fine
#[test]
fn limits_says_what_passes() {
    let floor =
        "let b = a.cut(box(width: 20mm, depth: 20mm, height: 5mm, center: (0mm, 0mm, 2.6mm))?)?";
    let (exit, text) = on_a_plate(floor);
    assert!(exit == 0 && !text.contains("warning"), "{text}");

    let bridge = |reach: &str| {
        asked(&format!(
            "let a = box(width: width + 10mm, depth: 40mm, height: 20mm, center: (0mm, 0mm, 10mm))?
            let b = a.cut(box(width: 26mm, depth: 42mm, height: 24mm, center: (0mm, 0mm, 0mm))?)?
            design(parts: [part(\"rail\", b{reach})?])"
        ))
    };
    for (reach, is_right) in [
        ("most_reach: 12.9mm", false),
        ("most_reach: 13mm", true),
        ("most_overhang: 1039mm2", false),
        ("most_overhang: 1041mm2", true),
    ] {
        let (exit, text) = bridge(&format!(", {reach}"));
        assert_eq!(exit == 0, is_right, "{reach}: {text}");
        assert_eq!(text.contains("\nfails overhang"), !is_right, "{text}");
        assert!(!text.contains("warning:"), "{text}");
    }
    let (exit, text) = bridge("");
    assert!(exit == 0 && text.contains("warning:"), "{text}");

    // facets of a round part are inside of it, by up to 0.01 mm
    let (exit, text) = on_a_plate(
        "let b = cylinder(radius: 20mm, height: 10mm, at: (0mm, 0mm, 0mm))?
        let share = b.volume() / (3.14159265 * 20mm * 20mm * 10mm)
        ensure(share < 1 && share > 0.999, \"another share\")?",
    );
    assert_eq!(exit, 0, "{text}");
}

/// A model whose `build` has these lines
fn model(lines: &str) -> String {
    let start = "//! An example\n\n/// Along x\ninput width: Length = 40mm in 20mm..=80mm\n";
    format!("{start}\nfn build() -> Result<Design> {{\n{lines}\n}}\n")
}

/// The exit code for these lines, and what they print
fn asked(lines: &str) -> (i32, String) {
    let folder = Folder::new();
    folder.write("example.bcad", model(lines).as_bytes());
    folder.run(["check", "example.bcad"])
}

/// A plate as `a`, some lines that make `b` of it, and the part
fn on_a_plate(lines: &str) -> (i32, String) {
    asked(&format!(
        "let a = box(width, depth: 30mm, height: 5mm, center: (0mm, 0mm, 2.5mm))?\n{lines}\ndesign(parts: [part(\"p\", b)?])"
    ))
}

#[test]
fn the_traps_of_quick_are_there() {
    let refused = [
        (
            "let b = box(width, depth: 30, height: 5mm, center: (0mm, 0mm, 0mm))?",
            "hint: write `30mm`",
        ),
        (
            "let b = cylinder(diameter: 8mm, height: 5mm, at: (0mm, 0mm, 0mm))?",
            "hint: write `radius:`, with half of the diameter",
        ),
        (
            "let b = box(40mm, 30mm, 5mm)?",
            "hint: write `width: 40mm, depth: 30mm, height: 5mm`",
        ),
        (
            "let b = box(width, depth: 30mm, height: 5mm)?",
            "`box` needs `center`",
        ),
        (
            "let b = cylinder(radius: 4mm, height: 5mm)?",
            "`cylinder` needs `at`",
        ),
        (
            "let b = cone(bottom: 4mm, top: 2mm, height: 5mm)?",
            "`cone` needs `at`",
        ),
        (
            "let depth = 20mm\nlet b = rectangle(width, depth)?.extrude(5mm)?",
            "error[unnamed_argument]",
        ),
        ("let b = a\nb.moved((0mm, 0mm, 1mm))?", "error["),
        // a little apart, and side by side with one common edge
        (
            "let b = a.join(a.moved((0mm, 0mm, 5.1mm))?)?",
            "fails bodies:p: 2",
        ),
        (
            "let b = a.join(a.moved((width, 0mm, 5mm))?)?",
            "fails bodies:p: 2",
        ),
    ];
    for (lines, says) in refused {
        let (exit, text) = on_a_plate(lines);
        assert_eq!(exit, 1, "{lines}: {text}");
        assert!(text.contains(says), "{lines}: {text}");
    }
}

#[test]
fn a_trap_without_an_error_does_what_quick_says() {
    let plate = "volume 6000mm3";
    // the shape outside of the loop stays, with a warning
    let hole = "b.drill(at: (x, 0mm, 5mm), way: -Z, radius: 2mm)?";
    let (exit, text) = on_a_plate(&format!(
        "let b = a\nfor x in [-9mm, 9mm] {{\nlet b = {hole}\n}}"
    ));
    assert_eq!(exit, 0, "{text}");
    assert!(
        text.contains(plate) && text.contains("warning[unused_binding]"),
        "{text}"
    );

    // no word about a cutter that misses, or one that leaves a skin
    let (exit, text) = on_a_plate("let b = a.cut(a.moved((90mm, 0mm, 0mm))?)?");
    assert!(
        exit == 0 && text.contains(plate) && !text.contains("warning"),
        "{text}"
    );
    let skin = "let b = a.cut(cylinder(radius: 2mm, height: 4.9mm, at: (0mm, 0mm, 0mm))?)?";
    let (exit, text) = on_a_plate(&format!("{skin}\nensure(b.bounds() == a.bounds(), \"\")?"));
    assert!(exit != 0, "{text}");
    let (exit, text) = on_a_plate(skin);
    assert!(exit == 0 && !text.contains("warning"), "{text}");

    // a drawing on `FRONT` grows toward -y, and the rim of a hole is an edge beside the top
    let front = "let b = circle(radius: 5mm)?.extrude(10mm, on: FRONT)?
        ensure(b.bounds().low().y == -10mm && b.bounds().high().y == 0mm, \"it grows elsewhere\")?
        let top = edges().beside(faces().facing(Z))
        let drilled = a.drill(at: (0mm, 0mm, 5mm), way: -Z, radius: 2mm)?
        ensure(a.edges(top)?.len() == 4 && drilled.edges(top)?.len() == 5, \"other edges\")?
        let b = a";
    let (exit, text) = on_a_plate(front);
    assert_eq!(exit, 0, "{text}");
}
