//! Pairs of parts that are hard to tell apart, made by the engine

use bloodcad_kernel::{
    Affine, Axis, BoxPosition, Direction, ORIGIN, RingOptions, RoundOptions, ShapeError, Solid,
    Tolerance, V3, block, cylinder, sphere, torus, v3,
};

use crate::dice::Dice;

/// What a pair of parts is like
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    /// Two bodies side by side, turned at random
    Beside,
    /// A pin in a hole, with a gap all around
    Pin,
    /// A ball in a cage that it cannot leave
    Cage,
    /// Two links of a chain
    Links,
    /// A small body in the middle of a large one, whose surfaces are far apart
    Swallowed,
    /// A body in a hollow that is closed all around
    Hollow,
    /// Faces and edges that lie in each other, or nearly so
    Flush,
    /// A sharp edge that is deep in a plate, whose top is just above the edge
    Gem,
    /// Parts of several bodies that lie between each other
    Scattered,
    /// Far from the origin
    Remote,
    /// Bodies squeezed flat or to needles, moved until they are a little apart or in each other
    Thin,
    /// The same with bodies of an ordinary shape, about as near as what counts as contact
    Rest,
    /// Small bodies in the wall of a box, or beside it on either side
    Inlaid,
}

/// All of them
pub const FAMILIES: [Family; 13] = [
    Family::Beside,
    Family::Pin,
    Family::Cage,
    Family::Links,
    Family::Swallowed,
    Family::Hollow,
    Family::Flush,
    Family::Gem,
    Family::Scattered,
    Family::Remote,
    Family::Thin,
    Family::Rest,
    Family::Inlaid,
];

fn cube(size: V3, at: V3) -> Option<Solid> {
    block(size, BoxPosition::Center(at)).ok()
}

fn ball(radius: f64, off: f64) -> Option<Solid> {
    let options = RingOptions {
        tolerance: Tolerance::new(off, 20.0).ok()?,
        ..RingOptions::default()
    };
    sphere(radius, options).ok()
}

fn rod(radius: f64, height: f64, axis: Direction) -> Option<Solid> {
    let options = RoundOptions {
        at: ORIGIN,
        axis,
        centered: true,
        ..RoundOptions::default()
    };
    cylinder(radius, height, options).ok()
}

/// A body around the origin, about 10 mm wide
fn body(r: &mut Dice) -> Option<Solid> {
    let mut size = || r.between(2.0, 14.0);
    let sides = v3(size(), size(), size());
    match r.below(6) {
        0 => cube(sides, ORIGIN),
        1 => rod(sides.x / 2.0, sides.z, Direction::Z),
        2 => ball(sides.x / 2.0, 0.05),
        3 => {
            let points: Vec<V3> = (0..4 + r.below(12))
                .map(|_| r.way() * r.between(3.0, 8.0))
                .collect();
            Solid::hull_of_points(&points).ok()
        }
        4 => cube(sides, ORIGIN)?
            .cut(&rod(sides.x.min(sides.y) / 3.0, 40.0, Direction::Z)?)
            .ok(),
        _ => torus(
            sides.x / 2.0 + 2.0,
            sides.y / 14.0 + 0.3,
            RingOptions::default(),
        )
        .ok(),
    }
}

fn turned(r: &mut Dice) -> Affine {
    let around = Axis {
        through: ORIGIN,
        direction: Direction::new(r.way()).unwrap_or(Direction::Z),
    };
    match r.below(4) {
        0 => Affine::shift(ORIGIN),
        1 => Affine::turn_z(90.0 * r.below(4) as f64),
        _ => Affine::turn(r.between(0.0, 360.0), around),
    }
}

/// A pair, or nothing when the engine refuses one of the parts
#[must_use]
pub fn pair(family: Family, seed: u64) -> Option<[Solid; 2]> {
    let mut r = Dice::new(seed ^ (family as u64) << 48);
    let r = &mut r;
    let gap = r.size(1e-4, 2.0);
    let whole = turned(r);
    let [a, b] = match family {
        Family::Beside | Family::Remote => {
            let (a, way) = (body(r)?.moved(turned(r)).ok()?, r.way());
            let b = body(r)?.moved(turned(r)).ok()?;
            // outwards until the way between the boxes is about the gap, mostly
            let far = r.between(0.3, 1.0) * (a.bounds().size().len() + b.bounds().size().len());
            let b = b.moved(Affine::shift(way * (far / 2.0 + gap))).ok()?;
            [a, b]
        }
        Family::Pin => {
            let (radius, deep) = (r.between(1.0, 8.0), r.between(2.0, 20.0));
            let wide = 2.0 * radius + 6.0;
            let hole = rod(radius + gap, deep + 2.0, Direction::Z)?;
            let plate = cube(v3(wide + 2.0 * gap, wide + 2.0 * gap, deep), ORIGIN)?
                .cut(&hole)
                .ok()?;
            let pin = rod(radius, r.between(0.5, 30.0), Direction::Z)?;
            let up = v3(0.0, 0.0, r.between(-4.0, 4.0));
            [plate, pin.moved(Affine::shift(up)).ok()?]
        }
        Family::Cage => {
            let (radius, open) = (r.between(3.0, 8.0), r.between(0.3, 0.9));
            let side = 2.0 * (radius + gap + 1.0);
            let mut cage = cube(v3(side, side, side), ORIGIN)?
                .cut(&ball(radius + gap, 0.05)?)
                .ok()?;
            for axis in [Direction::X, Direction::Y, Direction::Z] {
                if axis != Direction::Z || r.below(2) == 0 {
                    cage = cage.cut(&rod(radius * open, side + 2.0, axis)?).ok()?;
                }
            }
            [cage, ball(radius, 0.05)?]
        }
        Family::Links => {
            let (wide, thick) = (r.between(4.0, 9.0), r.between(0.4, 1.5));
            let ring = |axis| {
                let options = RingOptions {
                    axis,
                    ..RingOptions::default()
                };
                torus(wide, thick, options).ok()
            };
            let along = v3(wide + r.between(-1.0, 1.0), 0.0, 0.0);
            [
                ring(Direction::Z)?,
                ring(Direction::Y)?.moved(Affine::shift(along)).ok()?,
            ]
        }
        Family::Swallowed => {
            let large = r.between(10.0, 60.0);
            let small = body(r)?
                .moved(Affine::scale(0.2, 0.2, 0.2, ORIGIN).then(turned(r)))
                .ok()?;
            let at = r.way() * (large * r.between(0.0, 0.2));
            let small = small.moved(Affine::shift(at)).ok()?;
            let large = match r.below(3) {
                0 => cube(v3(large, large, large), ORIGIN)?,
                1 => ball(large / 2.0, 0.05)?,
                _ => rod(large / 2.0, large, Direction::Z)?,
            };
            if r.below(2) == 0 {
                [large, small]
            } else {
                [small, large]
            }
        }
        Family::Hollow => {
            let side = r.between(4.0, 10.0);
            let outer = cube(v3(1.0, 1.0, 1.0) * (side + 4.0), ORIGIN)?;
            let hollow = outer.cut(&cube(v3(1.0, 1.0, 1.0) * side, ORIGIN)?).ok()?;
            [hollow, ball((side / 2.0 - gap).max(0.5), 0.05)?]
        }
        Family::Flush => {
            let off = match r.below(4) {
                0 => 0.0,
                1 => r.size(1e-12, 1e-6),
                2 => -r.size(1e-12, 1e-6),
                _ => r.size(1e-6, 1e-3) * if r.below(2) == 0 { 1.0 } else { -1.0 },
            };
            let mut side = || (1 + r.below(8)) as f64;
            let (s, t) = (v3(side(), side(), side()), v3(side(), side(), side()));
            let aside = v3(side() - 4.0, side() - 4.0, 0.0);
            let up = v3(0.0, 0.0, (s.z + t.z) / 2.0 + off);
            [cube(s, ORIGIN)?, cube(t, aside + up)?]
        }
        Family::Gem => {
            let (wide, tall) = (r.between(2.0, 8.0), r.between(0.5, 6.0));
            let off = r.size(1e-7, 0.02) * if r.below(3) == 0 { -1.0 } else { 1.0 };
            let points = [
                v3(wide, 0.0, 0.0),
                v3(0.0, wide, 0.0),
                v3(-wide, 0.0, 0.0),
                v3(0.0, -wide, 0.0),
                v3(0.0, 0.0, tall),
                v3(0.0, 0.0, -tall),
            ];
            let gem = Solid::hull_of_points(&points).ok()?;
            [gem, cube(v3(50.0, 50.0, 30.0), v3(0.0, 0.0, off - 15.0))?]
        }
        Family::Scattered => {
            let mut parts: [Option<Solid>; 2] = [None, None];
            for i in 0..2 + r.below(6) {
                let at = r.way() * r.between(0.0, 30.0);
                let next = body(r)?.moved(turned(r).then(Affine::shift(at))).ok()?;
                let part = &mut parts[i % 2];
                *part = Some(match part.take() {
                    Some(p) => p.union(&next).ok()?,
                    None => next,
                });
            }
            let [a, b] = parts;
            [a?, b?]
        }
        Family::Thin | Family::Rest => {
            let mut next = || {
                let mut size = || match family {
                    Family::Thin => r.size(2e-3, 1.0),
                    _ => 1.0,
                };
                let by = Affine::scale(size(), size(), size(), ORIGIN);
                body(r)?.moved(turned(r).then(by).then(turned(r))).ok()
            };
            let (a, b) = (next()?, next()?);
            let b = b.moved(Affine::shift(r.way() * 100.0)).ok()?;
            let near = a.closest_points(&b).ok()?;
            let way = near.first - near.second;
            let off = match family {
                Family::Thin => r.size(1e-6, 0.1),
                _ => r.size(1e-5, 5e-3),
            };
            let off = if r.below(2) == 0 { off } else { -off };
            // the nearest places stay the nearest ones on the way there, unless a part has dents
            [a, b.moved(Affine::shift(way - way.unit() * off)).ok()?]
        }
        Family::Inlaid => {
            let (side, thick) = (r.between(8.0, 20.0), r.size(0.05, 2.0));
            let (whole, room) = (side + 2.0 * thick, v3(1.0, 1.0, 1.0) * side);
            let mut walls = cube(v3(whole, whole, whole), ORIGIN)?
                .cut(&cube(room, ORIGIN)?)
                .ok()?;
            if r.below(3) != 0 {
                walls = walls.cut(&rod(side / 4.0, 100.0, Direction::Z)?).ok()?;
            }
            let mut inlay: Option<Solid> = None;
            for _ in 0..1 + r.below(3) {
                let small = thick * r.between(0.01, 0.06);
                let next = body(r)?
                    .moved(Affine::scale(small, small, small, ORIGIN).then(turned(r)))
                    .ok()?;
                let deep = side / 2.0 + thick * [0.5, 0.5, -0.8, 1.8][r.below(4)];
                let mut aside = || r.between(-0.45, 0.45) * side;
                let next = next.moved(Affine::shift(v3(deep, aside(), aside()))).ok()?;
                inlay = Some(match inlay {
                    Some(p) => p.union(&next).ok()?,
                    None => next,
                });
            }
            [walls, inlay?]
        }
    };
    let whole = if family == Family::Remote {
        whole.then(Affine::shift(r.way() * r.size(1e3, 9e5)))
    } else {
        whole
    };
    Some([a.moved(whole).ok()?, b.moved(whole).ok()?])
}

/// Ordinary pairs of about 1,000 to 100,000 triangles with a gap, to measure time and size
///
/// # Errors
///
/// When the engine refuses a part
pub fn measured_pairs() -> Result<Vec<(String, [Solid; 2])>, ShapeError> {
    let mut all = Vec::new();
    for off in [0.05, 0.005, 0.0007] {
        let fine = Tolerance::new(off, 20.0)?;
        let round = |radius: f64, height: f64| {
            let options = RoundOptions {
                centered: true,
                tolerance: fine,
                ..RoundOptions::default()
            };
            cylinder(radius, height, options)
        };
        let ball = |radius: f64| {
            let options = RingOptions {
                tolerance: fine,
                ..RingOptions::default()
            };
            sphere(radius, options)
        };
        let plate = block(v3(40.0, 40.0, 10.0), BoxPosition::Center(ORIGIN))?;
        let hole = plate.cut(&round(8.2, 12.0)?)?;
        all.push((format!("pin in a hole, {off}"), [round(8.0, 30.0)?, hole]));
        let socket = block(
            v3(24.0, 24.0, 16.0),
            BoxPosition::Center(v3(0.0, 0.0, -4.0)),
        )?
        .cut(&ball(8.3)?)?;
        all.push((format!("ball in a socket, {off}"), [ball(8.0)?, socket]));
        let beside = ball(8.0)?.moved(Affine::shift(v3(17.0, 3.0, 2.0)))?;
        all.push((format!("balls side by side, {off}"), [ball(8.0)?, beside]));
    }
    Ok(all)
}
