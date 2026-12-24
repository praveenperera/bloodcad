//! GLB files with nested places, materials and all kinds of numbers

use bloodcad_kernel::{Affine, V3};

use super::super::Contents;
use super::super::damage::Damage;
use super::super::meshes::Prism;
use super::{Thing, some_place, some_things};
use crate::dice::Dice;

const MATERIALS: [&str; 6] = [
    "{}",
    r#"{"name":"red","pbrMetallicRoughness":{"baseColorFactor":[1,0,0,1]}}"#,
    r#"{"pbrMetallicRoughness":{"baseColorFactor":[0.21,0.5,0.01,0.5],"metallicFactor":0}}"#,
    r#"{"pbrMetallicRoughness":{"baseColorTexture":{"index":0}}}"#,
    r#"{"extensions":{"KHR_materials_pbrSpecularGlossiness":{}}}"#,
    r#"{"pbrMetallicRoughness":{"roughnessFactor":0.3},"alphaMode":"OPAQUE"}"#,
];

/// The binary part with its views and accessors
#[derive(Default)]
struct Body {
    bytes: Vec<u8>,
    views: Vec<String>,
    accessors: Vec<String>,
}

impl Body {
    /// Adds rows of numbers and gives the number of their accessor
    fn add(
        &mut self,
        rows: &[u8],
        code: u32,
        count: usize,
        width: &str,
        stride: Option<usize>,
    ) -> usize {
        self.bytes.resize(self.bytes.len().next_multiple_of(4), 0);
        let (start, len) = (self.bytes.len(), rows.len());
        self.bytes.extend(rows);
        let stride = stride.map_or(String::new(), |s| format!(r#","byteStride":{s}"#));
        let view = self.views.len();
        self.views.push(format!(
            r#"{{"buffer":0,"byteOffset":{start},"byteLength":{len}{stride}}}"#
        ));
        self.accessors.push(format!(
            r#"{{"bufferView":{view},"componentType":{code},"count":{count},"type":"{width}"}}"#
        ));
        self.accessors.len() - 1
    }

    /// Places in 32 bits, sometimes with room for something else between them
    fn add_places(&mut self, d: &mut Dice, points: impl Iterator<Item = V3>) -> usize {
        let gap = if d.one_in(3) { 4 } else { 0 };
        let mut rows = Vec::new();
        let mut count = 0;
        for V3 { x, y, z } in points {
            rows.extend([x, y, z].into_iter().flat_map(|x| (x as f32).to_le_bytes()));
            rows.extend(&[7; 4][..gap]);
            count += 1;
        }
        self.add(&rows, 5126, count, "VEC3", (gap > 0).then_some(12 + gap))
    }

    fn add_order(&mut self, d: &mut Dice, order: &[usize]) -> usize {
        let (code, bytes) = [(5121, 1), (5123, 2), (5125, 4)][d.row(3)];
        let rows: Vec<u8> = order
            .iter()
            .flat_map(|n| n.to_le_bytes().into_iter().take(bytes))
            .collect();
        self.add(&rows, code, order.len(), "SCALAR", None)
    }
}

/// The triangles of a prism in one to three groups with materials
fn mesh(d: &mut Dice, body: &mut Body, prism: &Prism, name: usize) -> String {
    let triangles = prism.triangles();
    let material = |d: &mut Dice| match d.row(MATERIALS.len() + 1) {
        0 => String::new(),
        m => format!(r#","material":{}"#, m - 1),
    };
    let groups: Vec<String> = if d.one_in(4) {
        // sides one by one as fans, with places of their own
        let fans = prism.sides.iter().map(|side| {
            let places = body.add_places(d, side.iter().map(|&i| prism.points[i]));
            let material = material(d);
            format!(r#"{{"attributes":{{"POSITION":{places}}},"mode":6{material}}}"#)
        });
        fans.collect()
    } else {
        let places = body.add_places(d, prism.points.iter().copied());
        let cut = d.row(triangles.len());
        let pieces = [&triangles[..cut], &triangles[cut..]];
        let lists = pieces.into_iter().filter(|p| !p.is_empty()).map(|p| {
            let order = body.add_order(d, p.as_flattened());
            let material = material(d);
            format!(r#"{{"attributes":{{"POSITION":{places}}},"indices":{order}{material}}}"#)
        });
        lists.collect()
    };
    let name = if d.one_in(2) {
        format!(r#""name":"mesh {name}","#)
    } else {
        String::new()
    };
    format!(r#"{{{name}"primitives":[{}]}}"#, groups.join(","))
}

/// The members of a node for its place, as a matrix or in steps
fn place(d: &mut Dice) -> (String, f64) {
    match d.pick(3) {
        0 => (String::new(), 1.0),
        1 => {
            let (Affine { x, y, z, origin }, grown) = some_place(d);
            let row = |p: V3, last: u8| format!("{},{},{},{last}", p.x, p.y, p.z);
            let rows = [row(x, 0), row(y, 0), row(z, 0), row(origin, 1)];
            (format!(r#","matrix":[{}]"#, rows.join(",")), grown)
        }
        _ => {
            let mut size = || d.between(0.3, 2.0) * if d.one_in(5) { -1.0 } else { 1.0 };
            let [x, y, z] = [size(), size(), size()];
            let mut turn = [0.0; 4].map(|_: f64| d.between(-1.0, 1.0));
            turn[3] += 1.5;
            let len = turn.iter().map(|q| q * q).sum::<f64>().sqrt();
            let [a, b, c, w] = turn.map(|q| q / len);
            let V3 { x: u, y: v, z: s } = d.shift(3.0);
            let text = format!(
                r#","scale":[{x},{y},{z}],"rotation":[{a},{b},{c},{w}],"translation":[{u},{v},{s}]"#
            );
            (text, (x * y * z).abs())
        }
    }
}

/// Places in the scene, which is a tree, so a group that comes twice is written twice
struct Scene<'a> {
    things: &'a [Thing],
    /// The number of the mesh of each prism
    meshes: Vec<usize>,
    nodes: Vec<String>,
    count: usize,
    volume: f64,
}

impl Scene<'_> {
    /// Adds a node for a thing in a place that changes volumes by `grown`, and gives its number
    fn add(&mut self, d: &mut Dice, row: usize, grown: f64) -> usize {
        let (place, own) = place(d);
        let grown = grown * own;
        let things = self.things;
        let inner = match &things[row] {
            Thing::Prism(p) => {
                self.count += 1;
                self.volume += p.volume * grown;
                format!(r#""mesh":{}"#, self.meshes[row])
            }
            Thing::Group(members) => {
                let children: Vec<String> = members
                    .iter()
                    .map(|&(row, ..)| self.add(d, row, grown).to_string())
                    .collect();
                format!(r#""children":[{}]"#, children.join(","))
            }
        };
        let number = self.nodes.len();
        let name = if d.one_in(2) {
            format!(r#","name":"node {number}""#)
        } else {
            String::new()
        };
        self.nodes.push(format!("{{{inner}{name}{place}}}"));
        number
    }
}

pub(in super::super) fn glb(d: &mut Dice, damage: &mut Damage) -> (Vec<u8>, Contents) {
    let things = some_things(d);
    let mut body = Body::default();
    let mut meshes = Vec::new();
    let mut numbers = Vec::new();
    for (i, thing) in things.iter().enumerate() {
        numbers.push(meshes.len());
        if let Thing::Prism(p) = thing {
            meshes.push(mesh(d, &mut body, p, i));
        }
    }
    let mut scene = Scene {
        things: &things,
        meshes: numbers,
        nodes: Vec::new(),
        count: 0,
        volume: 0.0,
    };
    let roots: Vec<String> = (0..1 + d.row(3))
        .map(|_| {
            let row = d.row(things.len());
            scene.add(d, row, 1.0).to_string()
        })
        .collect();
    let Scene {
        nodes,
        count,
        volume,
        ..
    } = scene;
    let scenes = match d.pick(3) {
        0 => String::new(),
        1 => format!(r#","scenes":[{{"nodes":[{}]}}]"#, roots.join(",")),
        _ => format!(
            r#","scene":1,"scenes":[{{}},{{"nodes":[{}]}}]"#,
            roots.join(",")
        ),
    };
    let text = format!(
        concat!(
            r#"{{"asset":{{"version":"2.0","generator":"a test"}},"buffers":[{{"byteLength":{}}}],"#,
            r#""bufferViews":[{}],"accessors":[{}],"materials":[{}],"meshes":[{}],"nodes":[{}]{}}}"#
        ),
        body.bytes.len(),
        body.views.join(","),
        body.accessors.join(","),
        MATERIALS.join(","),
        meshes.join(","),
        nodes.join(","),
        scenes,
    );
    let pieces = [
        "[",
        "{",
        "]",
        "},{",
        "\"mesh\":0,",
        "\"skin\":0,",
        "\"children\":[0],",
        "\"sparse\":{},",
        "\"normalized\":true,",
        "\"mode\":5,",
        "\"weights\":[1],",
        "\"extensions\":{\"KHR_node_visibility\":{\"visible\":false}},",
        "null,",
        "\\u00e4",
    ];
    // one time in four the numbers and the frame break, and else the text
    let on_bytes = damage.strikes() && damage.strikes();
    let mut text = if on_bytes {
        text
    } else {
        damage.text(text, &pieces)
    }
    .into_bytes();
    text.resize(text.len().next_multiple_of(4), b' ');
    body.bytes.resize(body.bytes.len().next_multiple_of(4), 0);
    let word = |n: usize| (n as u32).to_le_bytes();
    let out = [
        b"glTF".as_slice(),
        &word(2),
        &word(28 + text.len() + body.bytes.len()),
        &word(text.len()),
        b"JSON",
        &text,
        &word(body.bytes.len()),
        b"BIN\0",
        &body.bytes,
    ]
    .concat();
    let out = if on_bytes { damage.bytes(out) } else { out };
    // the format counts in meters
    (
        out,
        Contents::Parts {
            count,
            volume: volume * 1e9,
        },
    )
}
