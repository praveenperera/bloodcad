//! How often the checks for thin walls miss one on finished parts, against `narrow`
//!
//! `STLS` names a file with a path in each line. Without it there is nothing to do

use std::time::Instant;

use bloodcad::*;
use bloodcad_kernel::Taper;
use bloodcad_proofs_files::narrow::{Narrow, Walls};
use bloodcad_proofs_files::*;

const LIMITS: [f64; 6] = [0.5, 0.8, 1.2, 1.6, 2.0, 3.0];
const MARGIN: f64 = 0.1;

fn size(n: Option<Narrow>) -> f64 {
    n.map_or(f64::NAN, |n| n.size)
}

fn width(s: &Solid, least: Option<f64>) -> String {
    let p = part(s);
    let p = match least {
        Some(l) => p.with_least_width(mm(l)).unwrap(),
        None => p,
    };
    let all = about(p, Subject::BodyWidth);
    let of = |a: &Answer| {
        if a.is_warning {
            "warns".into()
        } else {
            format!("{:?}", a.verdict)
        }
    };
    all.iter().map(of).collect::<Vec<_>>().join("+")
}

fn judge(stl: &[u8], least: f64) -> &'static str {
    let told = judged(stl, &format!("wall min {least}\n"));
    match told.contains("no wall is thinner") {
        true => "right",
        false if told.contains("FAIL") => "thin",
        false => "?",
    }
}

#[test]
fn survey() {
    let Ok(list) = std::env::var("STLS") else {
        return;
    };
    println!(
        "name;triangles;levels;own;rise;own level;kernel;sdk;sdk at own+0.1;judge at own+0.1;wrong limits;own ms;kernel ms;sdk ms;judge ms;quick ms;own at;level at"
    );
    for path in std::fs::read_to_string(list).unwrap().lines() {
        let bytes = std::fs::read(path).unwrap();
        let name: String = path.split('/').rev().take(3).collect::<Vec<_>>().join("<");
        let made = MeshFile::stl(&bytes, FileUnit::Millimeter).and_then(|f| f.solid());
        let s = match made {
            Ok(s) => s,
            Err(e) => {
                println!("{name};no solid: {}", e.code.as_str());
                continue;
            }
        };
        let faces: Vec<_> = s
            .kernel()
            .places()
            .map(|t| t.map(|p| [p.x, p.y, p.z]))
            .collect();
        let mut levels: Vec<i64> = faces
            .iter()
            .filter(|f| f[0][2] == f[1][2] && f[1][2] == f[2][2])
            .map(|f| (f[0][2] * 1e4) as i64)
            .collect();
        levels.sort_unstable();
        levels.dedup();
        let now = Instant::now();
        let walls = Walls::new(faces);
        let own = walls.thinnest(3.2, |_| true);
        let own_ms = now.elapsed().as_millis();
        let quick = [0.5, 1.0, 2.0].map(|most| {
            let now = Instant::now();
            walls.thinnest(most, |_| true);
            now.elapsed().as_millis()
        });
        // where the way is level, a level cut has that width
        let level = walls.thinnest(3.2, |n| n.rise() < 0.01);
        let now = Instant::now();
        let kernel = s
            .kernel()
            .thinnest(Taper::STANDARD)
            .unwrap()
            .wall
            .map_or(f64::NAN, |w| w.size);
        let kernel_ms = now.elapsed().as_millis();
        let now = Instant::now();
        let sdk = width(&s, None);
        let sdk_ms = now.elapsed().as_millis();
        let at = level.map_or(String::new(), |n| width(&s, Some(n.size + MARGIN)));
        let now = Instant::now();
        let close = own.map_or("", |n| judge(&bytes, n.size + MARGIN));
        let judge_ms = now.elapsed().as_millis();
        let wrong: Vec<f64> = LIMITS
            .into_iter()
            .filter(|&l| size(own) < l - 0.05 && judge(&bytes, l) == "right")
            .collect();
        println!(
            "{name};{};{};{:.4};{:.2};{:.4};{kernel:.4};{sdk};{at};{close};{wrong:?};{own_ms};{kernel_ms};{sdk_ms};{judge_ms};{quick:?};{:?};{:?}",
            s.kernel().triangle_count(),
            levels.len(),
            size(own),
            own.map_or(0.0, |n| n.rise()),
            size(level),
            own.map(|n| n.ends),
            level.map(|n| n.ends)
        );
    }
}
