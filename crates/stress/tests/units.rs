//! Parts whose files are in meters, cut after reading

use std::fmt::Write as _;
use std::io::{Cursor, Write as _};

use feruscad_files::{
    FileUnit, PartName, RoundFaces, StepChild, StepGroup, StepPart, read_obj, read_step, read_stl,
    read_threemf, write_step,
};
use feruscad_kernel::trig::sin_cos;
use feruscad_kernel::{
    BoxPosition, Id, Loop, Placement, Profile, Resize, Solid, Tolerance, V3, block, extrude, v2, v3,
};
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

const METER: f64 = 1000.0;

/// A round side with points at even steps, in mm
#[derive(Clone, Copy, Debug)]
struct Round {
    radius: f64,
    apart: f64,
}

impl Round {
    /// 2 mm of a disc without the middle, whose round side is as long as its radius, or less with
    /// more than 2,000 points. Sizes are `unit` times smaller than they should be
    fn part(self, unit: f64) -> Solid {
        let count = self.count();
        let round = (0..=count).map(|i| self.at(i) * unit.recip());
        let points: Vec<_> = round.map(|p| v2(p.x, p.y)).chain([v2(0.0, 0.0)]).collect();
        let outline = Profile::new(Loop::polygon(&points).unwrap()).unwrap();
        extrude(&outline, 2.0 / unit, Tolerance::STANDARD).unwrap()
    }

    fn count(self) -> usize {
        ((self.radius / self.apart) as usize).min(2000)
    }

    fn at(self, i: usize) -> V3 {
        let (s, c) = sin_cos(i as f64 * self.apart / self.radius);
        v3(c, s, 0.0) * self.radius
    }

    /// A block over the last corner, which takes off a tenth of the round side and half of the height
    fn tool(self, unit: f64) -> Solid {
        let end = self.at(self.count());
        let wide = 0.2 * self.apart * self.count() as f64;
        let at = v3(end.x, end.y, 2.0) * unit.recip();
        block(v3(wide, wide, 2.0) * unit.recip(), BoxPosition::Center(at)).unwrap()
    }

    /// How far the wall of the round side lies inside of it at most, in the middle of its edges
    fn flattened(self, s: &Solid) -> f64 {
        let off = |p: V3| self.radius - v3(p.x, p.y, 0.0).len();
        s.places()
            // flat faces have edges from one place of the round side to another too
            .filter(|t| t.iter().any(|p| (p.z - t[0].z).abs() > 1e-3))
            .filter(|t| t.iter().all(|&p| off(p) < 1e-3))
            .flat_map(|[a, b, c]| [(a, b), (b, c), (c, a)])
            .map(|(a, b)| off((a + b) * 0.5))
            .fold(0.0, f64::max)
    }

    /// What a cut takes besides what the tool shares with the part, in cubic mm
    fn lost(self, part: &Solid) -> (Solid, f64) {
        let tool = self.tool(1.0);
        let made = part.cut(&tool).unwrap();
        let shared = part.intersect(&tool).unwrap();
        let lost = part.volume() - made.volume() - shared.volume();
        (made, lost)
    }
}

/// The points of a solid in meters
fn meters(s: &Solid) -> impl Iterator<Item = V3> {
    s.points().iter().map(|&p| p * METER.recip())
}

fn corners(s: &Solid) -> Vec<[usize; 3]> {
    let rows: Vec<usize> = s.corners().iter().map(|c| c.row()).collect();
    rows.as_chunks().0.to_vec()
}

fn stl(s: &Solid) -> Solid {
    let mut file = vec![0; 80];
    file.extend((s.triangle_count() as u32).to_le_bytes());
    for places in s.places() {
        file.extend([0; 12]);
        let numbers = places.iter().flat_map(|&p| [p.x, p.y, p.z]);
        file.extend(numbers.flat_map(|x| ((x / METER) as f32).to_le_bytes()));
        file.extend([0; 2]);
    }
    let mesh = read_stl(&file, FileUnit::Meter).unwrap();
    mesh.to_solid().unwrap()
}

fn obj(s: &Solid) -> Solid {
    let mut file = String::new();
    for p in meters(s) {
        writeln!(file, "v {} {} {}", p.x, p.y, p.z).unwrap();
    }
    for [a, b, c] in corners(s) {
        writeln!(file, "f {} {} {}", a + 1, b + 1, c + 1).unwrap();
    }
    let [part] = <[_; 1]>::try_from(read_obj(file.as_bytes(), FileUnit::Meter).unwrap()).unwrap();
    part.mesh.to_solid().unwrap()
}

fn threemf(s: &Solid) -> Solid {
    let mut model = String::from(concat!(
        r#"<?xml version="1.0"?><model unit="meter" "#,
        r#"xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02">"#,
        r#"<resources><object id="1" type="model"><mesh><vertices>"#
    ));
    for p in meters(s) {
        write!(model, r#"<vertex x="{}" y="{}" z="{}"/>"#, p.x, p.y, p.z).unwrap();
    }
    model += "</vertices><triangles>";
    for [a, b, c] in corners(s) {
        write!(model, r#"<triangle v1="{a}" v2="{b}" v3="{c}"/>"#).unwrap();
    }
    model +=
        r#"</triangles></mesh></object></resources><build><item objectid="1"/></build></model>"#;
    let rels = concat!(
        r#"<Relationships><Relationship Id="a" "#,
        r#"Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel" "#,
        r#"Target="/3D/3dmodel.model"/></Relationships>"#
    );
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, text) in [("_rels/.rels", rels), ("3D/3dmodel.model", &model)] {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    let file = read_threemf(&zip.finish().unwrap().into_inner()).unwrap();
    file.parts[0].mesh.mesh().clone().to_solid().unwrap()
}

fn step(s: &Solid) -> Solid {
    let shape = s.painted();
    let name = PartName::default();
    let children = vec![StepChild::Part(StepPart {
        name: name.clone(),
        shape: &shape,
        places: vec![Placement::STILL],
    })];
    let file = write_step(&StepGroup { name, children }, RoundFaces::Facets).unwrap();
    let millimeters = "SI_UNIT(.MILLI.,.METRE.)";
    assert!(file.text().contains(millimeters));
    let text = file.text().replace(millimeters, "SI_UNIT($,.METRE.)");
    // all faces are flat, so nothing but the places of points has a length
    let mut parts = text.split("CARTESIAN_POINT('',(");
    let mut out = parts.next().unwrap().to_owned();
    for part in parts {
        let (place, rest) = part.split_once(')').unwrap();
        let place: Vec<String> = place
            .split(',')
            .map(|x| format!("{:.15}", x.parse::<f64>().unwrap() / METER))
            .collect();
        write!(out, "CARTESIAN_POINT('',({}){rest}", place.join(",")).unwrap();
    }
    let model = read_step(out.as_bytes(), Tolerance::STANDARD).unwrap();
    model.bodies[0].solid().unwrap().clone()
}

#[test]
fn a_file_in_meters_is_cut_like_one_in_millimeters() {
    let round = Round {
        radius: 25.0,
        apart: 0.015,
    };
    let part = round.part(1.0);
    for (format, read) in [
        ("STL", stl(&part)),
        ("OBJ", obj(&part)),
        ("3MF", threemf(&part)),
        ("STEP", step(&part)),
    ] {
        assert!((read.volume() - part.volume()).abs() < 1e-3, "{format}");
        assert_eq!(read.points().len(), part.points().len(), "{format}");
        let (made, lost) = round.lost(&read);
        assert!(
            round.flattened(&made) < 1e-5,
            "{format}: {}",
            round.flattened(&made)
        );
        assert!(lost.abs() < 1e-5, "{format}: {lost}");
    }
}

/// Meters taken for millimeters, a cut, and only then the right size
fn scaled_late(round: Round) -> f64 {
    let made = round.part(METER).cut(&round.tool(METER)).unwrap();
    let size = made.bounds().size().x * METER;
    round.flattened(&made.resized(Resize::x(size).in_proportion()).unwrap())
}

#[test]
fn a_cut_at_a_thousandth_of_the_size_flattens_round_sides() {
    let off = |radius: f64, apart: f64| scaled_late(Round { radius, apart });
    // points closer than a speck (0.02 mm once resized) still flatten by about a speck, while the
    // two-speck drift cap keeps runs of short edges from walking farther away
    let close = [
        (1.0, 0.015),
        (2.5, 0.015),
        (2.5, 0.019),
        (10.0, 0.015),
        (25.0, 0.019),
    ];
    let worst = close
        .map(|(r, a)| off(r, a))
        .into_iter()
        .fold(0.0, f64::max);
    assert!(worst > 0.01 && worst < 0.05, "{worst}");
    // with all others it stays at a speck or two
    let wide = [(2.5, 0.0201), (10.0, 0.0201), (25.0, 0.03), (25.0, 0.05)];
    let worst = wide.map(|(r, a)| off(r, a)).into_iter().fold(0.0, f64::max);
    assert!(worst < 0.05, "{worst}");
}
