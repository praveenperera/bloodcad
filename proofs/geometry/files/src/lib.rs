//! What the hunts share: designs through the public path, and the judge asked about their files

pub mod narrow;

use feruscad::{
    Answer, Body, Design, Direction, Exceptions, Move, Part, Printer, Solid, Subject, degrees, mm,
};
use feruscad_check::{Limits, Model};
use feruscad_kernel as kernel;

/// A block with its lowest corner at a place
pub fn block(size: [f64; 3], low: [f64; 3]) -> Solid {
    let middle = |i: usize| mm(low[i] + size[i] / 2.0);
    let [x, y, z] = size.map(mm);
    Solid::block(x, y, z, (middle(0), middle(1), middle(2))).unwrap()
}

/// A bore along a direction, from a place on
pub fn rod(radius: f64, long: f64, from: [f64; 3], way: Direction) -> Solid {
    let to = [
        from[0] + long * way.x(),
        from[1] + long * way.y(),
        from[2] + long * way.z(),
    ];
    let point = |[x, y, z]: [f64; 3]| (mm(x), mm(y), mm(z));
    Solid::cylinder_along(mm(radius), point(from), point(to)).unwrap()
}

/// All answers of `verify`, whether or not they hold
pub fn answers(part: Part) -> Vec<Answer> {
    let design = Design::new(&Printer::unmeasured(), vec![part], vec![], vec![]).unwrap();
    match design.verify(&Exceptions::none()) {
        Ok(v) => v.report().answers.to_vec(),
        Err(r) => r.report.answers.to_vec(),
    }
}

/// The answers about one subject
pub fn about(part: Part, subject: Subject) -> Vec<Answer> {
    let all = answers(part).into_iter();
    all.filter(|a| a.subject == subject).collect()
}

/// A part of one body
pub fn part(solid: &Solid) -> Part {
    Part::new("thing", solid).unwrap()
}

/// What the judge says about lines of facts and binary STL bytes
pub fn judged(stl: &[u8], lines: &str) -> String {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("thing.stl"), stl).unwrap();
    match Model::load(folder.path(), &Limits::USUAL) {
        Ok(model) => model
            .measure(lines)
            .map_or_else(|e| e.to_string(), |j| j.told),
        Err(e) => e.to_string(),
    }
}

/// The STL file of a body as the export writes it
pub fn stl_of(solid: &Solid) -> Vec<u8> {
    let design = Design::new(&Printer::unmeasured(), vec![part(solid)], vec![], vec![]).unwrap();
    let ids: Vec<String> = match design.clone().verify(&Exceptions::none()) {
        Ok(_) => Vec::new(),
        Err(r) => r.report.open().map(Answer::id).collect(),
    };
    let done = design.verify(&Exceptions::named(ids)).unwrap();
    let files = done.files().unwrap();
    let file = files.iter().find(|f| f.path().ends_with(".stl")).unwrap();
    file.bytes().to_vec()
}

/// A body of its own
pub fn body(name: &str, solid: &Solid, slot: u32) -> Body {
    let ink = feruscad::Filament::new(slot, name, feruscad::Color::rgb(1, 2, 3)).unwrap();
    Body::new(name, solid, &ink).unwrap()
}

/// A stair of so many steps, and a post on its end with a neck 0.2 mm wide from z 20 to 21
pub fn stair(steps: u32) -> Solid {
    let rise = 15.0 / f64::from(steps);
    let mut at = vec![
        kernel::v2(0.0, 0.0),
        kernel::v2(0.1 * f64::from(steps) + 5.0, 0.0),
    ];
    let mut x = 0.1 * f64::from(steps) + 5.0;
    let mut z = 15.0;
    at.push(kernel::v2(x, z));
    x -= 5.0;
    for _ in 0..steps {
        at.push(kernel::v2(x, z));
        z -= rise;
        x -= 0.1;
        if z > 1e-9 {
            at.push(kernel::v2(x + 0.1, z));
        }
    }
    let outline = kernel::Loop::polygon(&at).unwrap();
    let flat = kernel::extrude(
        &kernel::Profile::new(outline).unwrap(),
        200.0,
        kernel::Tolerance::STANDARD,
    )
    .unwrap();
    let upright = Solid::from(flat)
        .moved(Move::turn(degrees(90.0), Direction::X))
        .unwrap();
    let end = 0.1 * f64::from(steps);
    let post = [
        ([3.0, 3.0, 6.0], 14.0),
        ([0.2, 0.2, 2.0], 19.5),
        ([3.0, 3.0, 19.0], 21.0),
    ];
    post.iter().fold(upright, |s, &(size, z)| {
        s.join(&block(
            size,
            [end + 2.5 - size[0] / 2.0, -100.0 - size[1] / 2.0, z],
        ))
        .unwrap()
    })
}
