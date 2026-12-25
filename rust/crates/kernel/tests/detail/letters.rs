use feruscad_kernel::trig::hypot;
use feruscad_kernel::{
    Affine2, Direction, Drawing, END_FACE, Font, Solid, Surface, TextAlign, TextOptions, Tolerance,
    v2, v3,
};

use super::made::{area_of, assert_one_body, corners, pointed, standing, upright};
use crate::support::assert_near;

const PLAIN: Tolerance = Tolerance::STANDARD;

/// A line of text in the middle over the place
fn name(text: &str, size: f64, bend: Option<f64>) -> Drawing {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../fonts/inter/Inter-Bold-subset.ttf"
    );
    let font = Font::parse(std::fs::read(path).unwrap()).unwrap();
    let options = TextOptions {
        size,
        align: TextAlign::Center,
        bend,
        ..TextOptions::default()
    };
    font.draw(text, &options).unwrap()
}

/// The number of the first face of each area of a drawing in the part that carries it
fn first_faces(d: &Drawing, part: &Solid) -> Vec<usize> {
    let mut next = part.face_count();
    d.profiles()
        .iter()
        .map(|area| {
            let first = next;
            next += 2 + area.loops().iter().map(|l| l.curves().len()).sum::<usize>();
            first
        })
        .collect()
}

/// The top face of an area whose faces begin at a number
fn top(s: &Solid, first: usize) -> feruscad_kernel::FaceNumber {
    let index = first + END_FACE.index();
    let found = s.face_numbers().iter().find(|f| f.index() == index);
    *found.unwrap()
}

#[test]
fn letters_in_a_steep_hole_come_out_whole() {
    // the caps of these two once kept a triangle without height
    let part = upright(40.0, 10.0)
        .cut(&pointed(20.0, 5.0, 10.0, PLAIN))
        .unwrap();
    let on = standing(&part, v3(0.0, -12.5, 5.0));
    let name = name("Va", 4.0, None);
    let s = part.engraved(name.profiles(), &on, 0.6, PLAIN).unwrap();
    assert_one_body(&s, &part);
    let taken = part.volume() - s.volume();
    assert_near(taken, name.area() * 0.6, name.area() * 0.05);
}

#[test]
fn a_name_goes_around_a_knob_letter_by_letter() {
    let part = upright(15.0, 12.0);
    let on = standing(&part, v3(0.0, -15.0, 6.0));
    let name = name("AB8%o", 8.0, None);
    let c = name.bounds().center();
    let name = name.moved(Affine2::shift(-c.x, -c.y)).unwrap();
    let up = part.raised(name.profiles(), &on, 0.8, PLAIN).unwrap();
    let down = part.engraved(name.profiles(), &on, 0.8, PLAIN).unwrap();
    let (area, slack) = (name.area(), name.area() * 0.022);
    let bent = 0.4 / 15.0;
    let added = up.volume() - part.volume();
    assert_near(added, area * 0.8 * (1.0 + bent), slack);
    let taken = part.volume() - down.volume();
    assert_near(taken, area * 0.8 * (1.0 - bent), slack);
    assert_one_body(&up, &part);
    assert_one_body(&down, &part);
    // every area has a face of its own. A percent sign has three
    let firsts = first_faces(&name, &part);
    assert_eq!(firsts.len(), 7);
    for (area, first) in name.profiles().iter().zip(firsts) {
        let f = top(&up, first);
        assert!(area_of(&up, f) > 0.9 * area.area());
        assert!(matches!(up.surface(f), Some(Surface::Cylinder { .. })));
    }
}

#[test]
fn a_bent_name_keeps_level_around_a_cone() {
    let part = pointed(18.0, 12.0, 14.0, PLAIN);
    let at = v3(0.0, -15.0, 7.0);
    let on = standing(&part, at);
    // the tip lies 42 above the base
    let bend = on.bend().unwrap();
    assert_near(bend, -hypot(35.0, 15.0), 1e-9);
    for (bend, is_level) in [(Some(bend), true), (None, false)] {
        let name = name("AAAAAA", 6.0, bend);
        let s = part.raised(name.profiles(), &on, 0.6, PLAIN).unwrap();
        let lowest: Vec<f64> = first_faces(&name, &part)
            .into_iter()
            .map(|first| {
                let points = corners(&s, top(&s, first));
                points.iter().fold(f64::INFINITY, |low, p| low.min(p.z))
            })
            .collect();
        assert_near(lowest[0], lowest[5], 0.1);
        let is_near = |a: f64, b: f64| (a - b).abs() <= 0.1;
        let found = is_near(lowest[0], lowest[3]) && is_near(lowest[5], lowest[2]);
        assert_eq!(found, is_level, "{lowest:?}");
    }
    // upside down, and on a cylinder
    let upside_down = part.skin_at(at, Direction::Z.reversed()).unwrap();
    assert_near(upside_down.bend().unwrap(), -bend, 1e-9);
    let rod = upright(5.0, 5.0);
    assert_eq!(standing(&rod, v3(5.0, 0.0, 2.0)).bend(), None);
    assert!(on.point(on.place(v2(0.0, 0.0), 0.0)).len() < 1e-9);
}
