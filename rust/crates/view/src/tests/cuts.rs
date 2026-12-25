//! Planes that open parts up

use std::f64::consts::SQRT_2;

use feruscad_kernel::{BoxPosition, Solid, block as solid_block, v3};

use crate::layer::{Seen, Spare};
use crate::scene::Scene;
use crate::sheet::layout::Table;
use crate::test_support::{
    Heap, at, ball, block, corners_of, drawn, hollow, is_near, is_paper, is_yellow,
};
use crate::{Cut, Mesh, Part, Sheet, SheetError, Side, View, usual_cut};

/// Area of the cut face in mm², counted in samples
fn cut_area(parts: &[Part], cut: Cut) -> f64 {
    let scene = Scene::new(parts, None, &[], None).unwrap();
    let table = Table {
        columns: 1,
        gap: 0,
        wide: 900,
        high: 700,
        size: 2,
    };
    let frames = table.lay_out(&[View::Cut(cut)], &scene);
    let layer = frames[0]
        .surfaces(&scene, &mut Spare::default())
        .unwrap()
        .solid;
    let is_material =
        |o: &&crate::layer::Owner| matches!(o.seen(), Seen::CutFace(_) | Seen::Shared);
    let count = layer.owner.iter().filter(is_material).count();
    count as f64 / (frames[0].scale * frames[0].scale * 9.0)
}

#[test]
fn a_cut_shows_walls_and_a_sealed_cavity() {
    let parts = [hollow().part("box")];
    for (cut, area, slack) in [
        (Cut::y(0.0), 50.0 * 30.0 - 46.0 * 26.0, 2.0),
        (Cut::x(3.0), 40.0 * 30.0 - 36.0 * 26.0, 2.0),
        (Cut::z(14.0), 50.0 * 40.0, 3.0),
        (Cut::z(0.0).flipped(), 50.0 * 40.0 - 46.0 * 36.0, 3.0),
    ] {
        assert!(is_near(cut_area(&parts, cut), area, slack), "{cut:?}");
    }
    // a cut across two opposite edges of a cube is a rectangle of 10 by 10 times the root of 2
    let cube = [block(at(0.0, 0.0, 0.0), at(10.0, 10.0, 10.0)).part("cube")];
    let slant = Cut::plane(at(5.0, 5.0, 5.0), at(1.0, 1.0, 0.0)).unwrap();
    assert!(is_near(cut_area(&cube, slant), 100.0 * SQRT_2, 1.0));
    let cut = Cut::y(0.0);
    let d = drawn(&hollow(), &[View::Cut(cut), View::Opened(cut)]);
    for pane in [0, 1] {
        assert!(is_yellow(d.color_at(pane, at(-24.0, 0.0, 3.0))));
        let inside = d.color_at(pane, at(0.0, 0.0, 0.0));
        assert!(!is_yellow(inside) && !is_paper(inside));
    }
}

#[test]
fn a_cut_along_a_face_neither_fills_it_nor_leaves_its_outline() {
    // the upper block ends where the lower one begins, so one of them goes and the other stays whole
    let mut list = vec![
        block(at(0.0, 0.0, 0.0), at(10.0, 10.0, 5.0)).part("low"),
        block(at(20.0, 0.0, 5.0), at(30.0, 10.0, 10.0)).part("high"),
    ];
    let cut = Cut::z(5.0);
    assert_eq!(cut_area(&list, cut), 0.0);
    // a sheet wants a cut to go through something
    list.push(block(at(40.0, 0.0, 0.0), at(50.0, 10.0, 10.0)).part("both"));
    let sheet = Sheet::new("faces", list).with_views(vec![View::Cut(cut)]);
    let d = sheet.draw().unwrap();
    assert!(is_yellow(d.color_at(0, at(45.0, 5.0, 5.0))));
    assert!(!is_paper(d.color_at(0, at(5.0, 5.0, 5.0))));
    assert_eq!(d.covered(0, at(20.0, 0.0, 5.0), at(30.0, 10.0, 5.0)), 0);
}

#[test]
fn a_cut_along_the_edges_of_a_mesh_has_its_rim() {
    // a block of two halves without a face between them
    let mut h = Heap::default();
    for z in [0.0, 10.0, 20.0] {
        let ring = corners_of(0.0, 0.0, 20.0, 20.0);
        h.points.extend(ring.map(|[x, y]| at(x, y, z)));
    }
    for n in [0, 4] {
        for k in 0..4 {
            let j = (k + 1) % 4;
            h.corners.push([n + k, n + j, n + 4 + j]);
            h.corners.push([n + k, n + 4 + j, n + 4 + k]);
        }
    }
    h.corners
        .extend([[0, 2, 1], [0, 3, 2], [8, 9, 10], [8, 10, 11]]);
    let d = drawn(&h, &[View::Opened(Cut::z(10.0)), View::Corner]);
    // dark on the rim, and nothing there without a cut
    let place = at(10.0, 0.0, 10.0);
    assert!(d.color_at(0, place).green < 90 && d.color_at(1, place).green > 90);
}

#[test]
fn a_cut_through_the_air_between_two_bodies_is_refused_and_the_usual_cut_finds_a_body() {
    let low = block(at(0.0, 0.0, 0.0), at(10.0, 10.0, 10.0));
    let high = block(at(0.0, 20.0, 0.0), at(12.0, 30.0, 10.0));
    let mut one = low.clone();
    one.block(at(0.0, 20.0, 0.0), at(12.0, 30.0, 10.0));
    // two parts, and one part of two bodies
    for parts in [
        vec![low.part("low"), high.part("high")],
        vec![one.part("one")],
    ] {
        let sheet = Sheet::new("gap", parts.clone());
        let at_y = |y: f64| sheet.clone().with_views(vec![View::Cut(Cut::y(y))]).draw();
        assert_eq!(at_y(15.0).unwrap_err(), SheetError::CutMisses(Cut::y(15.0)));
        assert!(is_yellow(at_y(5.0).unwrap().color_at(0, at(5.0, 5.0, 5.0))));
        assert_eq!(usual_cut(&parts), Some(Cut::y(25.0)));
        let d = sheet.draw().unwrap();
        assert!(is_yellow(d.color_at(5, at(6.4, 25.0, 5.4))));
    }
}

#[test]
fn flat_pieces_of_a_broken_mesh_are_drawn_without_a_cut() {
    // two triangles across y, which no plane at a y can cross
    let mut h = Heap::default();
    let mut add = |places: [[f64; 3]; 3]| {
        let first = h.points.len() as u32;
        h.points.extend(places.map(|[x, y, z]| at(x, y, z)));
        h.corners.push([first, first + 1, first + 2]);
        Part::flawed("flat", h.mesh().unwrap())
    };
    add([[0.0, 0.0, 0.0], [8.0, 0.0, 0.0], [0.0, 0.0, 8.0]]);
    let flat = add([[0.0, 10.0, 0.0], [8.0, 10.0, 0.0], [0.0, 10.0, 8.0]]);
    assert_eq!(usual_cut(&[]), None);
    assert_eq!(usual_cut(std::slice::from_ref(&flat)), None);
    let d = Sheet::new("flat", vec![flat]).draw().unwrap();
    assert_eq!(d.panes.len(), 5);
    assert_eq!(d.problems, ["flat is not closed: 6 open edges"]);
    // a third one that leans gets the cut
    let leaning = add([[0.0, 20.0, 0.0], [8.0, 20.0, 0.0], [0.0, 24.0, 8.0]]);
    assert_eq!(usual_cut(&[leaning]), Some(Cut::y(22.0)));
}

#[test]
fn the_usual_cut_goes_through_a_sealed_cavity() {
    // a cavity behind the middle, which a cut through the middle would miss
    let h = block(at(0.0, 0.0, 0.0), at(20.0, 40.0, 10.0));
    let h = h.with_cavity(at(5.0, 30.0, 3.0), at(15.0, 36.0, 7.0));
    let d = Sheet::new("void", vec![h.part("void")]).draw().unwrap();
    assert_eq!(d.panes[5].view(), View::Cut(Cut::y(33.0)));
    assert!(is_yellow(d.color_at(5, at(2.0, 33.0, 5.0))));
    assert!(!is_yellow(d.color_at(5, at(10.0, 33.0, 5.0))));
    assert_eq!(usual_cut(&[hollow().part("box")]), Some(Cut::y(0.0)));
}

fn from_corner(size: [f64; 3], corner: [f64; 3]) -> Solid {
    let place = |[x, y, z]: [f64; 3]| v3(x, y, z);
    solid_block(place(size), BoxPosition::Corner(place(corner))).unwrap()
}

/// A tray 120 mm wide and 80 mm deep, with a pocket between each two of these lines
fn tray(across: &[[f64; 2]]) -> Part {
    let mut tray = from_corner([120.0, 80.0, 30.0], [0.0; 3]);
    for [from, to] in across {
        for x in [2.0, 41.0, 80.0] {
            let pocket = from_corner([37.0, to - from, 30.0], [x, *from, 2.0]);
            tray = tray.cut(&pocket).unwrap();
        }
    }
    Part::new("tray", Mesh::of_solid(&tray).unwrap()).unwrap()
}

#[test]
fn the_usual_cut_leaves_a_wall_along_the_middle() {
    // walls along the middle, also when a pocket ends just there
    for across in [[[2.0, 39.0], [41.0, 78.0]], [[2.0, 38.0], [40.0, 78.0]]] {
        let part = tray(&across);
        let in_wall = part.mesh().section(across[1][0] - 0.5);
        assert!(is_near(in_wall, 120.0 * 30.0, 1e-6));
        // three pockets 37 mm wide and 28 mm high are open there
        let open = 3600.0 - 3.0 * 37.0 * 28.0;
        assert!(is_near(part.mesh().section(60.0), open, 1e-6));
        let d = Sheet::new("tray", vec![part]).draw().unwrap();
        assert_eq!(d.panes[5].view(), View::Cut(Cut::y(42.0)));
        assert_eq!(Cut::y(42.0).name(), "y = 42");
        assert!(is_yellow(d.color_at(5, at(20.0, 42.0, 1.0))));
        assert!(!is_yellow(d.color_at(5, at(20.0, 42.0, 15.0))));
    }
    // a wall between two bodies that start 2 mm and 3 mm away from the middle
    let parts = vec![
        block(at(0.0, 39.0, 0.0), at(120.0, 41.0, 30.0)).part("wall"),
        block(at(0.0, 0.0, 0.0), at(10.0, 37.0, 10.0)).part("front"),
        block(at(0.0, 42.0, 0.0), at(10.0, 80.0, 10.0)).part("back"),
    ];
    let d = Sheet::new("bodies", parts).draw().unwrap();
    assert_eq!(d.panes.len(), 6);
    assert_eq!(d.panes[5].view(), View::Cut(Cut::y(44.0)));
}

#[test]
fn the_usual_cut_stays_in_the_middle_without_a_wall_there() {
    // open in the middle, or a step there, or a wall much thicker than a cut may move
    let others: [&[[f64; 2]]; 3] = [&[[2.0, 78.0]], &[[2.0, 40.0]], &[[2.0, 20.0], [60.0, 78.0]]];
    for across in others {
        assert_eq!(usual_cut(&[tray(across)]), Some(Cut::y(40.0)));
    }
    let round = usual_cut(&[ball(5.0, 16).part("ball")]).unwrap();
    assert!(round.through().y.abs() < 1e-9);
}

#[test]
fn a_cut_seen_from_a_side_opens_what_is_nearer() {
    let (low, high) = (Cut::z(5.0), Cut::z(5.0).flipped());
    // straight on, from either side
    assert_eq!(Side::Top.views(Some(low)), [View::Cut(low)]);
    assert_eq!(Side::Bottom.views(Some(low)), [View::Cut(high)]);
    assert_eq!(Side::Top.views(None), [View::Top]);
    // the back corner of a box stays, whichever side the cut was meant to take
    let open = View::Beyond(Side::Corner, low);
    assert_eq!(Side::Corner.views(Some(low)), [open]);
    assert_eq!(Side::Corner.views(Some(high)), [open]);
    // from the front a level cut is a line, so the cut itself comes along
    let edge_on = View::Beyond(Side::Front, low);
    assert_eq!(Side::Front.views(Some(low)), [edge_on, View::Cut(low)]);
    let said = [edge_on, View::Cut(low), View::Front].map(View::title);
    let said = said.map(|(name, at)| format!("{name} {at}"));
    assert_eq!(
        said,
        ["FRONT cut at z = 5", "CUT at z = 5", "FRONT from -y"]
    );
}

#[test]
fn a_side_view_beyond_a_cut_has_nothing_of_the_part_that_is_gone() {
    let box_part = hollow();
    let views = Side::Front.views(Some(Cut::z(0.0)));
    let d = drawn(&box_part, &views);
    // the upper half is gone and the lower one is not
    assert!(is_paper(d.color_at(0, at(0.0, -20.0, 10.0))));
    assert!(!is_paper(d.color_at(0, at(0.0, -20.0, -10.0))));
    // the second view looks at the walls, and into the cavity between them
    assert!(is_yellow(d.color_at(1, at(-24.0, 0.0, 0.0))));
    assert!(!is_yellow(d.color_at(1, at(0.0, 0.0, 0.0))));
    // over the corner, the cut is in front of what is left
    let d = drawn(&box_part, &Side::Corner.views(Some(Cut::x(0.0))));
    assert!(is_yellow(d.color_at(0, at(0.0, -19.0, 0.0))));
}
