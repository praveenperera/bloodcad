//! Walls and offsets of handles between smooth sections, whose rounds leave tiny steps along their
//! seams

use crate::Affine2;
use crate::offset::even::Stay;
use crate::offset::layer::{Layer, LayerSide, LayerSpec};
use crate::path::Loop;
use crate::pick::FaceReach;
use crate::plane::Direction;
use crate::primitive::{BoxPosition, RoundOptions, block, cylinder};
use crate::profile::Profile;
use crate::solid::Solid;
use crate::sweep::{
    LoftCourse, LoftOptions, Section, SweepChange, SweepOptions, SweepStop, loft_shaped,
    sweep_between,
};
use crate::tolerance::Tolerance;
use crate::vector::{ORIGIN, V3, v3};
use crate::wire::Wire;

fn smooth(tolerance: Tolerance) -> LoftOptions {
    LoftOptions {
        course: LoftCourse::SMOOTH,
        tolerance,
        ..LoftOptions::default()
    }
}

fn oval(x: f64, y: f64) -> Loop {
    Loop::ellipse(x, y).unwrap()
}

/// A handle that is thinner at its ends, with a round of 3 mm at the lower one
pub(in crate::offset) fn waisted_handle(tolerance: Tolerance) -> Solid {
    let cuts: Vec<Section> = (0..=8)
        .map(|i| {
            let z = 7.5 * f64::from(i);
            let by = (z - 30.0) / 30.0;
            let slim = 3.0 * by * by;
            let outline = Profile::new(oval(15.0 - slim, 11.0 - slim)).unwrap();
            Section::at_height(outline, z)
        })
        .collect();
    let s = loft_shaped(&cuts, &smooth(tolerance)).unwrap();
    let rim = s.edges_at(&[v3(12.0, 0.0, 0.0)]).unwrap();
    s.fillet(&rim, 3.0, tolerance).unwrap()
}

pub(in crate::offset) fn handle_fineness() -> Tolerance {
    Tolerance::new(0.03, 12.0).unwrap()
}

/// Checks that a part is closed, in one piece, does not cross itself and has no passage through it
#[track_caller]
fn assert_sound(made: &Solid) {
    assert!(made.to_mesh().to_solid().is_ok());
    assert_eq!(made.self_crossing(), Ok(None));
    assert_eq!((made.shell_count(), made.euler()), (1, 2));
}

fn count_triangles(l: Layer<'_>) -> usize {
    let pieces = l.pieces().unwrap();
    pieces.iter().map(Solid::triangle_count).sum()
}

fn top(s: &Solid) -> crate::chosen::ChosenFaces {
    s.faces_at(&[v3(0.0, 0.0, 60.0)], FaceReach::Smooth)
        .unwrap()
}

#[test]
fn tiny_steps_along_a_seam_get_no_rounds() {
    let t = handle_fineness();
    let s = waisted_handle(t);
    let kept = s.all_kept();
    let spec = LayerSpec::new(LayerSide::Inside, 3.0, t).unwrap();
    let l = Layer::new(&s, &kept, spec).unwrap();
    let base = l.evened(Stay::Flat).unwrap().unwrap();
    let even = base.layer();
    // no farther off than the tolerance, both ways
    assert!(even.solid.stays_near(&s.facets(), 0.03).unwrap());
    assert!(s.stays_near(&even.solid.facets(), 0.03).unwrap());
    assert!(even.evened(Stay::Flat).unwrap().is_none());
    let [less, all] = [even, l].map(|l| count_triangles(l) as f64);
    assert!(less < 0.8 * all, "{less} of {all}");
}

#[test]
fn a_wall_thicker_than_the_round_is_no_deeper_than_asked() {
    let t = handle_fineness();
    let s = waisted_handle(t);
    let made = s.offset(-4.0, t).unwrap();
    let old = s.nearby();
    let (mut least, mut most) = (4.0_f64, 4.0_f64);
    // corners alone are not enough, as a large facet can be too far off between them
    for x in made.triangles().map(|i| made.triangle(i)) {
        for j in 0..=6 {
            for k in 0..=6 - j {
                let (u, v) = (f64::from(j) / 6.0, f64::from(k) / 6.0);
                let p = x[0] * u + x[1] * v + x[2] * (1.0 - u - v);
                let gap = old.nearest(p).distance_to(p);
                least = least.min(gap);
                most = most.max(gap);
            }
        }
    }
    assert!(least > 3.97 && most < 4.03, "{least} to {most}");
}

fn open_area(l: Layer<'_>) -> f64 {
    let open = l.solid.triangles().filter(|&t| !l.kept[t]);
    open.map(|t| 0.5 * l.solid.normal(t).len()).sum()
}

#[test]
fn steps_beside_an_open_face_stay() {
    let t = handle_fineness();
    let s = waisted_handle(t);
    let kept = s.all_but(&top(&s)).unwrap();
    let spec = LayerSpec::new(LayerSide::Inside, 3.0, t).unwrap();
    let l = Layer::new(&s, &kept, spec).unwrap();
    let base = l.evened(Stay::Flat).unwrap().unwrap();
    // the open face is as large as before
    let (before, after) = (open_area(l), open_area(base.layer()));
    assert!(before > 100.0 && (before - after).abs() < 1e-6);
    let made = s.shell(&top(&s), 3.0, t).unwrap();
    assert_sound(&made);
    assert!((made.bounds().high.z - 60.0).abs() < 1e-9);
}

#[test]
fn a_wall_ends_exactly_in_the_plane_of_the_open_face() {
    let t = Tolerance::new(0.05, 12.0).unwrap();
    let s = waisted_handle(t);
    let kept = s.all_but(&top(&s)).unwrap();
    let spec = LayerSpec::new(LayerSide::Outside, 3.0, t).unwrap();
    let l = Layer::new(&s, &kept, spec).unwrap();
    // the side of the handle leans there, and facets around a point ask for slightly different moves
    let plan = l.plan();
    let on_rim = s
        .corners()
        .ids()
        .filter(|&h| kept[h.triangle()] && (s.corner(h).z - 60.0).abs() <= 1e-9);
    let mut count = 0;
    for h in on_rim {
        let place = plan.place(h);
        assert!(plan.near[place].z.abs() < 1e-12 && plan.far[place].z.abs() < 1e-12);
        count += 1;
    }
    assert!(count > 50, "{count}");
    // a wall that rose above it by a hair left a film with four holes on the handle
    let made = s.shell_around(&top(&s), 3.0, t).unwrap();
    assert_sound(&made);
    assert_eq!(made.bounds().high.z, 60.0);
}

#[test]
fn a_layer_goes_past_every_facet_of_a_round_side_where_it_ends() {
    let t = Tolerance::new(0.05, 12.0).unwrap();
    let cuts: Vec<Section> = (0..=4)
        .map(f64::from)
        .map(|i| {
            let outline = oval(15.0 - 0.5 * i, 9.0).moved(Affine2::turn(12.0 * i));
            Section::at_height(Profile::new(outline.unwrap()).unwrap(), 5.0 * i)
        })
        .collect();
    let s = loft_shaped(&cuts, &smooth(t)).unwrap();
    let kept = s
        .triangles()
        .map(|i| s.normal(i).unit().z > 0.99999 && s.triangle(i)[0].z > 19.9)
        .collect();
    // the side is twisted, so its two facets at a corner lean in different ways
    let spec = LayerSpec::new(LayerSide::Inside, 2.0, t).unwrap();
    let l = Layer::new(&s, &kept, spec).unwrap();
    let plan = l.plan();
    let mut count = 0;
    for h in s.corners().ids().filter(|h| kept[h.triangle()]) {
        let place = plan.place(h);
        let (near, far) = (plan.near[place], plan.far[place]);
        assert!((far.z + 2.0).abs() < 1e-9, "{far:?}");
        let around = s
            .corners()
            .ids()
            .filter(|&k| s.corners()[k] == s.corners()[h]);
        for k in around.flat_map(|side| [side, side.before()]) {
            let beside = s.pair()[k].triangle();
            if !kept[k.triangle()] || kept[beside] {
                continue;
            }
            let n = s.normal(beside).unit();
            let least = l.spec.skin - 1e-9;
            assert!(near.dot(n) > least && far.dot(n) > least);
            count += 1;
        }
    }
    assert!(count > 60, "{count}");
}

#[test]
fn a_wall_without_tiny_steps_still_reaches_the_foot_of_an_open_riser() {
    let t = Tolerance::new(0.05, 12.0).unwrap();
    let stood = |size: V3, at: V3| block(size, BoxPosition::Corner(at)).unwrap();
    // two steps on top of a handle, whose round brings the tiny steps
    let stair = stood(v3(60.0, 40.0, 30.0), v3(-20.0, -20.0, 50.0))
        .union(&stood(v3(20.0, 40.0, 20.0), v3(-20.0, -20.0, 80.0)))
        .unwrap();
    let options = RoundOptions {
        at: v3(26.0, 0.0, 70.0),
        tolerance: t,
        ..RoundOptions::default()
    };
    let post = cylinder(10.0, 20.0, options).unwrap();
    let s = waisted_handle(t)
        .union(&stair)
        .unwrap()
        .union(&post)
        .unwrap();
    let riser = s
        .faces_at(&[ORIGIN + v3(0.0, 0.0, 90.0)], FaceReach::Smooth)
        .unwrap();
    let made = s.shell(&riser, 3.0, t).unwrap();
    assert!(made.to_mesh().to_solid().is_ok());
    assert_eq!(made.self_crossing(), Ok(None));
    // the wall under the tread at 80 mm starts in the plane of the riser at 0
    for y in [-10.0, 0.0, 10.0] {
        assert!(made.contains(v3(0.02, y, 78.5)));
        assert!(!made.contains(v3(-0.02, y, 78.5)));
        assert!(!made.contains(v3(0.02, y, 76.9)));
    }
}

#[test]
fn the_sides_of_an_oval_sharper_than_its_wall_take_few_pieces() {
    let stop = |outline, at| SweepStop {
        profile: Profile::new(outline).unwrap(),
        at,
    };
    let stops = [stop(oval(13.0, 13.0), 0.0), stop(oval(6.2, 19.0), 1.0)];
    let path = Wire::line(ORIGIN, v3(0.0, 0.0, 28.0)).unwrap();
    let options = SweepOptions {
        up: Direction::Y,
        ..SweepOptions::default()
    };
    let pipe = sweep_between(&stops, &path, SweepChange::Straight, &options).unwrap();
    let ends = pipe.triangles().map(|i| pipe.normal(i).unit().z.abs());
    let kept = ends.map(|z| z < 0.99999).collect();
    let spec = LayerSpec::new(LayerSide::Inside, 2.4, Tolerance::STANDARD).unwrap();
    let l = Layer::new(&pipe, &kept, spec).unwrap();
    // the two sides beside the tip cross behind it, and part there. Halves by place would come to
    // over a thousand pieces
    let count = l.pieces().unwrap().len();
    assert!(count < 250, "{count}");
}
