//! The frames of a part against the maps that its export uses

use feruscad_kernel::V3;

use crate::part::{Body, Part};
use crate::place::{Direction, Move, Plane};
use crate::printer::Printer;
use crate::relief::Relief;
use crate::solid::Solid;
use crate::{FaceName, Point3, PointIn, VectorIn, degrees, mm};

use super::{AssemblyFrame, BedFrame};

fn at(x: f64, y: f64, z: f64) -> Point3 {
    Point3::new(mm(x), mm(y), mm(z))
}

fn block(size: [f64; 3], center: Point3) -> Solid {
    let [x, y, z] = size.map(mm);
    Solid::block(x, y, z, center).unwrap()
}

/// A block with its middle away from the origin, so that a turn also carries it
fn wedge() -> Solid {
    let top = Plane::facing(
        at(5.0, 0.0, 12.0),
        Direction::toward(at(1.0, 0.5, 2.0)).unwrap(),
    );
    let block = block([30.0, 20.0, 16.0], at(12.0, -7.0, 9.0));
    let halves = block.named("wedge").unwrap().halved(top.unwrap()).unwrap();
    halves.back.unwrap()
}

#[test]
fn the_frames_of_a_part_are_those_of_its_files() {
    let wedge = wedge();
    let skew = Move::turn(degrees(33.0), Direction::toward(at(1.0, 2.0, 3.0)).unwrap());
    let place = skew.then(at(40.0, -25.0, 8.0));
    let plain = Part::new("wedge", &wedge)
        .unwrap()
        .with_place(place)
        .unwrap();
    let foot = block([30.0, 20.0, 2.0], at(12.0, -7.0, 0.0));
    let bodies = vec![
        Body::new("top", &wedge, None).unwrap(),
        Body::new("foot", &foot, None).unwrap(),
    ];
    let parts = [
        plain.clone(),
        plain
            .with_print(Move::turn(degrees(180.0), Direction::X))
            .unwrap(),
        plain.with_print(skew).unwrap(),
        plain
            .with_bed(&FaceName::feature("wedge").side(1, 4))
            .unwrap(),
        plain.with_relief(Relief::By(mm(0.3))).unwrap(),
        Part::of_bodies("both", bodies)
            .unwrap()
            .with_place(place)
            .unwrap(),
    ];
    for part in parts {
        let set = part.pieces(&Printer::unmeasured()).unwrap();
        let [piece] = &set.pieces[..] else {
            panic!("a part without a seam is one piece")
        };
        let to_bed = part.to_bed_frame().unwrap();
        let to_place = part.assembly_to_bed_frame().unwrap().inverse();
        for p in [at(0.0, 0.0, 0.0), at(10.0, -20.0, 30.0)] {
            let p = PointIn::<BedFrame>::new(p);
            let q: PointIn<AssemblyFrame> = PointIn::new(piece.assemble.point(V3::from(p.point())));
            assert!(to_place.apply_point(p).distance_to(q) < mm(1e-9));
            let way = VectorIn::<BedFrame>::new(p.point());
            let turned = VectorIn::new(piece.assemble.vector(V3::from(p.point())));
            assert!((to_place.apply_vector(way) - turned).len() < mm(1e-9));
        }
        // a relief narrows the first layer, and does not move the part
        let laid = part.whole().unwrap().moved(to_bed.into_raw().0).unwrap();
        let (found, wanted) = (laid.bounds(), piece.without_step().bounds());
        assert_eq!(found.low.z, 0.0);
        assert!((found.low - wanted.low).len() < 1e-9, "{found:?}");
        assert!((found.high - wanted.high).len() < 1e-9, "{found:?}");
    }
}
