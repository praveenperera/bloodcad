//! One part from a sketch to a cut

use kernel::{Fault, Loop, cut};
use std::f64::consts::PI;

#[test]
fn a_plate_with_a_hole_has_the_volume_of_both() -> Result<(), Fault> {
    let plate = Loop::rounded_rectangle(20.0, 10.0, 2.0)?.drawing()?.extrude(3.0)?;
    let hole = Loop::circle(2.0)?.drawing()?.extrude(3.0)?;
    let left = cut(&plate, &hole)?.volume();
    assert!((left - 3.0 * (200.0 - 4.0 * (4.0 - PI) - 4.0 * PI)).abs() < 0.5);
    Ok(())
}
