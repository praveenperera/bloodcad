//! `parts.json` and the files beside it

use std::fs;
use std::path::PathBuf;

use feruscad_kernel::Affine;
use tempfile::TempDir;

use super::super::disk::hash;
use super::super::manifest::{RawBody, Room, read_body};
use super::super::mesh::Traced;
use super::super::save::{Leftovers, save};
use super::model::{asked, colored, dice, helped};
use super::{
    BLOCK, Body, Mesh, Pose, Project, between, block, corners, id, moved, of_bodies, part, paths,
    plate, pose, project, said, sample, two, v3,
};
use crate::{Loop, Point2, mm};

/// A folder with the files of a project, and the text of its list
struct Folder {
    base: TempDir,
    good: String,
}

impl Folder {
    fn of(project: &Project) -> Self {
        let base = TempDir::new().unwrap();
        let files = project.parts_files().unwrap();
        save(&base.path().join("in"), &files, Leftovers::Keep).unwrap();
        let good = fs::read_to_string(base.path().join("in/parts.json")).unwrap();
        Self { base, good }
    }

    fn path(&self, inner: &str) -> PathBuf {
        self.base.path().join("in").join(inner)
    }

    fn read(&self) -> crate::Result<Project> {
        Project::read(&self.path("parts.json"))
    }

    /// What the reader says about the list with one change, with `$list` for its path
    fn said_with(&self, from: &str, to: &str) -> String {
        assert!(self.good.contains(from), "no {from}");
        self.said_of(self.good.replace(from, to).as_bytes())
    }

    fn said_of(&self, list: &[u8]) -> String {
        let path = self.path("parts.json");
        fs::write(&path, list).unwrap();
        said(self.read()).replace(path.to_str().unwrap(), "$list")
    }
}

fn starts(found: &str, wanted: &str) {
    assert!(found.starts_with(wanted), "{found}\nin place of {wanted}");
}

#[test]
fn parts_json_reads_back_as_the_same_project() {
    for project in [sample(80.0), colored(), dice().unwrap(), helped()] {
        let folder = Folder::of(&project);
        let back = folder.read().unwrap();
        assert_eq!(back.name(), project.name());
        let made = |p: &Project| (p.threemf_files().unwrap(), p.parts_files().unwrap());
        assert_eq!(made(&back), made(&project));
        assert!(!folder.good.contains("null"));
    }
    let files = sample(80.0).parts_files().unwrap();
    assert_eq!(
        paths(&files),
        [
            "parts/base.stl",
            "parts/lid.stl",
            "parts/pin-left.stl",
            "assembled/base.stl",
            "assembled/lid.stl",
            "assembled/pin-left.stl",
            "parts.json"
        ]
    );
}

#[test]
fn the_folder_also_has_every_part_where_it_goes_in_the_finished_object() {
    // a plate that prints flat and stands upright later, 7 mm to the side: x stays, y goes up and z
    // goes to the front
    let upright = pose(Affine::turn_x(90.0))
        .then(moved(7.0, 0.0, 0.0))
        .unwrap();
    let body = |name, low, high| Body::new(id(name), between(low, high), None, None);
    let bodies = vec![
        body("low", v3(0.0, 0.0, 0.0), v3(20.0, 30.0, 2.0)),
        body("high", v3(0.0, 0.0, 2.0), v3(20.0, 30.0, 3.0)),
    ];
    let parts = vec![
        of_bodies("plate", bodies, Pose::STILL, upright).unwrap(),
        part("foot", block(4.0, 4.0, 5.0), moved(50.0, 0.0, 0.0)).unwrap(),
    ];
    let project = project("stand", (256.0, 256.0), vec![plate("all", parts)]);
    let files = project.unwrap().parts_files().unwrap();
    let assembled = [
        "assembled/plate.low.stl",
        "assembled/plate.high.stl",
        "assembled/foot.stl",
    ];
    assert_eq!(
        paths(&files),
        [
            &[
                "parts/plate.low.stl",
                "parts/plate.high.stl",
                "parts/foot.stl"
            ],
            &assembled[..],
            &["parts.json"]
        ]
        .concat()
    );
    let boxes = [
        (v3(7.0, -2.0, 0.0), v3(27.0, 0.0, 30.0)),
        (v3(7.0, -3.0, 0.0), v3(27.0, -2.0, 30.0)),
        (v3(-2.0, -2.0, 0.0), v3(2.0, 2.0, 5.0)),
    ];
    for (file, (low, high)) in files[3..].iter().zip(boxes) {
        let mesh = Traced::read_stl(file.bytes()).unwrap().mesh;
        let found = mesh.bounds();
        assert!(found.low.distance_to(low) < 1e-5 && found.high.distance_to(high) < 1e-5);
        // facing outward still, so not mirrored
        let size = high - low;
        assert!((mesh.volume() - size.x * size.y * size.z).abs() < 1e-3);
    }
    let list = str::from_utf8(files[6].bytes()).unwrap();
    for path in assembled {
        assert!(list.contains(&format!("\"assembled_mesh\": \"{path}\"")));
    }
}

#[test]
fn a_part_with_a_tiny_step_can_go_far_from_the_origin_in_the_finished_object() {
    // 40 x 20 mm and 10 mm high, with a step of 0.0001 mm in its top. At 1000 mm the numbers of a
    // file are 0.00006 mm apart, so rounding can turn the low triangles of the step any way
    let high = 10.0001;
    let side = [
        (0.0, 0.0),
        (40.0, 0.0),
        (40.0, 10.0),
        (20.0, 10.0),
        (20.0, high),
        (0.0, high),
    ];
    let side = side.map(|(x, y)| Point2::new(mm(x), mm(y)));
    let solid = Loop::polygon(&side).unwrap().extrude(mm(20.0)).unwrap();
    for turn in [9.7, 97.0, 184.3] {
        let there = Affine::turn_x(turn)
            .then(Affine::turn_z(turn / 2.0))
            .then(Affine::shift(v3(1000.0, 0.0, 0.0)));
        let body = Body::new(id("step"), Mesh::of(solid.kernel()).unwrap(), None, None);
        let part = of_bodies("step", vec![body], Pose::STILL, pose(there)).unwrap();
        let project = project("far", (256.0, 256.0), vec![plate("all", vec![part])]);
        let files = project.unwrap().parts_files().unwrap();
        assert_eq!(files[1].path(), "assembled/step.stl");
        let placed = Traced::read_stl(files[1].bytes()).unwrap().mesh;
        assert!((placed.volume() - 8000.0).abs() < 0.2);
    }
}

#[test]
fn a_broken_list_is_refused_with_the_place_of_the_problem() {
    let folder = Folder::of(&sample(80.0));
    let pin = "part \"pin-left\"";
    let digest = hash(&fs::read(folder.path("parts/pin-left.stl")).unwrap());
    let secret = folder.path("../secret.stl");
    fs::copy(folder.path("parts/pin-left.stl"), &secret).unwrap();
    std::os::unix::fs::symlink(&secret, folder.path("parts/link.stl")).unwrap();
    let mesh = "\"parts/pin-left.stl\"";
    let name = "\"id\": \"pin-left\"";
    let of_pin = |rest: &str| format!("{pin}: {rest}");
    for (from, to, wanted) in [
        (
            "printable-parts",
            "other",
            "$list: its format is \"other\" in place of \"printable-parts\"".into(),
        ),
        (
            "\"version\": 1",
            "\"version\": 2",
            "$list: its version is 2, and only 1 is supported".into(),
        ),
        (
            "\"mm\"",
            "\"inch\"",
            "$list: its unit is \"inch\" in place of \"mm\"".into(),
        ),
        (
            "\"bed_mm\"",
            "\"bed\"",
            "$list: it is not such a list: missing field `bed_mm`".into(),
        ),
        (
            "\"width\": 256.0",
            "\"width\": \"wide\"",
            "$list: it is not such a list: invalid type: string \"wide\", expected f64 at line 7"
                .into(),
        ),
        (
            "\"width\": 256.0",
            "\"width\": 0",
            "bed: its width and depth must be above 0 mm".into(),
        ),
        (name, "\"id\": \"Pin\"", "part \"Pin\": an id has ".into()),
        (
            name,
            "\"id\": \"lid\"",
            "part \"lid\": the id is used twice".into(),
        ),
        (
            name,
            "\"id\": \"pin\"",
            of_pin("plate 2 names it, but it is not in the list of parts"),
        ),
        (
            mesh,
            "\"parts/none.stl\"",
            of_pin("parts/none.stl: could not read it: it does not exist"),
        ),
        (
            mesh,
            "\"../secret.stl\"",
            of_pin("\"../secret.stl\" is not a plain path inside the folder of parts.json"),
        ),
        (
            mesh,
            "\"parts/link.stl\"",
            of_pin("parts/link.stl leads out of the folder of parts.json"),
        ),
        (mesh, "\"parts\"", of_pin("parts: it is not a file")),
        (
            &digest,
            "00",
            of_pin("parts/pin-left.stl does not have the stated sha256."),
        ),
        (
            "\"number\": 2",
            "\"number\": 3",
            "$list: plate 3 is listed where plate 2 belongs".into(),
        ),
        (
            "\"model\": \"box\"",
            "\"model\": \"plate-1\"",
            "project \"plate-1\": another file of the project has this name".into(),
        ),
        ("\"model\": \"box\",", "", "accepted".into()),
    ] {
        starts(&folder.said_with(from, to), &wanted);
    }
    // whole lists instead of one value
    let head = folder.good.split("\"plates\"").next().unwrap();
    let first = "{\"number\": 1, \"name\": \"a\", \"parts\": [\"base\", \"lid\"]}";
    let second = "{\"number\": 2, \"name\": \"b\", \"parts\": [\"lid\", \"pin-left\"]}";
    for (rest, wanted) in [
        ("]}".into(), "part \"base\": it is on no plate"),
        (
            format!("{first}]}}"),
            "part \"pin-left\": it is on no plate",
        ),
        (
            format!("{first}, {second}]}}"),
            "part \"lid\": it is on two plates",
        ),
        (String::new(), "$list: it is not such a list: "),
    ] {
        let list = format!("{head}\"plates\": [{rest}");
        starts(&folder.said_of(list.as_bytes()), wanted);
    }
    assert_eq!(
        folder.said_of(&[0x7b, 0xff]),
        "$list: byte 1 is not UTF-8 text"
    );
    let none = folder.path("none.json");
    assert_eq!(
        said(Project::read(&none)),
        format!("{}: could not read it: it does not exist", none.display())
    );
}

#[test]
fn a_list_keeps_bodies_and_filaments_and_refuses_broken_ones() {
    let project = colored();
    let files = project.parts_files().unwrap();
    assert_eq!(
        paths(&files[..4]),
        [
            "parts/badge.base.stl",
            "parts/badge.bar.stl",
            "parts/knob.stl",
            "parts/cap.stl"
        ]
    );
    let folder = Folder::of(&project);
    let either = "a part has either mesh and sha256, or bodies that have them";
    for (from, to, wanted) in [
        (
            "\"slot\": 2",
            "\"slot\": 40",
            "part \"cap\": slot 40: filament slots go from 1 to 32",
        ),
        (
            "#EE2222",
            "red",
            "part \"badge\", body \"bar\": color \"red\": a color looks like #1E90FF",
        ),
        (
            "\"id\": \"bar\"",
            "\"id\": \"base\"",
            "part \"badge\": two of its bodies are called \"base\"",
        ),
        (
            "\"id\": \"knob\",",
            "\"id\": \"knob\", \"bodies\": [],",
            &format!("part \"knob\": {either}"),
        ),
        (
            "\"mesh\": \"parts/knob.stl\",",
            "",
            &format!("part \"knob\": {either}"),
        ),
        (
            "\"mesh\": \"parts/badge.bar.stl\"",
            "\"mesh\": \"../bar.stl\"",
            "part \"badge\", body \"bar\": \"../bar.stl\" is not a plain path inside the folder of parts.json",
        ),
        (
            &hash(files[1].bytes()),
            &hash(files[0].bytes()),
            "part \"badge\", body \"bar\": parts/badge.bar.stl does not have the stated sha256",
        ),
        (
            "\"slot\": 3",
            "\"slot\": 1",
            "part \"badge\": slot 1 has another name or color in an earlier part",
        ),
    ] {
        starts(&folder.said_with(from, to), wanted);
    }
}

#[test]
fn a_list_refuses_faces_that_do_not_go_with_their_mesh() {
    // the top is triangle 2 and the next one, and the right side triangle 6 and the next one
    let folder = Folder::of(&dice().unwrap());
    let wrong = "part \"dice\": its lists of faces are empty, out of order or longer than its mesh";
    for (from, to, wanted) in [
        ("\"first\": 6", "\"first\": 11", wrong),
        ("\"first\": 6", "\"first\": 18446744073709551615", wrong),
        ("\"first\": 6", "\"first\": 3", wrong),
        ("\"count\": 2", "\"count\": 0", wrong),
        ("\"count\": 2", "\"count\": 5", wrong),
        (
            "\"color\": \"#EE2222\"",
            "\"other\": 1",
            "part \"dice\": a body with several filaments needs a color for each",
        ),
        (
            "\"slot\": 18",
            "\"slot\": 2",
            "part \"dice\": slot 2 has another name or color in an earlier part",
        ),
    ] {
        assert_eq!(folder.said_with(from, to), wanted, "{from} to {to}");
    }
}

#[test]
fn a_list_keeps_what_is_asked_for_around_a_part() {
    let folder = Folder::of(&helped());
    let back = folder.read().unwrap();
    let mut wanted = asked().map(|(extras, _)| extras).to_vec();
    wanted.push(wanted[0]);
    let found: Vec<_> = back.parts().map(|p| p.extras).collect();
    assert_eq!(found, wanted);
    for (from, to, wanted) in [
        (
            "\"from-bed\"",
            "\"yes\"",
            "part \"post-2\": supports is \"yes\" in place of everywhere, from-bed or off",
        ),
        (
            "\"auto\"",
            "\"width\"",
            "part \"post-4\": brim is auto or off, or it is width together with brim_mm",
        ),
        (
            "\"brim_mm\": 100",
            "\"brim_mm\": 101",
            "part \"post-6\": a brim is 0.5 to 100 mm wide. `Off` is for none",
        ),
    ] {
        assert_eq!(folder.said_with(from, to), wanted);
    }
}

#[test]
fn a_list_has_the_number_of_pieces_that_a_mesh_should_have() {
    let pair = two(corners(v3(20.0, 0.0, 0.0), v3(21.0, 1.0, 1.0)), &BLOCK).unwrap();
    let pieces = |count: usize| count.try_into().ok();
    let still = Pose::STILL;
    let hinge = Body::new(id("hinge"), pair.clone(), None, pieces(2));
    let base = between(v3(-9.0, 0.0, 0.0), v3(-1.0, 8.0, 3.0));
    let bodies = vec![
        Body::new(id("base"), base, None, None),
        Body::new(id("dots"), pair, None, pieces(2)),
    ];
    let parts = vec![
        of_bodies("hinge", vec![hinge], still, still).unwrap(),
        part("lid", block(8.0, 8.0, 3.0), moved(0.0, 20.0, 0.0)).unwrap(),
        of_bodies("sign", bodies, moved(0.0, 40.0, 0.0), still).unwrap(),
    ];
    let project = project("all", (256.0, 256.0), vec![plate("all", parts)]);
    let folder = Folder::of(&project.unwrap());
    // 1 is left out for a part with one mesh
    let count = |word| folder.good.matches(word).count();
    assert_eq!((count("\"pieces\": 2"), count("pieces")), (2, 2));
    let back = folder.read().unwrap();
    let found: Vec<Vec<_>> = back
        .parts()
        .map(|p| p.bodies().iter().map(|b| b.pieces).collect())
        .collect();
    assert_eq!(
        found,
        [vec![pieces(2)], vec![pieces(1)], vec![None, pieces(2)]]
    );
    assert_eq!(
        folder.said_with("\"pieces\": 2", "\"pieces\": 0"),
        "part \"hinge\": the mesh of its body \"hinge\" should have 0 pieces, and needs at least 1"
    );
    assert_eq!(
        folder.said_with("\"id\": \"sign\",", "\"id\": \"sign\", \"pieces\": 3,"),
        "part \"sign\": a part has either mesh and sha256, or bodies that have them"
    );
}

#[test]
fn files_that_would_be_refused_for_their_size_are_not_written() {
    // 1000 separate blocks per part, with the longest names
    let long = "b".repeat(59);
    let cube = |i: usize| {
        let low = v3((i % 32) as f64 * 2.0, (i / 32) as f64 * 2.0, 0.0);
        let mesh = between(low, low + v3(1.0, 1.0, 1.0));
        Body::new(id(&format!("{long}-{i}")), mesh, None, None)
    };
    let blocks: Vec<Body> = (0..1000).map(cube).collect();
    let one = of_bodies("a", blocks, Pose::STILL, Pose::STILL).unwrap();
    let parts = (0..12).map(|i| {
        let mut part = one.clone();
        part.id = id(&format!("{}-{i}", "a".repeat(60)));
        part
    });
    let project = project("many", (256.0, 256.0), vec![plate("one", parts.collect())]);
    starts(
        &said(project.unwrap().parts_files()),
        "project \"many\": its parts.json would have ",
    );
}

#[test]
fn the_triangles_of_a_mesh_are_counted_before_it_is_read() {
    let folder = TempDir::new().unwrap();
    // zeros in place of twelve triangles
    let mut bytes = vec![0; 84 + 50 * 12];
    bytes[80] = 12;
    fs::write(folder.path().join("a.stl"), &bytes).unwrap();
    let read = |left| {
        let mut room = Room(left);
        let list = format!(
            "{{\"id\": \"a\", \"mesh\": \"a.stl\", \"sha256\": \"{}\"}}",
            hash(&bytes)
        );
        let body: RawBody = serde_json::from_str(&list).unwrap();
        let read = read_body(folder.path(), "part \"a\"", body, &mut room);
        (said(read), room.0)
    };
    assert_eq!(
        read(11),
        (
            "mesh: its meshes have more than 5000000 triangles".into(),
            11
        )
    );
    assert_eq!(read(12), ("mesh: it has no triangles".into(), 0));
}
