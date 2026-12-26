//! A certificate written by hand, for parts written by hand, and every way to make it a wrong one

use std::fs;
use std::path::Path;
use std::process::Command;

use feruscad_check::{
    CertificateError, CertificateReport, ClaimVerdict, Flaw, Limits, check_certificate,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tempfile::TempDir;

type Triangles = Vec<[[f64; 3]; 3]>;

/// Half of the square root of two, which makes a way along both x and y 1 long
const SLANT: f64 = std::f64::consts::FRAC_1_SQRT_2;

/// What stands on an outline that runs around to the left, with the triangles of its floor
fn standing(outline: &[[f64; 2]], floor: &[[usize; 3]], z: [f64; 2]) -> Triangles {
    let at = |i: usize, z: f64| [outline[i][0], outline[i][1], z];
    let mut out: Triangles = Vec::new();
    for &[a, b, c] in floor {
        out.push([at(a, z[0]), at(c, z[0]), at(b, z[0])]);
        out.push([at(a, z[1]), at(b, z[1]), at(c, z[1])]);
    }
    for i in 0..outline.len() {
        let k = (i + 1) % outline.len();
        out.push([at(i, z[0]), at(k, z[0]), at(k, z[1])]);
        out.push([at(i, z[0]), at(k, z[1]), at(i, z[1])]);
    }
    out
}

fn brick(low: [f64; 3], high: [f64; 3]) -> Triangles {
    let ([x, y, _], [far_x, far_y, _]) = (low, high);
    let outline = [[x, y], [far_x, y], [far_x, far_y], [x, far_y]];
    standing(&outline, &[[0, 1, 2], [0, 2, 3]], [low[2], high[2]])
}

/// Two arms 1 mm thick and 4 mm long, one along x and one along y. What lies in the first arm comes
/// first, which is so many triangles
fn corner() -> (Triangles, usize) {
    let outline = [
        [0.0, 0.0],
        [4.0, 0.0],
        [4.0, 1.0],
        [1.0, 1.0],
        [1.0, 4.0],
        [0.0, 4.0],
        [0.0, 1.0],
    ];
    let floor = [[0, 1, 2], [0, 2, 3], [0, 3, 6], [6, 3, 4], [6, 4, 5]];
    let is_low = |t: &[[f64; 3]; 3]| t.iter().all(|p| p[1] <= 1.0);
    let (mut all, rest): (Triangles, Triangles) = standing(&outline, &floor, [0.0, 2.0])
        .into_iter()
        .partition(is_low);
    let count = all.len();
    all.extend(rest);
    (all, count)
}

fn stl(triangles: &Triangles) -> Vec<u8> {
    let mut out = vec![0; 80];
    out.extend((triangles.len() as u32).to_le_bytes());
    for t in triangles {
        out.extend([0; 12]);
        for x in t.as_flattened() {
            out.extend((*x as f32).to_le_bytes());
        }
        out.extend([0; 2]);
    }
    out
}

fn sum(data: &[u8]) -> String {
    let sum = Sha256::digest(data);
    sum.iter().map(|b| format!("{b:02x}")).collect()
}

const STILL: [f64; 12] = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0];

/// Parts called a, b and so on, which stay where their files have them, and claims about them
#[derive(Clone)]
struct Case {
    meshes: Vec<Vec<u8>>,
    list: Value,
    certificate: Value,
}

impl Case {
    fn new(shapes: &[Triangles], claims: &Value) -> Self {
        let meshes: Vec<Vec<u8>> = shapes.iter().map(stl).collect();
        let ids = ["a", "b", "c"];
        let listed = ids.iter().zip(&meshes).map(|(id, mesh)| {
            json!({
                "id": id, "mesh": format!("{id}.stl"), "sha256": sum(mesh),
                "print_transform": STILL, "assembly_transform": STILL,
            })
        });
        let known = ids.iter().zip(&meshes).map(|(id, mesh)| {
            json!({
                "id": id, "assembly_transform": STILL,
                "bodies": [{"id": id, "sha256": sum(mesh)}],
            })
        });
        Self {
            list: json!({
                "format": "printable-parts", "version": 1, "unit": "mm",
                "bed_mm": {"width": 40.0, "depth": 40.0},
                "parts": listed.collect::<Vec<_>>(),
                "plates": [],
            }),
            certificate: json!({
                "format": "feruscad-certificate", "version": 1, "unit": "mm",
                "parts": known.collect::<Vec<_>>(),
                "claims": claims,
            }),
            meshes,
        }
    }

    /// The same with another value at a place of the certificate
    fn with(&self, at: &str, to: Value) -> Self {
        let mut out = self.clone();
        *out.certificate.pointer_mut(at).expect("it is there") = to;
        out
    }

    /// The same without something at the end of a list of the certificate
    fn without_last(&self, at: &str) -> Self {
        let mut out = self.clone();
        let list = out.certificate.pointer_mut(at).expect("it is there");
        list.as_array_mut().expect("it is a list").pop();
        out
    }

    fn write(&self, folder: &Path) {
        for (id, mesh) in ["a", "b", "c"].iter().zip(&self.meshes) {
            fs::write(folder.join(format!("{id}.stl")), mesh).unwrap();
        }
        fs::write(folder.join("parts.json"), self.list.to_string()).unwrap();
        let text = self.certificate.to_string();
        fs::write(folder.join("certificate.json"), text).unwrap();
    }

    fn check(&self) -> Result<CertificateReport, CertificateError> {
        self.check_with(&Limits::USUAL)
    }

    fn check_with(&self, limits: &Limits) -> Result<CertificateReport, CertificateError> {
        let folder = TempDir::new().unwrap();
        self.write(folder.path());
        let file = folder.path().join("certificate.json");
        check_certificate(folder.path(), &file, limits)
    }

    /// What is wrong with it, in the words of the report or of the error
    fn wrong(&self) -> String {
        match self.check() {
            Ok(report) => {
                assert!(!report.is_certified(), "it still passes");
                let claims = report.claims.iter().map(ToString::to_string);
                claims.chain(report.faults).collect::<Vec<_>>().join("\n")
            }
            Err(why) => why.to_string(),
        }
    }

    #[track_caller]
    fn assert_certified(&self) {
        let report = self.check().unwrap();
        let claims: Vec<String> = report.claims.iter().map(ToString::to_string).collect();
        assert!(report.is_certified(), "{claims:#?}\n{:?}", report.faults);
    }

    #[track_caller]
    fn assert_wrong(&self, because: &str) {
        let wrong = self.wrong();
        assert!(wrong.contains(because), "{wrong}");
    }
}

/// Two boxes 1 mm apart along x
fn beside() -> Case {
    Case::new(
        &[
            brick([0.0; 3], [4.0; 3]),
            brick([5.0, 0.0, 0.0], [9.0, 4.0, 4.0]),
        ],
        &json!([{
            "outcome": "certified", "claim": "clearance", "first": "a", "second": "b",
            "second_moved_mm": [0.0, 0.0, 0.0], "min_gap_mm": 0.999,
            "separation": {"kind": "plane", "normal": [1.0, 0.0, 0.0], "offset_mm": 4.5},
        }]),
    )
}

/// A box in a corner, 0.5 mm from both arms, which no single plane parts from them
fn cornered() -> Case {
    let (arms, low) = corner();
    let firsts: Vec<usize> = (0..arms.len()).collect();
    let block = brick([1.5, 1.5, 0.0], [3.5, 3.5, 2.0]);
    Case::new(
        &[arms, block],
        &json!([{
            "outcome": "certified", "claim": "clearance", "first": "a", "second": "b",
            "second_moved_mm": [0.0, 0.0, 0.0], "min_gap_mm": 0.499,
            "separation": {
                "kind": "pieces", "way": [SLANT, SLANT, 0.0],
                "first_order": firsts, "second_order": (0..12).collect::<Vec<_>>(),
                "steps": [
                    {"split_first": low},
                    {"plane": {"normal": [0.0, 1.0, 0.0], "offset_mm": 1.25}},
                    {"plane": {"normal": [1.0, 0.0, 0.0], "offset_mm": 1.25}},
                ],
            },
        }]),
    )
}

/// Two boxes with a shared face. The touch witness uses the same corner of the smaller box.
fn touching(orient: impl Fn([f64; 3]) -> [f64; 3]) -> Case {
    let block = |low, high| {
        brick(low, high)
            .into_iter()
            .map(|t| t.map(&orient))
            .collect()
    };
    Case::new(
        &[
            block([0.0; 3], [4.0, 4.0, 1.0]),
            block([0.0, 0.0, 1.0], [2.0, 2.0, 2.0]),
        ],
        &json!([{
            "outcome": "certified", "claim": "contact", "first": "a", "second": "b",
            "max_gap_mm": 0.001, "max_depth_mm": 0.001, "freed_by_mm": 0.0009,
            "separation": {"kind": "plane", "normal": orient([0.0, 0.0, 1.0]), "offset_mm": 1.00045},
            "touch": {
                "first": {"triangle": 1, "weights": [1.0, 0.0, 0.0]},
                "second": {"triangle": 0, "weights": [1.0, 0.0, 0.0]},
            },
        }]),
    )
}

/// Two boxes that share a slab 1 mm wide
fn overlapping() -> Case {
    Case::new(
        &[
            brick([0.0; 3], [4.0; 3]),
            brick([3.0, 0.0, 0.0], [7.0, 4.0, 4.0]),
        ],
        &json!([{
            "outcome": "refuted", "claim": "no_overlap", "first": "a", "second": "b",
            "max_depth_mm": 0.001,
            "witness": {"center_mm": [3.5, 2.0, 2.0], "radius_mm": 0.499},
        }]),
    )
}

#[test]
fn true_witnesses_are_accepted() {
    for case in [beside(), cornered(), touching(|p| p)] {
        case.assert_certified();
    }
    let report = overlapping().check().unwrap();
    assert_eq!(report.counts(), [0, 1, 0, 0]);
    // a proof against a claim is a sound certificate, and no certified one
    assert!(!report.is_certified());
}

#[test]
fn a_plane_somewhere_else_is_rejected() {
    let case = beside();
    let to = |at: &str, to: Value| case.with(&format!("/claims/0/separation/{at}"), to);
    to("normal", json!([0.0, 1.0, 0.0])).assert_wrong("second part is not surely on its side");
    to("normal", json!([-1.0, 0.0, 0.0])).assert_wrong("not surely on its side");
    to("normal", json!([1.000_001, 0.0, 0.0])).assert_wrong("not 1 long");
    to("normal", json!([0.0, 0.0, 0.0])).assert_wrong("not 1 long");
    // a little turn, with a normal that is still 1 long
    to("normal", json!([0.8, 0.6, 0.0])).assert_wrong("not surely on its side");
    to("offset_mm", json!(3.9)).assert_wrong("first part is not surely on its side");
    to("offset_mm", json!(5.1)).assert_wrong("second part is not surely on its side");
    to("offset_mm", json!(1e300)).assert_wrong("a plane has no place");
}

#[test]
fn a_wider_gap_than_there_is_is_rejected() {
    let gap = |case: &Case, gap: f64| case.with("/claims/0/min_gap_mm", json!(gap));
    gap(&beside(), 1.001).assert_wrong("not surely as wide as claimed");
    // the gap is exactly that, and rounding cannot tell
    gap(&beside(), 1.0).assert_wrong("not surely as wide as claimed");
    gap(&cornered(), 0.501).assert_wrong("not surely as wide as claimed");
    // what every pair has is no claim
    for worthless in [0.0, -1.0] {
        gap(&beside(), worthless).assert_wrong("which proves nothing");
    }
}

/// The names say which part the plane has below it
#[test]
fn swapped_parts_are_rejected() {
    for case in [beside(), cornered(), touching(|p| p)] {
        let swapped = case
            .with("/claims/0/first", json!("b"))
            .with("/claims/0/second", json!("a"));
        swapped.assert_wrong("rejected");
        let files = case
            .with("/parts/0/id", json!("b"))
            .with("/parts/1/id", json!("a"));
        files.assert_wrong("the certificate is about another mesh of a");
        case.with("/claims/0/second", json!("a"))
            .assert_wrong("is not another part");
        case.with("/claims/0/second", json!("d"))
            .assert_wrong("is not another part");
    }
}

#[test]
fn every_triangle_has_to_be_there_once() {
    let case = cornered();
    for (order, side) in [("first_order", "first"), ("second_order", "second")] {
        let at = format!("/claims/0/separation/{order}");
        let left_out = format!("of the {side} part is left out");
        case.without_last(&at).assert_wrong(&left_out);
        case.with(&format!("{at}/0"), json!(1))
            .assert_wrong("listed twice");
        case.with(&format!("{at}/0"), json!(99))
            .assert_wrong("has no triangle 99");
    }
    // a triangle of one arm in the cell of the other one
    let count = |order: &str| {
        let at = format!("/claims/0/separation/{order}");
        case.certificate
            .pointer(&at)
            .unwrap()
            .as_array()
            .unwrap()
            .len()
    };
    let last = count("first_order") - 1;
    case.with("/claims/0/separation/first_order/0", json!(last))
        .with(
            &format!("/claims/0/separation/first_order/{last}"),
            json!(0),
        )
        .assert_wrong("not surely on its side");
}

#[test]
fn every_cell_needs_its_plane() {
    let case = cornered();
    let steps = "/claims/0/separation/steps";
    case.without_last(steps)
        .assert_wrong("1 cells have no plane");
    case.with(steps, json!([]))
        .assert_wrong("1 cells have no plane");
    let plane = json!({"plane": {"normal": [0.0, 1.0, 0.0], "offset_mm": 1.25}});
    case.with(steps, json!([plane]))
        .assert_wrong("not surely on its side");
    let mut more = case.clone();
    let list = more.certificate.pointer_mut(steps).unwrap();
    list.as_array_mut().unwrap().push(plane);
    more.assert_wrong("steps after the last cell");
    for cut in [0, 99] {
        case.with(&format!("{steps}/0/split_first"), json!(cut))
            .assert_wrong("is not inside of its cell");
    }
}

/// Out of the corner and not into it
#[test]
fn repeated_corners_count_towards_the_triangle_limit() {
    let plane = beside();
    let limit = |triangles| Limits {
        triangles,
        ..Limits::USUAL
    };
    assert!(plane.check_with(&limit(24)).unwrap().is_certified());

    let leaf = json!({"plane": {"normal": [1.0, 0.0, 0.0], "offset_mm": 4.5}});
    let pieces = plane.with(
        "/claims/0/separation",
        json!({
            "kind": "pieces", "way": [1.0, 0.0, 0.0],
            "first_order": (0..12).collect::<Vec<_>>(),
            "second_order": (0..12).collect::<Vec<_>>(),
            "steps": [{"split_first": 6}, leaf, leaf],
        }),
    );

    // The first box is visited once, and the second once per leaf.
    assert!(pieces.check_with(&limit(36)).unwrap().is_certified());
    let report = pieces.check_with(&limit(35)).unwrap();
    assert!(report.faults.is_empty(), "{:?}", report.faults);
    assert_eq!(
        report.claims[0].verdict,
        ClaimVerdict::Rejected(Flaw::TooManyCorners)
    );
}

#[test]
fn a_way_that_runs_back_is_rejected() {
    let way = |to: Value| cornered().with("/claims/0/separation/way", to);
    way(json!([1.0, 0.0, 0.0])).assert_certified();
    way(json!([0.0, 0.0, 1.0])).assert_certified();
    way(json!([-SLANT, -SLANT, 0.0])).assert_wrong("runs back through a plane");
    way(json!([0.8, -0.6, 0.0])).assert_wrong("runs back through a plane");
    way(json!([0.8, 0.8, 0.0])).assert_wrong("not 1 long");
}

/// Planes between a box and all the walls around it are not enough, as it is inside of the other one
#[test]
fn a_box_inside_of_another_one_has_no_way_out() {
    let mut outer = Vec::new();
    let mut steps = Vec::new();
    let mut from = 0;
    let all = brick([0.0; 3], [10.0; 3]);
    for k in 0..3 {
        for (wall, sign) in [(0.0, 1.0), (10.0, -1.0)] {
            outer.extend(all.iter().filter(|t| t.iter().all(|p| p[k] == wall)));
            from += 2;
            if from < 12 {
                steps.push(json!({"split_first": from}));
            }
            let mut normal = [0.0; 3];
            normal[k] = sign;
            let offset = sign * wall + 1.0;
            steps.push(json!({"plane": {"normal": normal, "offset_mm": offset}}));
        }
    }
    assert_eq!(outer.len(), 12);
    let mut case = Case::new(
        &[outer, brick([4.0; 3], [6.0; 3])],
        &json!([{
            "outcome": "certified", "claim": "no_overlap", "first": "a", "second": "b",
            "max_depth_mm": 0.0, "freed_by_mm": 0.0,
            "separation": {
                "kind": "pieces", "way": [1.0, 0.0, 0.0],
                "first_order": (0..12).collect::<Vec<_>>(),
                "second_order": (0..12).collect::<Vec<_>>(), "steps": steps,
            },
        }]),
    );
    for way in [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, -1.0]] {
        case = case.with("/claims/0/separation/way", json!(way));
        case.assert_wrong("runs back through a plane");
    }
}

#[test]
fn contact_can_be_along_a_horizontal_axis() {
    touching(|[x, y, z]| [z, x, y]).assert_certified();
}

#[test]
fn a_contact_has_to_be_one() {
    let case = touching(|p| p);
    let to = |at: &str, to: Value| case.with(&format!("/claims/0/{at}"), to);
    // both places are there, and one is a corner that is somewhere else
    to("touch/second/weights", json!([0.0, 1.0, 0.0])).assert_wrong("do not prove it");
    to("touch/second/weights", json!([2.0, -1.0, 0.0])).assert_wrong("weights");
    to("touch/second/weights", json!([0.0, 0.0, 0.0])).assert_wrong("weights");
    to("touch/first/triangle", json!(12)).assert_wrong("has no triangle 12");
    to("freed_by_mm", json!(0.0)).assert_wrong("not surely on its side");
    to("freed_by_mm", json!(0.5)).assert_wrong("so short a move");
    to("freed_by_mm", json!(-0.5)).assert_wrong("so short a move");
    // a depth that somebody chose to make it pass
    to("max_depth_mm", json!(2.0))
        .with("/claims/0/freed_by_mm", json!(1.5))
        .assert_wrong("a depth of 2.0 mm, which proves nothing");
}

#[test]
fn a_ball_has_to_be_in_both_parts() {
    let case = overlapping();
    let to = |at: &str, to: Value| case.with(&format!("/claims/0/witness/{at}"), to);
    to("center_mm", json!([2.0, 2.0, 2.0])).assert_wrong("inside of the second part");
    to("center_mm", json!([5.0, 2.0, 2.0])).assert_wrong("inside of the first part");
    to("radius_mm", json!(0.501)).assert_wrong("not surely inside");
    to("radius_mm", json!(0.000_4)).assert_wrong("too small");
    to("radius_mm", json!(-1.0)).assert_wrong("too small");
}

#[test]
fn a_mesh_that_changed_is_rejected() {
    let moved = |far: f64| stl(&brick([far, 0.0, 0.0], [far + 4.0, 4.0, 4.0]));
    let mut case = beside();
    case.meshes[1] = moved(5.000_001);
    case.assert_wrong("b.stl is not the file that parts.json describes");
    // the list goes along with the file, and the certificate does not
    case.list["parts"][1]["sha256"] = json!(sum(&case.meshes[1]));
    case.assert_wrong("the certificate is about another mesh of b");
    // now everything agrees, and the plane is judged for the new mesh
    let mut case = beside();
    case.meshes[1] = moved(4.4);
    case.list["parts"][1]["sha256"] = json!(sum(&case.meshes[1]));
    case.certificate["parts"][1]["bodies"][0]["sha256"] = json!(sum(&case.meshes[1]));
    case.assert_wrong("second part is not surely on its side");
}

/// Whichever triangle is gone, and even when all sums and orders were made to agree
#[test]
fn a_mesh_without_one_triangle_is_rejected() {
    let whole = cornered();
    let (arms, _) = corner();
    for gone in 0..arms.len() {
        let mut some = arms.clone();
        some.remove(gone);
        let mut case = whole.clone();
        case.meshes[0] = stl(&some);
        case.list["parts"][0]["sha256"] = json!(sum(&case.meshes[0]));
        case.assert_wrong("a is not closed");
    }
    let mut some = arms.clone();
    some.pop();
    let mut case = whole.without_last("/claims/0/separation/first_order");
    case.meshes[0] = stl(&some);
    case.list["parts"][0]["sha256"] = json!(sum(&case.meshes[0]));
    case.certificate["parts"][0]["bodies"][0]["sha256"] = json!(sum(&case.meshes[0]));
    case.assert_wrong("a is not closed");
}

#[test]
fn another_place_of_a_part_is_rejected() {
    let mut shifted = STILL;
    shifted[9] = 1.0;
    let mut case = beside();
    case.list["parts"][0]["assembly_transform"] = json!(shifted);
    case.assert_wrong("the certificate is about another place of a");
    case = case.with("/parts/0/assembly_transform", json!(shifted));
    case.assert_wrong("first part is not surely on its side");
    // a part that is stretched is another one
    let mut wide = STILL;
    wide[0] = 0.5;
    case.list["parts"][0]["assembly_transform"] = json!(wide);
    case.with("/parts/0/assembly_transform", json!(wide))
        .assert_wrong("not a plain move and turn");
}

#[test]
fn what_is_left_out_is_told() {
    beside()
        .with("/claims", json!([]))
        .assert_wrong("nothing is said about a and b");
    beside()
        .without_last("/parts")
        .assert_wrong("does not know the part b");
    let mut third = beside();
    third
        .meshes
        .push(stl(&brick([0.0, 0.0, 9.0], [1.0, 1.0, 10.0])));
    let mut part = third.list["parts"][0].clone();
    (part["id"], part["mesh"]) = (json!("c"), json!("c.stl"));
    part["sha256"] = json!(sum(&third.meshes[2]));
    third.list["parts"].as_array_mut().unwrap().push(part);
    third.assert_wrong("does not know the part c");
    // a gap after a move is true, and says nothing about the two where they are
    let far = beside().with("/claims/0/second_moved_mm", json!([0.1, 0.0, 0.0]));
    let report = far.check().unwrap();
    assert_eq!(report.counts(), [1, 0, 0, 0]);
    far.assert_wrong("nothing is said about a and b");
    // the same part again in the list
    let mut twice = beside();
    let again = twice.list["parts"][0].clone();
    twice.list["parts"].as_array_mut().unwrap().push(again);
    twice.assert_wrong("there are two parts a");
}

#[test]
fn a_refuted_gap_after_a_move_leaves_the_pair_uncovered() {
    let case = overlapping().with(
        "/claims/0",
        json!({
            "outcome": "refuted", "claim": "clearance", "first": "a", "second": "b",
            "second_moved_mm": [0.1, 0.0, 0.0], "min_gap_mm": 0.1,
            "witness": {"kind": "shared", "ball": {"center_mm": [3.5, 2.0, 2.0], "radius_mm": 0.25}},
        }),
    );
    let report = case.check().unwrap();
    assert_eq!(report.counts(), [0, 1, 0, 0]);
    assert_eq!(report.faults, ["nothing is said about a and b"]);

    let still = case.with("/claims/0/second_moved_mm", json!([0.0, 0.0, 0.0]));
    let report = still.check().unwrap();
    assert_eq!(report.counts(), [0, 1, 0, 0]);
    assert!(report.faults.is_empty(), "{:?}", report.faults);
}

#[test]
fn what_is_unsupported_is_not_certified() {
    let case = beside().with(
        "/claims/0",
        json!({
            "outcome": "unsupported", "about": "a and b", "parts": ["a", "b"],
            "reason": "no_straight_way", "text": "nobody knows",
        }),
    );
    assert_eq!(case.check().unwrap().counts(), [0, 0, 1, 0]);
    case.assert_wrong("unsupported: a and b. nobody knows (no_straight_way)");
}

/// Something that is not looked at must not look as if it was
#[test]
fn unknown_fields_and_versions_are_refused() {
    let case = beside();
    case.with("/version", json!(2))
        .assert_wrong("not a version 1");
    case.with("/unit", json!("inch"))
        .assert_wrong("not a version 1");
    case.with("/claims/0/claim", json!("strong"))
        .assert_wrong("cannot be read");
    for at in ["", "/parts/0", "/claims/0", "/claims/0/separation"] {
        let mut more = case.clone();
        let place = more.certificate.pointer_mut(at).unwrap();
        place["note"] = json!("trust me");
        more.assert_wrong("unknown field `note`");
    }
    // a witness that is missing cannot be read as none
    let mut less = case;
    let claim = less.certificate["claims"][0].as_object_mut().unwrap();
    claim.remove("separation");
    less.assert_wrong("missing field `separation`");
}

/// Numbers that look random and are the same each time
struct Dice(u64);

impl Dice {
    fn between(&mut self, low: f64, high: f64) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(0x5851_f42d_4c95_7f2d)
            .wrapping_add(0x1405_7b7e_f767_814f);
        let share = (self.0 >> 33) as f64 / (1_u64 << 31) as f64;
        low + (high - low) * share
    }
}

/// Whoever guesses planes gets no more accepted than what is true
#[test]
fn no_guess_proves_more_than_there_is() {
    let mut dice = Dice(7);
    let mut accepted = 0;
    for _ in 0..1500 {
        let corner = [0, 1, 2]
            .map(|_| dice.between(-3.0, 3.0) as f32)
            .map(f64::from);
        // the distance between two boxes 2 mm wide
        let apart = corner.map(|x| (x.abs() - 2.0).max(0.0));
        let apart = apart.iter().map(|x| x * x).sum::<f64>().sqrt();
        let lean = [0, 1, 2].map(|k| corner[k] + dice.between(-0.5, 0.5));
        let long = lean.iter().map(|x| x * x).sum::<f64>().sqrt();
        let normal = lean.map(|x| x / long);
        let middle = [0, 1, 2].map(|k| 1.0 + corner[k] / 2.0);
        let offset: f64 = (0..3).map(|k| normal[k] * middle[k]).sum();
        let gap = dice.between(0.01, 1.0);
        let case = Case::new(
            &[
                brick([0.0; 3], [2.0; 3]),
                brick(corner, corner.map(|x| f64::from((x + 2.0) as f32))),
            ],
            &json!([{
                "outcome": "certified", "claim": "clearance", "first": "a", "second": "b",
                "second_moved_mm": [0.0, 0.0, 0.0], "min_gap_mm": gap,
                "separation": {"kind": "plane", "normal": normal, "offset_mm": offset},
            }]),
        );
        if case.check().unwrap().is_certified() {
            accepted += 1;
            assert!(apart > gap - 1e-6, "{corner:?} is {apart} away, not {gap}");
        }
    }
    assert!(accepted > 50, "{accepted}");
}

/// The exit status and what was printed or complained about
fn run(folder: &Path, args: &[&str]) -> (i32, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_feruscad-check"))
        .args(args)
        .current_dir(folder)
        .output()
        .unwrap();
    let text = [out.stdout, out.stderr].concat();
    (out.status.code().unwrap(), String::from_utf8(text).unwrap())
}

#[test]
fn the_command_ends_with_the_answer() {
    let folder = TempDir::new().unwrap();
    let ask = |case: &Case| {
        case.write(folder.path());
        run(folder.path(), &["certificate", ".", "certificate.json"])
    };
    let (status, text) = ask(&beside());
    assert_eq!(
        (status, text.as_str()),
        (
            0,
            "certified: a and b are at least 0.999 mm apart\n1 certified, 0 refuted, 0 unsupported, 0 rejected\n"
        )
    );
    let (status, text) = ask(&beside().with("/claims/0/min_gap_mm", json!(2.0)));
    assert_eq!(status, 1);
    assert!(
        text.contains("rejected: a and b are at least 2.0 mm apart"),
        "{text}"
    );
    let (status, text) = ask(&overlapping());
    assert_eq!(status, 1);
    assert!(text.contains("0 certified, 1 refuted"), "{text}");
    let (status, text) = ask(&beside().with("/claims", json!([])));
    assert_eq!(status, 1);
    assert!(
        text.contains("fault: nothing is said about a and b"),
        "{text}"
    );
    let (status, _) = run(folder.path(), &["certificate", ".", "no.json"]);
    assert_ne!(status, 0);
}

#[test]
fn a_reference_needs_the_same_identity_as_a_printed_part() {
    let mut mixed = beside();
    mixed.list["parts"][0]["role"] = json!("printed");
    let other = &mut mixed.list["parts"][1];
    other["role"] = json!("reference");
    other.as_object_mut().unwrap().remove("print_transform");
    mixed.assert_certified();
    mixed
        .without_last("/parts")
        .assert_wrong("does not know the part b");
    mixed
        .with("/parts/1/bodies/0/sha256", json!("0".repeat(64)))
        .assert_wrong("another mesh of b");
    mixed.list["parts"].as_array_mut().unwrap().remove(0);
    mixed.assert_wrong("part a, which is not there");
}
