//! Scenes in GLB files

use feruscad_files::{
    FilePlace::{Entry, Line},
    FileUnit, Glb,
    GlbList::{self, Accessor, Buffer, Material, Mesh, Node, Scene, View},
    ImportError, ImportErrorKind as Kind, read_glb,
};
use feruscad_kernel::{
    Color, Id, Painted,
    ShapeErrorKind::{OutOfReach, Singular},
    Solid, V3, v3,
};

use super::support::{assert_near, on_line, plate};

const MESH: &str =
    r#""meshes":[{"name":"brick","primitives":[{"attributes":{"POSITION":0},"indices":1}]}]"#;

/// A file with this description and this binary part
fn file(text: &str, body: &[u8]) -> Vec<u8> {
    let filled = |len: usize| len.next_multiple_of(4);
    let (text_len, body_len) = (filled(text.len()), filled(body.len()));
    let mut out = b"glTF".to_vec();
    let words = |out: &mut Vec<u8>, all: &[usize]| {
        out.extend(all.iter().flat_map(|&n| (n as u32).to_le_bytes()));
    };
    words(&mut out, &[2, 28 + text_len + body_len, text_len]);
    out.extend(b"JSON");
    out.extend(text.bytes());
    out.resize(20 + text_len, b' ');
    words(&mut out, &[body_len]);
    out.extend(b"BIN\0");
    out.extend(body);
    out.resize(28 + text_len + body_len, 0);
    out
}

/// The corners of a solid as 32-bit numbers in meters, and then its point numbers in 16 bits
fn bytes_of(s: &Solid) -> Vec<u8> {
    let numbers = s.points().iter().flat_map(|p| [p.x, p.y, p.z]);
    let mut out: Vec<u8> = numbers
        .flat_map(|x| ((x / 1000.0) as f32).to_le_bytes())
        .collect();
    let corners = s.corners().iter();
    out.extend(corners.flat_map(|c| (c.row() as u16).to_le_bytes()));
    out
}

/// The views and accessors for [`bytes_of`] a brick, the places as accessor 0 and the point numbers
/// as accessor 1
const LISTS: &str = concat!(
    r#""buffers":[{"byteLength":168}],"#,
    r#""bufferViews":[{"buffer":0,"byteLength":96},{"buffer":0,"byteOffset":96,"byteLength":72}],"#,
    r#""accessors":[{"bufferView":0,"componentType":5126,"count":8,"type":"VEC3"},"#,
    r#"{"bufferView":1,"componentType":5123,"count":36,"type":"SCALAR"}]"#,
);

fn brick() -> Solid {
    plate(10.0, 20.0, 30.0)
}

/// A file with one brick of 10 x 20 x 30 mm as mesh 0, where `rest` places it
fn brick_file(rest: &str) -> Vec<u8> {
    let text = format!(r#"{{"asset":{{"version":"2.0"}},{LISTS},{rest}}}"#);
    file(&text, &bytes_of(&brick()))
}

fn read(data: &[u8]) -> Result<Glb, ImportError> {
    read_glb(data, FileUnit::Meter)
}

fn only_solid(glb: &Glb, part: usize) -> Solid {
    let all = glb.parts[part].mesh.mesh().clone().to_solids().unwrap();
    let [solid] = &all[..] else {
        panic!("{} bodies", all.len());
    };
    solid.clone()
}

#[track_caller]
fn assert_lies(s: &Solid, low: V3, high: V3) {
    let b = s.bounds();
    assert!(b.low.distance_to(low) < 1e-5, "{:?}", b.low);
    assert!(b.high.distance_to(high) < 1e-5, "{:?}", b.high);
}

#[test]
fn a_file_stands_upright_in_millimeters_and_every_node_puts_its_mesh_in_place() {
    let nodes = concat!(
        r#""nodes":[{"mesh":0,"name":" left "},"#,
        r#"{"children":[2,3],"translation":[0.1,0,0],"rotation":[0,0.7071068,0,0.7071068]},"#,
        r#"{"mesh":0,"scale":[2,1,1]},{"mesh":0,"matrix":[-1,0,0,0,0,1,0,0,0,0,1,0,0,0.05,0,1]}],"#,
        r#""scenes":[{"nodes":[0,1]}],"scene":0"#
    );
    let glb = read(&brick_file(&format!("{MESH},{nodes}"))).unwrap();
    assert_eq!((glb.parts.len(), glb.skipped), (3, 0));
    assert_eq!(glb.parts[0].name, "left");
    assert_eq!(glb.parts[1].name, "brick");
    // the 20 mm along y point up, and the 30 mm along z point to the front
    let first = only_solid(&glb, 0);
    assert_lies(&first, v3(0.0, -30.0, 0.0), v3(10.0, 0.0, 20.0));
    assert_near(first.volume(), 6000.0, 1e-3);
    // a quarter turn takes z to x and x to -z, after the scale and before the shift
    let second = only_solid(&glb, 1);
    assert_lies(&second, v3(100.0, 0.0, 0.0), v3(130.0, 20.0, 20.0));
    // the mirrored one still faces outward
    let third = only_solid(&glb, 2);
    assert_lies(&third, v3(100.0, -10.0, 50.0), v3(130.0, 0.0, 70.0));
    assert_near(third.volume(), 6000.0, 1e-3);
    // some apps write millimeters and leave the unit wrong
    let small = brick_file(&format!(r#"{MESH},"nodes":[{{"mesh":0}}]"#));
    let small = read_glb(&small, FileUnit::Inch).unwrap();
    assert_near(only_solid(&small, 0).bounds().high.z, 0.02 * 25.4, 1e-7);
}

/// The names of the parts, and how many places were skipped
fn names(rest: &str) -> (String, usize) {
    let glb = read(&brick_file(rest)).unwrap();
    let names: Vec<_> = glb.parts.iter().map(|p| p.name.as_str()).collect();
    (names.join(" ").trim().to_owned(), glb.skipped)
}

#[test]
fn the_scene_that_the_file_names_is_read_and_hidden_meshes_points_and_lines_are_counted() {
    let nodes = concat!(
        r#""nodes":[{"mesh":0,"name":"a"},{"mesh":0,"name":"b"},"#,
        r#"{"mesh":0,"scale":[0,0,0]},{"mesh":1}]"#
    );
    let loose = concat!(
        r#"}]},{"primitives":[{"attributes":{"POSITION":0},"mode":0},"#,
        r#"{"attributes":{"POSITION":0},"mode":1}]}]"#
    );
    let meshes = MESH.replace("}]}]", loose);
    let scenes = r#""scenes":[{"nodes":[0]},{"nodes":[1,2,3]}]"#;
    let found =
        |names_then_skipped: (&str, usize)| (names_then_skipped.0.to_owned(), names_then_skipped.1);
    assert_eq!(
        names(&format!(r#"{meshes},{nodes},{scenes},"scene":1"#)),
        found(("b", 2))
    );
    assert_eq!(
        names(&format!("{meshes},{nodes},{scenes}")),
        found(("a", 0))
    );
    // without a scene everything counts
    assert_eq!(names(&format!("{meshes},{nodes}")), found(("a b", 2)));
}

/// The color and the bodies of a brick in two groups with material 0 and 1
fn painted(lists: &str, materials: &str, more: &str) -> (Option<Color>, Vec<Painted>) {
    let groups = format!(
        r#"{{"attributes":{{"POSITION":0{more}}},"indices":1,"material":0}},{{"attributes":{{"POSITION":0{more}}},"indices":2,"material":1}}"#
    );
    let text = format!(
        r#"{{"asset":{{"version":"2.0"}},{lists},"materials":{materials},"meshes":[{{"primitives":[{groups}]}}],"nodes":[{{"mesh":0}}]}}"#
    );
    let glb = read(&file(&text, &bytes_of(&brick()))).unwrap();
    let part = &glb.parts[0];
    (part.color, part.mesh.to_painted().unwrap())
}

#[test]
fn groups_with_plain_colors_paint_the_faces_and_the_largest_area_names_the_color() {
    // the first two triangles are one side, and the others are the rest
    let rest = r#""type":"SCALAR"},{"bufferView":1,"byteOffset":12,"componentType":5123,"count":30,"type":"SCALAR"}]"#;
    let lists = LISTS
        .replace(r#""count":36,"#, r#""count":6,"#)
        .replace(r#""type":"SCALAR"}]"#, rest);
    let plain =
        |factor: &str| format!(r#"{{"pbrMetallicRoughness":{{"baseColorFactor":{factor}}}}}"#);
    let red = Color {
        red: 255,
        green: 0,
        blue: 0,
    };
    let (half, one) = (plain("[0.5,0.002,1.0000001,0.3]"), plain("[1,0,0,1]"));
    let (color, bodies) = painted(&lists, &format!("[{one},{half}]"), "");
    // half of the light looks much lighter than half on a screen
    let blue = Color {
        red: 188,
        green: 7,
        blue: 255,
    };
    assert_eq!(color, Some(blue));
    let colors = bodies[0].triangle_colors();
    let count = |c| colors.iter().filter(|&&x| x == Some(c)).count();
    assert_eq!((colors.len(), count(red), count(blue)), (12, 2, 10));
    // a material without any color is white
    let white = Color {
        red: 255,
        green: 255,
        blue: 255,
    };
    assert_eq!(
        painted(&lists, r#"[{},{"pbrMetallicRoughness":{}}]"#, "").0,
        Some(white)
    );
    // a picture hides the plain color, and so do colors of the corners
    let picture =
        r#"{"pbrMetallicRoughness":{"baseColorFactor":[0,0,1,1],"baseColorTexture":{"index":0}}}"#;
    assert_eq!(
        painted(&lists, &format!("[{one},{picture}]"), "").0,
        Some(red)
    );
    assert_eq!(
        painted(&lists, &format!("[{picture},{picture}]"), "").0,
        None
    );
    assert_eq!(painted(&lists, "[{},{}]", r#","COLOR_0":0"#).0, None);
    // an older way of mixing colors is not read either
    let old = r#"{"extensions":{"KHR_materials_pbrSpecularGlossiness":{}}}"#;
    assert_eq!(painted(&lists, &format!("[{old},{old}]"), "").0, None);
}

/// Places in 16 bits, each filled up to 8 bytes
fn shorts(places: &[[i16; 3]]) -> Vec<u8> {
    let numbers = places.iter().flat_map(|&[x, y, z]| [x, y, z, -1]);
    numbers.flat_map(i16::to_le_bytes).collect()
}

#[test]
fn strips_fans_small_numbers_and_corners_without_point_numbers_give_the_same_solid() {
    // a tetrahedron as places in 16 bits, first by a strip that goes around it
    let [o, x, z, y] = [[0, 0, 0], [20, 0, 0], [0, 0, 20], [0, 20, 0]];
    let text = concat!(
        r#"{"asset":{"version":"2.0"},"extensionsRequired":["KHR_mesh_quantization","KHR_materials_unlit"],"#,
        r#""buffers":[{"byteLength":48}],"bufferViews":[{"buffer":0,"byteLength":48,"byteStride":8}],"#,
        r#""accessors":[{"bufferView":0,"componentType":5122,"count":6,"type":"VEC3"}],"#,
        r#""meshes":[{"primitives":[{"attributes":{"POSITION":0},"mode":5}]}],"#,
        r#""nodes":[{"mesh":0,"scale":[0.001,0.001,0.001]}]}"#
    );
    let check = |text: &str, bytes: &[u8]| {
        let solid = only_solid(&read(&file(text, bytes)).unwrap(), 0);
        assert_eq!(solid.triangles().len(), 4);
        assert_near(solid.volume(), 8000.0 / 6.0, 1e-6);
    };
    let strip = shorts(&[o, x, z, y, o, x]);
    check(text, &strip);
    // shares of the largest number, so 20 of 32767
    let shares = text
        .replace(r#""count":6,"#, r#""count":6,"normalized":true,"#)
        .replace("0.001,0.001,0.001", "32.767,32.767,32.767");
    check(&shares, &strip);
    // a fan around one corner, and the side across from it
    let loose = shorts(&[o, x, z, y, x, x, y, z]);
    let second = concat!(
        r#""count":5,"type":"VEC3"},"#,
        r#"{"bufferView":0,"byteOffset":40,"componentType":5122,"count":3,"type":"VEC3"}"#
    );
    let both = text
        .replace(r#""byteLength":48"#, r#""byteLength":64"#)
        .replace(r#""count":6,"type":"VEC3"}"#, second)
        .replace(r#""mode":5}"#, r#""mode":6},{"attributes":{"POSITION":1}}"#);
    check(&both, &loose);
}

/// What comes of a file in which `from` gives way to `to`
#[track_caller]
fn changed(from: &str, to: &str) -> Option<ImportError> {
    let text = format!(
        r#"{{"asset":{{"version":"2.0"}},{LISTS},{MESH},"nodes":[{{"mesh":0}}],"scenes":[{{"nodes":[0]}}]}}"#
    );
    assert!(text.contains(from), "{from} is not in the file");
    read(&file(&text.replace(from, to), &bytes_of(&brick()))).err()
}

#[test]
fn damaged_files_are_refused_with_the_entry_that_is_wrong() {
    assert_eq!(changed(r#""scenes""#, r#""scenes""#), None);
    // a later minor version that says nothing else can be read
    assert_eq!(changed(r#""2.0""#, r#""2.1""#), None);
    let far = "18446744073709551615";
    let length = r#"{"byteLength":168}"#;
    let scenes = r#""scenes":[{"nodes":[0]}]"#;
    let places = r#"{"bufferView":0,"componentType""#;
    let node = r#""mesh":0"#;
    let float = r#""componentType":5126"#;
    let wrong: &[(&str, &str, GlbList, usize)] = &[
        (length, r#"{"byteLength":169}"#, Buffer, 0),
        (length, r#"{"byteLength":"168"}"#, Buffer, 0),
        (length, "{}", Buffer, 0),
        // the parser would fill a list into the entry
        (length, "[168]", Buffer, 0),
        (length, r#"{"byteLength":168,"byteLength":168}"#, Buffer, 0),
        (r#""byteOffset":96"#, r#""byteOffset":97"#, View, 1),
        (
            r#""byteOffset":96"#,
            &format!(r#""byteOffset":{far}"#),
            View,
            1,
        ),
        (
            r#""byteLength":96"#,
            &format!(r#""byteLength":{far}"#),
            View,
            0,
        ),
        (r#""byteOffset":96"#, r#""byteOffset":-1"#, View, 1),
        (
            r#"{"buffer":0,"byteLength":96"#,
            r#"{"buffer":1,"byteLength":96"#,
            View,
            0,
        ),
        (r#""count":8"#, r#""count":9"#, Accessor, 0),
        (r#""count":8"#, r#""count":0"#, Accessor, 0),
        (r#""count":8"#, &format!(r#""count":{far}"#), Accessor, 0),
        (r#""count":8"#, r#""count":8.5"#, Accessor, 0),
        (r#""count":8"#, r#""count":7"#, Accessor, 1),
        (float, r#""componentType":5124"#, Accessor, 0),
        (float, r#""componentType":5125"#, Accessor, 0),
        (
            float,
            r#""componentType":5126,"normalized":true"#,
            Accessor,
            0,
        ),
        ("5123", "5122", Accessor, 1),
        (r#""VEC3""#, r#""SCALAR""#, Accessor, 0),
        (r#""VEC3""#, r#""MAT4""#, Accessor, 0),
        (places, r#"{"bufferView":2,"componentType""#, Accessor, 0),
        (places, r#"{"componentType""#, Accessor, 0),
        (
            places,
            &format!(r#"{{"bufferView":0,"byteOffset":{far},"componentType""#),
            Accessor,
            0,
        ),
        (
            r#""byteLength":96}"#,
            r#""byteLength":96,"byteStride":8}"#,
            Accessor,
            0,
        ),
        (
            r#""byteLength":96}"#,
            &format!(r#""byteLength":96,"byteStride":{far}}}"#),
            View,
            0,
        ),
        (r#""POSITION":0"#, r#""POSITION":2"#, Mesh, 0),
        (r#""POSITION":0"#, r#""NORMAL":0"#, Mesh, 0),
        (r#""indices":1"#, r#""indices":2"#, Mesh, 0),
        (r#""indices":1"#, r#""indices":1,"mode":7"#, Mesh, 0),
        (r#""indices":1"#, r#""indices":1,"material":0"#, Mesh, 0),
        (r#""count":36"#, r#""count":35"#, Mesh, 0),
        (node, r#""mesh":1"#, Node, 0),
        (node, r#""mesh":0,"children":[1]"#, Node, 0),
        (node, r#""mesh":0,"children":[0]"#, Node, 0),
        (node, r#""mesh":0,"translation":[1,2]"#, Node, 0),
        (node, r#""mesh":0,"rotation":[0,0,0,0]"#, Node, 0),
        (node, r#""mesh":0,"scale":[1,1,1,1]"#, Node, 0),
        (
            node,
            r#""mesh":0,"matrix":[1,0,0,0,0,1,0,0,0,0,1,0,0,0,0,2]"#,
            Node,
            0,
        ),
        (
            node,
            r#""mesh":0,"translation":[50,0,0],"matrix":[1,0,0,0,0,1,0,0,0,0,1,0,0,0,0,1]"#,
            Node,
            0,
        ),
        (scenes, r#""scenes":[{"nodes":[1]}]"#, Scene, 0),
        (scenes, r#""scenes":[{"nodes":[0]}],"scene":1"#, Scene, 1),
        (scenes, r#""scene":0"#, Scene, 0),
        (
            r#""scenes""#,
            r#""materials":[{"pbrMetallicRoughness":{"baseColorFactor":[1,2,0,1]}}],"scenes""#,
            Material,
            0,
        ),
    ];
    for &(from, to, list, index) in wrong {
        let error = Kind::BadEntry.at(list, index);
        assert_eq!(changed(from, to), Some(error), "{from} to {to}");
    }
}

/// An error in an entry of a list
trait InList {
    fn at(self, list: GlbList, index: usize) -> ImportError;
}

impl InList for Kind {
    fn at(self, list: GlbList, index: usize) -> ImportError {
        ImportError {
            kind: self,
            place: Some(Entry(list, index)),
            file: None,
        }
    }
}

#[test]
fn whole_numbers_count_in_any_way_and_packed_triangles_may_have_plain_ones_beside_them() {
    let draco = r#""indices":1,"extensions":{"KHR_draco_mesh_compression":{"bufferView":0,"attributes":{"POSITION":0}}}"#;
    for (from, to) in [
        // some programs write null for what is not there
        (r#""byteOffset":96"#, r#""byteOffset":96,"byteStride":null"#),
        (
            r#""mesh":0"#,
            r#""mesh":0,"children":null,"name":null,"skin":null"#,
        ),
        (r#""count":8"#, r#""count":8.0"#),
        (r#""count":36"#, r#""count":3.6e1"#),
        (r#""mesh":0"#, r#""mesh":0.0"#),
        (r#""nodes":[0]}]"#, r#""nodes":[0e0]}],"scene":0.0"#),
        (r#""byteLength":168"#, r#""byteLength":168.0"#),
        (r#""componentType":5123"#, r#""componentType":5123.0"#),
        // the format lets a file hold both, for programs that do not know the packed form
        (r#""indices":1"#, draco),
        (
            r#""byteLength":96}"#,
            r#""byteLength":96,"extensions":{"EXT_meshopt_compression":{}}}"#,
        ),
    ] {
        assert_eq!(changed(from, to), None, "{from} to {to}");
    }
}

#[test]
fn files_whose_shape_would_be_lost_are_refused_with_the_reason() {
    let version = r#""2.0""#;
    let scenes = r#""scenes""#;
    let node = r#""mesh":0"#;
    let whole = |kind: Kind| ImportError::from(kind);
    let syntax = |line| on_line(Kind::BadSyntax, line);
    let requiring = |name: &str| format!(r#""extensionsRequired":["{name}"],"scenes""#);
    // the packed view stands in a buffer without data
    let fallback = concat!(
        r#"168},{"byteLength":96,"extensions":{"EXT_meshopt_compression":{"fallback":true}}}],"#,
        r#""bufferViews":[{"buffer":1,"byteLength":96,"extensions":{"EXT_meshopt_compression":{}}}"#
    );
    let lost: &[(&str, &str, ImportError)] = &[
        (version, r#""1.0""#, whole(Kind::Unsupported)),
        (
            version,
            r#""2.1","minVersion":"2.1""#,
            whole(Kind::Unsupported),
        ),
        (version, "2", syntax(1)),
        (r#""asset""#, r#""assets""#, syntax(1)),
        (
            scenes,
            &requiring("KHR_draco_mesh_compression"),
            whole(Kind::Compressed),
        ),
        (
            scenes,
            &requiring("EXT_meshopt_compression"),
            whole(Kind::Compressed),
        ),
        (
            r#"168}],"bufferViews":[{"buffer":0,"byteLength":96}"#,
            fallback,
            Kind::Compressed.at(Accessor, 0),
        ),
        (scenes, &requiring("XYZ_curved"), whole(Kind::Unsupported)),
        (
            node,
            r#""mesh":0,"extensions":{"EXT_mesh_gpu_instancing":{}}"#,
            Kind::Unsupported.at(Node, 0),
        ),
        (
            r#""count":8"#,
            r#""count":8,"sparse":{}"#,
            Kind::Unsupported.at(Accessor, 0),
        ),
        (
            r#"{"byteLength":168}"#,
            r#"{"byteLength":168,"uri":"brick.bin"}"#,
            Kind::OtherFile.at(Accessor, 0),
        ),
        (node, r#""mesh":0,"skin":0"#, Kind::Posed.at(Node, 0)),
        (
            node,
            r#""mesh":0,"weights":[0,0.5]"#,
            Kind::Posed.at(Node, 0),
        ),
        (
            node,
            r#""mesh":0,"scale":[1,1,0]"#,
            Kind::Shape(Singular.into()).at(Node, 0),
        ),
        (
            node,
            r#""mesh":0,"scale":[1e200,1e200,1e200]"#,
            Kind::ScaleTooLarge.at(Node, 0),
        ),
        (
            node,
            r#""mesh":0,"translation":[1e300,0,0]"#,
            Kind::Shape(OutOfReach.into()).at(Node, 0),
        ),
        (r#""nodes":[0]"#, r#""nodes":[]"#, whole(Kind::Empty)),
        (
            r#""indices":1"#,
            r#""indices":1,"mode":1"#,
            whole(Kind::Empty),
        ),
        (node, r#""camera":0"#, whole(Kind::Empty)),
        (scenes, "\n\nscenes", syntax(3)),
        (r#""nodes":[0]}]}"#, r#""nodes":[0]}]}}"#, syntax(1)),
        (r#""scenes":[{"nodes":[0]}]"#, r#""scenes":5"#, syntax(1)),
    ];
    for (from, to, error) in lost {
        assert_eq!(changed(from, to), Some(error.clone()), "{from} to {to}");
    }
}

fn one_brick() -> Vec<u8> {
    brick_file(&format!(r#"{MESH},"nodes":[{{"mesh":0}}]"#))
}

#[test]
fn a_file_cut_short_anywhere_or_with_any_byte_changed_never_stops_the_program() {
    let whole = one_brick();
    assert_eq!(read(&whole).err(), None);
    for n in 0..whole.len() {
        assert!(read(&whole[..n]).is_err(), "{n} bytes");
    }
    let cut = Kind::WrongLength {
        wanted: whole.len() as u64,
        found: 100,
    };
    assert_eq!(read(&whole[..100]).err(), Some(cut.into()));
    let text = br#"{"asset":{"version":"2.0"}}"#;
    assert_eq!(read(text).err(), Some(on_line(Kind::BadSyntax, 1)));
    let mut refused = 0;
    for i in 0..whole.len() {
        for bit in [1, 16, 128] {
            let mut data = whole.clone();
            data[i] ^= bit;
            refused += usize::from(read(&data).is_err());
        }
    }
    // a changed place or name still gives a file that can be read
    assert!(refused > whole.len() && refused < 3 * whole.len());
}

#[test]
fn a_scene_that_names_everything_many_times_stays_within_the_limits() {
    // 1,001 meshes of 100 groups in one scene would be more than may be placed
    let groups = [r#"{"attributes":{"POSITION":0},"indices":1}"#; 100].join(",");
    let nodes = [r#"{"mesh":0}"#; 1001].join(",");
    let crowd = brick_file(&format!(
        r#""meshes":[{{"primitives":[{groups}]}}],"nodes":[{nodes}]"#
    ));
    let error = read(&crowd).unwrap_err();
    assert_eq!(error.kind, Kind::TooMany { most: 100_000 });
    // a chain of nodes is no matter of depth
    let chain: String = (1..5000)
        .map(|i| format!(r#"{{"children":[{i}],"translation":[0.001,0,0]}},"#))
        .collect();
    let far = read(&brick_file(&format!(
        r#"{MESH},"nodes":[{chain}{{"mesh":0}}]"#
    )))
    .unwrap();
    assert_near(only_solid(&far, 0).bounds().low.x, 4999.0, 1e-3);
    let syntax = Some(on_line(Kind::BadSyntax, 1));
    assert_eq!(read(&file(&"[".repeat(100_000), &[])).err(), syntax);
    // the depth of what the reader passes over does not matter either
    let deep = format!(
        r#""extras":{}{},{MESH}"#,
        "[".repeat(100_000),
        "]".repeat(100_000)
    );
    assert_eq!(
        read(&brick_file(&format!(r#"{deep},"nodes":[{{"mesh":0}}]"#))).err(),
        None
    );
}

/// The same file with these bytes at its end, which its length counts
fn longer(data: &[u8], more: &[u8]) -> Vec<u8> {
    let mut out = [data, more].concat();
    let len = out.len() as u32;
    out[8..12].copy_from_slice(&len.to_le_bytes());
    out
}

#[test]
fn chunks_after_the_binary_part_are_passed_over_but_must_be_whole() {
    let data = one_brick();
    let n = data.len() as u64;
    let after = |more: &[u8]| read(&longer(&data, more)).err();
    let cut = |wanted, found| Some(Kind::WrongLength { wanted, found }.into());
    assert_eq!(after(b"\x04\0\0\0XYZ\0\x01\x02\x03\x04"), None);
    assert_eq!(after(b"\x04\0\0\0"), cut(n + 8, n + 4));
    assert_eq!(after(b"\x04\0\0\0XYZ\0\x01\x02"), cut(n + 12, n + 10));
}

/// Three places after each other make a triangle
fn threes(places: &[[i16; 3]]) -> Result<Glb, ImportError> {
    let bytes = shorts(places);
    let (len, count) = (bytes.len(), places.len());
    let text = format!(
        concat!(
            r#"{{"asset":{{"version":"2.0"}},"buffers":[{{"byteLength":{len}}}],"#,
            r#""bufferViews":[{{"buffer":0,"byteLength":{len},"byteStride":8}}],"#,
            r#""accessors":[{{"bufferView":0,"componentType":5122,"count":{count},"type":"VEC3"}}],"#,
            r#""meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}}}}]}}],"nodes":[{{"mesh":0}}]}}"#
        ),
        len = len,
        count = count
    );
    read_glb(&file(&text, &bytes), FileUnit::Millimeter)
}

#[test]
fn a_mesh_whose_triangles_cover_nothing_is_skipped_and_a_needle_between_others_stays() {
    let [o, m, x] = [[0, 0, 0], [10, 0, 0], [20, 0, 0]];
    let [y, z] = [[0, 20, 0], [0, 0, 20]];
    assert_eq!(threes(&[o, m, x]).err(), Some(Kind::Empty.into()));
    // the edge from o to x is whole on one side and split on the other, with a needle between them
    let around = [o, m, z, m, x, z, x, y, z, z, y, o, y, x, o, o, x, m];
    let glb = threes(&around).unwrap();
    assert_eq!(glb.parts[0].mesh.mesh().triangles().len(), 6);
    // it is closed, and the needle takes nothing from it
    assert_near(only_solid(&glb, 0).volume(), 8000.0 / 6.0, 1e-9);
}

#[test]
fn what_a_hidden_node_holds_is_counted_and_not_read() {
    let hide = r#""extensions":{"KHR_node_visibility":{"visible":false}}"#;
    let show = hide.replace("false", "true");
    let nodes = format!(
        r#"[{{"mesh":0,"name":"a"}},{{"children":[2,3],{hide}}},{{"mesh":0,"skin":0}},{{"mesh":0,{show}}},{{"mesh":0,"name":"b",{show}}}]"#
    );
    let rest = format!(r#"{MESH},"extensionsRequired":["KHR_node_visibility"],"nodes":{nodes}"#);
    assert_eq!(names(&rest), ("a b".to_owned(), 2));
    let hidden = brick_file(&format!(r#"{MESH},"nodes":[{{"mesh":0,{hide}}}]"#));
    assert_eq!(read(&hidden).err(), Some(Kind::Empty.into()));
}

#[test]
fn the_largest_number_of_its_kind_is_no_corner_also_when_there_are_as_many_places() {
    // 300 places, so that 255 could be one of them. The first three corners make a triangle
    let mut bytes = vec![0; 3600];
    for (at, byte) in [(14, 0x80), (15, 0x3F), (30, 0x80), (31, 0x3F)] {
        bytes[at] = byte;
    }
    bytes.extend([0, 1, 2, 0, 1, 255]);
    let text = format!(
        r#"{{"asset":{{"version":"2.0"}},"buffers":[{{"byteLength":3606}}],"bufferViews":[{{"buffer":0,"byteLength":3600}},{{"buffer":0,"byteOffset":3600,"byteLength":6}}],"accessors":[{{"bufferView":0,"componentType":5126,"count":300,"type":"VEC3"}},{{"bufferView":1,"componentType":5121,"count":6,"type":"SCALAR"}}],{MESH},"nodes":[{{"mesh":0}}]}}"#
    );
    let error = Some(Kind::BadEntry.at(Accessor, 1));
    assert_eq!(read(&file(&text, &bytes)).err(), error);
    bytes[3605] = 254;
    assert_eq!(read(&file(&text, &bytes)).err(), None);
}

#[test]
fn a_long_name_keeps_its_start() {
    let name = format!("x{}", "ø".repeat(600));
    let nodes = format!(r#"{MESH},"nodes":[{{"mesh":0,"name":"{name}"}}]"#);
    let glb = read(&brick_file(&nodes)).unwrap();
    assert_eq!(glb.parts[0].name, name[..999]);
}

#[test]
fn a_place_is_said_as_the_format_writes_it() {
    let error = Kind::BadEntry.at(View, 3).to_string();
    let words =
        "bufferViews[3]: the numbers of this entry do not fit each other or the rest of the file";
    assert_eq!(error, words);
    assert_eq!(Line(3).to_string(), "line 3");
}
