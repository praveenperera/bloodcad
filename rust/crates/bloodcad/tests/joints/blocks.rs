//! Pockets for bought parts, cut from a block of your own

use bloodcad::{
    Axis, BearingOptions, Direction, FaultCode, InsertOptions, InsertSizes, Move, NutOptions,
    NutWay, Volume, degrees, mm,
};

use super::super::*;

/// The block is clean, and this much of its volume is gone
#[track_caller]
fn assert_cut(block: &Solid, whole: f64, gone: f64) {
    assert_clean(block);
    let cut = Volume::mm3(whole) - block.volume();
    let off = (cut - Volume::mm3(gone)).abs();
    assert!(off < Volume::mm3(0.01 * gone), "{cut:?}");
}

#[test]
fn a_block_takes_an_insert() {
    let pocket = InsertOptions::new(InsertSizes {
        diameter: mm(4.6),
        length: mm(5.7),
        hole: mm(4.0),
        thread: mm(3.0),
    })
    .make()
    .unwrap();
    pocket.joint.check().unwrap();
    let cutter = pocket.cutter.moved(at(0.0, 0.0, 12.0 - pocket.top.in_mm()));
    let block = boxed([20.0, 20.0, 12.0], [-10.0, -10.0, 0.0]);
    // 6.7 mm of a round hole of 4.02 mm
    assert_cut(&block.cut(&cutter.unwrap()).unwrap(), 4800.0, 85.0);
}

#[test]
fn a_block_takes_a_nut_from_the_side() {
    let pocket = NutOptions::hex(mm(4.0)).unwrap().make().unwrap();
    pocket.joint.check().unwrap();
    let cutter = pocket.cutter.moved(at(0.0, 0.0, 14.0 - pocket.top.in_mm()));
    let block = boxed([20.0, 15.0, 14.0], [-10.0, 0.0, 0.0]);
    // a slot of 7.3 x 3.5 mm, 6.15 mm down and 2.11 mm more to its corner, and 4 mm of a hole of
    // 4.32 mm
    assert_cut(&block.cut(&cutter.unwrap()).unwrap(), 4200.0, 244.5);
    // nobody makes a nut for this one, or the table does not know it
    let fault = NutOptions::square(mm(3.5)).unwrap_err();
    assert_eq!(fault.code, FaultCode::OutOfRange);
}

#[test]
fn a_foot_takes_a_nut_from_behind() {
    let nut = NutOptions {
        way: NutWay::Along,
        grip: mm(6.0),
        tip: mm(1.0),
        ..NutOptions::hex(mm(4.0)).unwrap()
    };
    let pocket = nut.make().unwrap();
    pocket.joint.check().unwrap();
    let high = pocket.top.in_mm();
    // the pocket opens upward, so it turns over and comes down to the bed
    let under = Move::turn(degrees(180.0), Axis::from(Direction::X)).then(at(0.0, 0.0, high));
    let foot = boxed([20.0, 20.0, high], [-10.0, -10.0, 0.0]);
    // a pocket of 7.3 mm between its flats and 4.35 mm deep, and 6 mm of a hole of 4.32 mm
    let cutter = pocket.cutter.moved(under).unwrap();
    assert_cut(&foot.cut(&cutter).unwrap(), 4140.0, 288.7);
}

#[test]
fn a_plate_takes_a_bearing() {
    let pocket = BearingOptions::b608().seat().unwrap();
    pocket.joint.check().unwrap();
    let plate = boxed([50.0, 30.0, pocket.top.in_mm()], [-25.0, -15.0, 0.0]);
    // a round seat of 22.22 x 7 mm, 2.5 mm of a hole of 18.5 mm, and a small bevel
    assert_cut(&plate.cut(&pocket.cutter).unwrap(), 14250.0, 3386.0);
}

#[test]
fn half_a_housing_takes_a_bearing() {
    let pocket = BearingOptions {
        is_closed: true,
        ..BearingOptions::b608()
    }
    .split_seat()
    .unwrap();
    pocket.joint.check().unwrap();
    let size = pocket.joint.first().bounds().high();
    let (deep, high) = (size.y.in_mm(), size.z.in_mm());
    let mut half = boxed([44.0, deep, high], [-22.0, 0.0, 0.0])
        .cut(&pocket.cutter)
        .unwrap();
    for x in [-17.5, 17.5] {
        let screw = Solid::cylinder(mm(1.7), mm(high + 2.0), at(x, deep / 2.0, -1.0));
        half = half.cut(&screw.unwrap()).unwrap();
    }
    // half of a room of 22.22 x 7.2 mm, 2.4 mm and 0.5 mm of half a hole of 18.5 mm, and two holes
    // of 3.4 mm
    assert_cut(&half, 7133.3, 2030.8);
}
