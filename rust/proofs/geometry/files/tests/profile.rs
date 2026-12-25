//! What a narrow place is: how wide the material is above, below and beside it
//!
//! `STLS` names a file with a path in each line. Without it there is nothing to do

use feruscad::{FileUnit, MeshFile};
use feruscad_kernel::Taper;
use feruscad_proofs_files::narrow::Walls;

type P = [f64; 3];

/// Where a line through `p` along x' = (c, s) leaves and enters, on the level of `p`
fn hits(faces: &[[P; 3]], p: P, (c, s): (f64, f64)) -> Vec<f64> {
    let to = |q: P| {
        let (x, y) = (q[0] - p[0], q[1] - p[1]);
        [x * c + y * s, y * c - x * s, q[2] - p[2]]
    };
    let mut out = Vec::new();
    for f in faces {
        let t = f.map(to);
        // where the line, which is the x' axis, passes through the triangle seen along x'
        let side = |a: P, b: P| a[1] * b[2] - a[2] * b[1];
        let (u, v, w) = (side(t[1], t[2]), side(t[2], t[0]), side(t[0], t[1]));
        let is_in = (u > 0.0 && v > 0.0 && w > 0.0) || (u < 0.0 && v < 0.0 && w < 0.0);
        if is_in {
            out.push((u * t[0][0] + v * t[1][0] + w * t[2][0]) / (u + v + w));
        }
    }
    out.sort_by(f64::total_cmp);
    out
}

/// The width of the material that holds `p`, or nothing in the air
fn width(faces: &[[P; 3]], p: P, way: (f64, f64)) -> Option<f64> {
    let all = hits(faces, p, way);
    let before = all.iter().filter(|&&x| x < 0.0).count();
    (before % 2 == 1 && before < all.len()).then(|| all[before] - all[before - 1])
}

#[test]
fn profile() {
    let Ok(list) = std::env::var("STLS") else {
        return;
    };
    for path in std::fs::read_to_string(list).unwrap().lines() {
        let bytes = std::fs::read(path).unwrap();
        let s = MeshFile::stl(&bytes, FileUnit::Millimeter)
            .unwrap()
            .solid()
            .unwrap();
        let faces: Vec<[P; 3]> = s
            .kernel()
            .places()
            .map(|t| t.map(|p| [p.x, p.y, p.z]))
            .collect();
        let b = s.kernel().bounds();
        if let Some(w) = s.kernel().thinnest(Taper::STANDARD).unwrap().wall {
            println!("{path}\n  between faces {w:.4?}");
        }
        let walls = Walls::new(faces.clone());
        let Some(n) = walls.thinnest(3.2, |n| n.rise() < 0.01) else {
            continue;
        };
        let [a, z] = n.ends;
        let (x, y) = (z[0] - a[0], z[1] - a[1]);
        let long = (x * x + y * y).sqrt();
        let way = ((z[0] - a[0]) / long, (z[1] - a[1]) / long);
        // aside by odd bits, so that no line meets an edge
        let mid = [
            (a[0] + z[0]) / 2.0 + 1.3e-6,
            (a[1] + z[1]) / 2.0 + 1.7e-6,
            (a[2] + z[2]) / 2.0 + 1.1e-6,
        ];
        println!(
            "{path}\n  {:.4} mm at {a:.3?} to {z:.3?}, part from z {} to {}",
            n.size, b.low.z, b.high.z
        );
        let show = |w: Option<f64>| w.map_or("air".into(), |w| format!("{w:.3}"));
        let steps = [
            -2.0, -1.0, -0.5, -0.2, -0.1, -0.02, 0.0, 0.02, 0.1, 0.2, 0.5, 1.0, 2.0,
        ];
        let up = steps.map(|d| show(width(&faces, [mid[0], mid[1], mid[2] + d], way)));
        println!("  by height {}", up.join(" "));
        for dz in [-0.1, 0.1] {
            let beside = steps.map(|d| {
                show(width(
                    &faces,
                    [mid[0] - way.1 * d, mid[1] + way.0 * d, mid[2] + dz],
                    way,
                ))
            });
            println!("  along, {dz} from it: {}", beside.join(" "));
        }
    }
}
