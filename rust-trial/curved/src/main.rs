//! Drilled and rounded blocks with Truck: written to STEP, read again, and cut into triangles
//!
//! `curved CASE FOLDER` makes one part, `curved list` names them. The volume is held against a formula

use std::{collections::HashMap, env, error::Error, f64::consts::PI, fs, time::Instant};
use truck_meshalgo::prelude::*;
use truck_modeling::{Curve, Leader, Solid, Surface, Wire, builder};
use truck_shapeops::{and, or};
use truck_stepio::{
    r#in::{Table, ruststep},
    out::{CompleteStepDisplay, StepHeaderDescriptor, StepModel},
};
use truck_topology::compress::CompressedSolid;

type Fault = Box<dyn Error>;

/// How far the triangles and the crossing curves may be off, in mm
const TOLERANCE: f64 = 0.01;

/// A part, the volume it should have, and the area of its curved faces
struct Case {
    solid: Solid,
    volume: f64,
    curved: f64,
}

fn block(x: f64, y: f64, z: f64) -> Solid {
    let v = builder::vertex(Point3::origin());
    let e = builder::tsweep(&v, Vector3::unit_x() * x);
    builder::tsweep(&builder::tsweep(&e, Vector3::unit_y() * y), Vector3::unit_z() * z)
}

/// A round rod from `foot` along `way`
fn rod(foot: Point3, way: Vector3, radius: f64) -> Result<Solid, Fault> {
    let side = if way.x.abs() < 0.9 * way.magnitude() { Vector3::unit_x() } else { Vector3::unit_y() };
    let out = way.cross(side).normalize() * radius;
    let rim: Wire = builder::rsweep(&builder::vertex(foot + out), foot, way.normalize(), Rad(7.0));
    Ok(builder::tsweep(&builder::try_attach_plane(&[rim])?, way))
}

/// `solid` without `tool`
fn cut(solid: &Solid, tool: &Solid, within: f64) -> Result<Solid, Fault> {
    let mut tool = tool.clone();
    tool.not();
    and(solid, &tool, within).ok_or_else(|| "the cut gave nothing".into())
}

/// A block with rounded upright edges, from a drawn outline
fn rounded(x: f64, y: f64, z: f64, r: f64) -> Result<Solid, Fault> {
    let at = |x, y| builder::vertex(Point3::new(x, y, 0.0));
    let v = [at(r, 0.0), at(x - r, 0.0), at(x, r), at(x, y - r), at(x - r, y), at(r, y), at(0.0, y - r), at(0.0, r)];
    let d = r * (1.0 - 0.5f64.sqrt());
    let turn = [(x - d, d), (x - d, y - d), (d, y - d), (d, d)];
    let mut edges = vec![];
    for i in 0..4 {
        edges.push(builder::line(&v[2 * i], &v[2 * i + 1]));
        let through = Point3::new(turn[i].0, turn[i].1, 0.0);
        edges.push(builder::circle_arc(&v[2 * i + 1], &v[(2 * i + 2) % 8], through));
    }
    Ok(builder::tsweep(&builder::try_attach_plane(&[edges.into()])?, Vector3::unit_z() * z))
}

/// What two equal round holes that cross at a right angle share
fn shared(r: f64) -> f64 {
    16.0 / 3.0 * r * r * r
}

const NAMES: [&str; 17] = [
    "block",
    "rod",
    "drilled",
    "drilled-fine",
    "drilled-flush",
    "drilled-blind",
    "drilled-blind-flush",
    "drilled-skew",
    "drilled-near-side",
    "drilled-touching-side",
    "drilled-through-edge",
    "drilled-crossed",
    "drilled-nine",
    "boss",
    "boss-flush",
    "rounded",
    "rounded-by-cuts",
];

fn case(name: &str) -> Result<Case, Fault> {
    let plate = block(40.0, 30.0, 10.0);
    let whole = 12_000.0;
    let up = Vector3::unit_z();
    let hole = |x: f64, y: f64, from: f64, to: f64, r: f64| rod(Point3::new(x, y, from), up * (to - from), r);
    let (r, hollow, wall) = (4.0, 16.0 * PI, 8.0 * PI);
    let made = |solid, volume, curved| Ok(Case { solid, volume, curved });
    match name {
        "block" => made(plate, whole, 0.0),
        "rod" => made(hole(0.0, 0.0, 0.0, 10.0, r)?, 10.0 * hollow, 10.0 * wall),
        "drilled" => made(cut(&plate, &hole(20.0, 15.0, -1.0, 11.0, r)?, 0.05)?, whole - 10.0 * hollow, 10.0 * wall),
        "drilled-fine" => {
            made(cut(&plate, &hole(20.0, 15.0, -1.0, 11.0, r)?, 0.005)?, whole - 10.0 * hollow, 10.0 * wall)
        }
        "drilled-flush" => {
            made(cut(&plate, &hole(20.0, 15.0, 0.0, 10.0, r)?, 0.05)?, whole - 10.0 * hollow, 10.0 * wall)
        }
        "drilled-blind" => made(cut(&plate, &hole(20.0, 15.0, 4.0, 11.0, r)?, 0.05)?, whole - 6.0 * hollow, 6.0 * wall),
        "drilled-blind-flush" => {
            made(cut(&plate, &hole(20.0, 15.0, 4.0, 10.0, r)?, 0.05)?, whole - 6.0 * hollow, 6.0 * wall)
        }
        "drilled-skew" => {
            // leaned by 30 degrees, so its way through the plate is longer by 1 / cos 30
            let way = Vector3::new(0.5, 0.0, 0.75f64.sqrt());
            let long = 10.0 / 0.75f64.sqrt();
            let tool = rod(Point3::new(20.0, 15.0, 5.0) - way * 12.0, way * 24.0, r)?;
            made(cut(&plate, &tool, 0.05)?, whole - long * hollow, long * wall)
        }
        "drilled-near-side" => {
            made(cut(&plate, &hole(4.2, 15.0, -1.0, 11.0, r)?, 0.05)?, whole - 10.0 * hollow, 10.0 * wall)
        }
        "drilled-touching-side" => {
            made(cut(&plate, &hole(4.0, 15.0, -1.0, 11.0, r)?, 0.05)?, whole - 10.0 * hollow, 10.0 * wall)
        }
        "drilled-through-edge" => {
            made(cut(&plate, &hole(0.0, 15.0, -1.0, 11.0, r)?, 0.05)?, whole - 5.0 * hollow, 5.0 * wall)
        }
        "drilled-crossed" => {
            // two holes of the same size through a taller block, their axes meet
            let tall = block(40.0, 30.0, 20.0);
            let one = cut(&tall, &rod(Point3::new(20.0, 15.0, -1.0), up * 22.0, r)?, 0.05)?;
            let two = cut(&one, &rod(Point3::new(20.0, -1.0, 10.0), Vector3::unit_y() * 32.0, r)?, 0.05)?;
            made(two, 24_000.0 - 50.0 * hollow + shared(r), 50.0 * wall)
        }
        "drilled-nine" => {
            let mut s = plate;
            for i in 0..9 {
                let (x, y) = (8.0 + 12.0 * f64::from(i % 3), 5.0 + 10.0 * f64::from(i / 3));
                s = cut(&s, &hole(x, y, -1.0, 11.0, 2.0)?, 0.05)?;
            }
            made(s, whole - 9.0 * 40.0 * PI, 9.0 * 40.0 * PI)
        }
        "boss" => {
            let s = or(&plate, &hole(20.0, 15.0, 5.0, 18.0, r)?, 0.05).ok_or("the union gave nothing")?;
            made(s, whole + 8.0 * hollow, 8.0 * wall)
        }
        "boss-flush" => {
            let s = or(&plate, &hole(20.0, 15.0, 10.0, 18.0, r)?, 0.05).ok_or("the union gave nothing")?;
            made(s, whole + 8.0 * hollow, 8.0 * wall)
        }
        "rounded" => made(rounded(40.0, 30.0, 10.0, 5.0)?, whole - 10.0 * (4.0 - PI) * 25.0, 100.0 * PI),
        "rounded-by-cuts" => {
            // what stands beside a round of 5 mm along the top edge is cut away: a square bar without a rod
            let bar = builder::translated(&block(42.0, 6.0, 6.0), Vector3::new(-1.0, -1.0, 5.0));
            let round = rod(Point3::new(-2.0, 5.0, 5.0), Vector3::unit_x() * 44.0, 5.0)?;
            let waste = cut(&bar, &round, 0.05)?;
            made(cut(&plate, &waste, 0.05)?, whole - 40.0 * (4.0 - PI) * 25.0 / 4.0, 40.0 * 2.5 * PI)
        }
        _ => Err("no such case".into()),
    }
}

/// Curves where two faces cross become splines
///
/// Truck writes them as `INTERSECTION_CURVE`, and its own reader does not know that word. The splines lie a little off
/// the faces, so triangles are made before
fn plain_curves(solid: &Solid) -> bool {
    let mut all = true;
    for edge in solid.boundaries().iter().flat_map(|s| s.edge_iter()) {
        let mut curve = edge.curve();
        if !matches!(curve, Curve::IntersectionCurve(_)) {
            continue;
        }
        curve.to_bspline_leader(TOLERANCE, 0.1, 20);
        match &curve {
            Curve::IntersectionCurve(c) if let Leader::BSpline(b) = c.leader() => {
                edge.set_curve(Curve::BSplineCurve(b.clone()));
            }
            _ => all = false,
        }
    }
    all
}

/// Corners at one place become one, triangles without area go
fn welded(mesh: &PolygonMesh, within: f64) -> Vec<[Point3; 3]> {
    let mut m = mesh.clone();
    m.put_together_same_attrs(within).remove_degenerate_faces();
    let p = m.positions();
    m.faces().triangle_iter().map(|t| t.map(|v| p[v.pos])).collect()
}

fn report(what: &str, mesh: &PolygonMesh, want: &Case, within: f64, path: &str) -> Result<(), Fault> {
    let tri = welded(mesh, within);
    let volume = tri.iter().map(|t| t[0].to_vec().dot(t[1].to_vec().cross(t[2].to_vec()))).sum::<f64>() / 6.0;
    let mut sides: HashMap<[[u64; 3]; 2], i32> = HashMap::new();
    let key = |p: Point3| [p.x, p.y, p.z].map(|c| (c + 0.0).to_bits());
    for t in &tri {
        for i in 0..3 {
            let (a, b) = (key(t[i]), key(t[(i + 1) % 3]));
            *sides.entry(if a < b { [a, b] } else { [b, a] }).or_default() += if a < b { 1 } else { -1 };
        }
    }
    let open = sides.values().filter(|&&n| n != 0).count();
    let slack = want.curved * TOLERANCE + 1e-6;
    let right = (volume - want.volume).abs() <= slack;
    println!(
        "  {what}: {} triangles, volume {volume:.3} of {:.3} ({}), {open} open sides",
        tri.len(),
        want.volume,
        if right { "right" } else { "WRONG" }
    );
    let mut out = vec![0; 80];
    out.extend((tri.len() as u32).to_le_bytes());
    for t in &tri {
        out.extend([0; 12]);
        for p in t {
            for c in [p.x, p.y, p.z] {
                out.extend((c as f32).to_le_bytes());
            }
        }
        out.extend([0; 2]);
    }
    fs::write(path, out)?;
    Ok(())
}

fn main() -> Result<(), Fault> {
    let args: Vec<String> = env::args().collect();
    if args.len() < 3 {
        println!("{}", NAMES.join("\n"));
        return Ok(());
    }
    let (name, folder) = (&args[1], &args[2]);
    let start = Instant::now();
    let part = case(name)?;
    let made = start.elapsed();
    let shape = format!("{:?}", part.solid.boundaries()[0].shell_condition());
    println!("{name}: made in {made:.1?}, shell {shape}, {} faces", part.solid.face_iter().count());
    let mesh = part.solid.triangulation(TOLERANCE).to_polygon();
    report("triangles", &mesh, &part, 1e-5, &format!("{folder}/{name}.stl"))?;

    if !plain_curves(&part.solid) {
        println!("  a crossing curve did not become a spline");
    }
    let small: CompressedSolid<Point3, Curve, Surface> = part.solid.compress();
    let step = CompleteStepDisplay::new(StepModel::from(&small), StepHeaderDescriptor::default()).to_string();
    fs::write(format!("{folder}/{name}.step"), &step)?;
    let file = ruststep::parser::parse(&step).map_err(|e| format!("own STEP not read: {e}"))?;
    let table = Table::from_data_section(&file.data[0]);
    let mut back = PolygonMesh::default();
    for shell in table.shell.values() {
        let shell = table.to_compressed_shell(shell).map_err(|e| format!("own STEP has no shell: {e:?}"))?;
        back.merge(shell.robust_triangulation(TOLERANCE).to_polygon());
    }
    report("from its STEP", &back, &part, TOLERANCE, &format!("{folder}/{name}-back.stl"))?;
    println!("  all in {:.1?}", start.elapsed());
    Ok(())
}
