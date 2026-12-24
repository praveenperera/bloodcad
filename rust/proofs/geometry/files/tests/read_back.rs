//! Whether all files of a design hold the same triangles, and how far those are from what was modeled

use std::collections::BTreeMap;

use bloodcad::{
    Design, Direction, Exceptions, File, Move, Part, Printer, Solid, Verdict, degrees, mm,
};
use bloodcad_check::{Limits, NamedMesh, read_bytes};
use bloodcad_proofs_files::{block, body, rod};

/// Two bodies that share a face, one with a bore and one with a slanted side. The first has its low
/// corner at `at`
fn bodies(at: f64) -> [Solid; 2] {
    let one = block([20.0, 15.0, 8.0], [0.0; 3]);
    let one = one
        .cut(&rod(3.3, 30.0, [7.1, 6.3, -5.0], Direction::Z))
        .unwrap();
    let two = block([20.0, 9.0, 5.0], [0.0, 15.0, 0.0]);
    let tilted = block([40.0, 40.0, 40.0], [0.0, 0.0, 0.0])
        .moved(Move::turn(degrees(33.0), Direction::Y).then(Move::shift((
            mm(9.0),
            mm(0.0),
            mm(2.0),
        ))))
        .unwrap();
    let two = two.cut(&tilted).unwrap();
    [one, two].map(|s| {
        s.moved(Move::shift((mm(at), mm(at / 7.0), mm(0.0))))
            .unwrap()
    })
}

fn files_of(part: Part) -> Vec<File> {
    let design =
        || Design::new(&Printer::unmeasured(), vec![part.clone()], vec![], vec![]).unwrap();
    let open = match design().verify(&Exceptions::none()) {
        Ok(_) => Vec::new(),
        Err(r) => r
            .report
            .answers
            .iter()
            .filter(|a| a.verdict != Verdict::Holds)
            .map(|a| a.id())
            .collect(),
    };
    design()
        .verify(&Exceptions::named(open))
        .unwrap()
        .files()
        .unwrap()
}

fn read(files: &[File], path: &str) -> Vec<NamedMesh> {
    let file = files.iter().find(|f| f.path() == path);
    let file = file.unwrap_or_else(|| {
        panic!(
            "{path} is not in {:?}",
            files.iter().map(File::path).collect::<Vec<_>>()
        )
    });
    read_bytes(file.bytes(), path, &Limits::USUAL).unwrap()
}

/// Each triangle of a mesh by its middle from the middle of the box, on a raster of `step` mm
fn faces(m: &NamedMesh) -> Vec<[f64; 9]> {
    let faces = m.mesh.faces();
    let mut all: Vec<[f64; 9]> = faces
        .map(|t| {
            let [a, b, c] = t.map(|p| [p.x, p.y, p.z]);
            // any of the three corners may come first
            let first = [[a, b, c], [b, c, a], [c, a, b]];
            let least = first
                .into_iter()
                .min_by(|x, y| x.partial_cmp(y).unwrap())
                .unwrap();
            std::array::from_fn(|i| least[i / 3][i % 3])
        })
        .collect();
    all.sort_by(|x, y| x.partial_cmp(y).unwrap());
    all
}

#[test]
fn the_parts_of_a_3mf_file_are_those_of_the_stl_files() {
    let mut told = BTreeMap::new();
    for at in [0.0, 100.0, 1000.0, 30_000.0, 99_000.0] {
        let [one, two] = bodies(at);
        let made = [body("one", &one, 1), body("two", &two, 2)];
        let turn = Move::turn(degrees(28.0), Direction::Z);
        let part = Part::of_bodies("pair", made.to_vec())
            .unwrap()
            .with_place(turn)
            .unwrap();
        let files = files_of(part);
        let paths: Vec<&str> = files.iter().map(File::path).collect();
        let package = paths
            .iter()
            .find(|p| p.starts_with("plate") || p.ends_with(".3mf"))
            .unwrap();
        let placed = read(&files, package);
        assert_eq!(placed.len(), 2, "{paths:?}");
        for (solid, name) in [(&one, "one"), (&two, "two")] {
            let stl = read(&files, &format!("parts/pair.{name}.stl")).remove(0);
            let there = placed.iter().find(|m| m.name == name).unwrap();
            let (a, b) = (faces(&stl), faces(there));
            assert_eq!(a.len(), b.len());
            // the plate moves all points alike, so what is left of the difference is the text
            let by: [f64; 3] = std::array::from_fn(|k| b[0][k] - a[0][k]);
            let far = a
                .iter()
                .zip(&b)
                .flat_map(|(a, b)| (0..9).map(|i| (b[i] - a[i] - by[i % 3]).abs()));
            let far = far.fold(0.0, f64::max);
            let step = f64::from((at.max(16.0) as f32).next_up() - at.max(16.0) as f32);
            assert!(far <= 2.0 * step, "{name} at {at}: {far} is over {step}");
            // what was modeled against what the file holds
            let size = stl.mesh.bounds();
            let made = solid.kernel().bounds();
            let off = (size.high.x - size.low.x) - (made.high.x - made.low.x);
            assert!(off.abs() <= step, "{name} at {at} is {off} wider");
            let volume = stl.mesh.report().sum;
            told.insert(
                (at as i64, name),
                (volume - solid.kernel().volume(), solid.kernel().volume()),
            );
        }
    }
    for ((at, name), (off, whole)) in told {
        println!("{name} at {at}: {off:.6} of {whole:.3} mm3");
    }
}
