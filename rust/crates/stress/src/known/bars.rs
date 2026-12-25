//! Holes, slots and windows with something in them, which stops a tool or leaves it enough room

use std::f64::consts::PI;

use feruscad_kernel::trig::cos;
use feruscad_kernel::{
    Affine, Affine2, BoxPosition, FeatureKind, HoleEnd, Loop, ORIGIN, OutlineShape, Profile,
    RectanglePosition, ShapeError, Solid, Tolerance, block, extrude, v3,
};

use crate::dice::Dice;

use super::{FIELD, KnownVerdict, Made, judged_of, lowered, prism, rectangle};

/// An opening that goes through, seen from above
struct Opening {
    outline: Loop,
    /// How far from its middle, along x, a bar may lie that every tool as long as it meets
    along: f64,
    /// Its narrow size along y
    width: f64,
    /// As far as a bar has to reach to stand in the walls
    reach: f64,
    kind: Shape,
}

#[derive(Clone, Copy)]
enum Shape {
    Hole,
    Slot { length: f64 },
    Window(OutlineShape),
}

impl Opening {
    fn thrown(d: &mut Dice) -> Result<Self, ShapeError> {
        let width = d.between(3.0, 6.0);
        let round = |outline, reach, kind| Self {
            outline,
            along: 0.0,
            width,
            reach,
            kind,
        };
        Ok(match d.pick(4) {
            0 => {
                let r = 0.5 * width;
                let outline = Loop::circle(r)?;
                round(outline, r, Shape::Hole)
            }
            1 => {
                // no bar is as wide as its straight walls, or it is no slot any more
                let length = width + d.between(1.1, 5.0);
                Self {
                    along: 0.5 * (length - width),
                    ..round(
                        Loop::soft_rectangle(length, width, 0.5 * width, 0.5 * width)?,
                        0.5 * width,
                        Shape::Slot { length },
                    )
                }
            }
            2 => {
                let length = width + d.between(0.0, 5.0);
                let outline = Loop::rectangle(length, width, RectanglePosition::default())?;
                let window = Shape::Window(rectangle(length, width));
                Self {
                    along: 0.5 * (length - width),
                    ..round(outline, 0.5 * width, window)
                }
            }
            _ => {
                let sides = [3, 5, 6, 8][d.row(4)];
                let circle = 0.5 * width / cos(PI / sides as f64);
                let outline = Loop::polysides(circle, sides, 0.0)?;
                let shape = OutlineShape::Regular {
                    sides,
                    across: width,
                };
                round(outline, circle, Shape::Window(shape))
            }
        })
    }

    /// What the finder has to say, for a tool that gets as far as `depth`
    fn found(&self, depth: f64, mouth: HoleEnd, floor: HoleEnd) -> FeatureKind {
        let through = mouth.is_open() && floor.is_open();
        match self.kind {
            Shape::Hole => FeatureKind::Hole {
                radius: 0.5 * self.width,
                depth,
                mouth,
                floor,
            },
            Shape::Slot { length } => FeatureKind::Slot {
                width: self.width,
                length,
                depth,
                through,
                open: false,
            },
            Shape::Window(shape) => FeatureKind::Pocket {
                shape,
                depth,
                through,
            },
        }
    }
}

/// A box with its middle on a line along y, between two heights
fn bar(at: [f64; 2], size: [f64; 2], [low, high]: [f64; 2]) -> Result<Solid, ShapeError> {
    let outline = Loop::rectangle(size[0], size[1], RectanglePosition::default())?;
    let outline = outline.moved(Affine2::shift(at[0], at[1]))?;
    let bar = extrude(&Profile::new(outline)?, high - low, Tolerance::default())?;
    bar.moved(Affine::shift(v3(0.0, 0.0, low)))
}

pub(super) fn barred(d: &mut Dice) -> Result<KnownVerdict, ShapeError> {
    let high = d.between(6.0, 12.0);
    let size = v3(5.0 * FIELD, 3.0 * FIELD, high);
    let mut part = block(size, BoxPosition::Corner(ORIGIN))?;
    let to = d.place(80.0);
    // a tool comes from above, which is where the main part of its axis points and z where two are
    // even, unless something fills the mouth there
    let up = to.vector(v3(0.0, 0.0, 1.0));
    let most = up.x.abs().max(up.y.abs()).max(up.z.abs()) - 1e-3;
    let main = [up.z, up.y, up.x].into_iter().find(|x| x.abs() >= most);
    let is_upright = main.is_some_and(|x| x > 0.0);
    let mut made: Vec<Made> = Vec::new();
    for field in 0..15 {
        let middle = v3(
            ((field % 5) as f64 + 0.5) * FIELD,
            ((field / 5) as f64 + 0.5) * FIELD,
            0.0,
        );
        let o = Opening::thrown(d)?;
        let thick = d.between(0.5, 1.5);
        let place = [d.between(-1.0, 1.0) * o.along, 0.0];
        let across = [d.between(0.4, 1.0), 2.0 * o.reach + 2.0];
        let low = d.between(0.5, high - thick - 0.5);
        let mut bars = Vec::new();
        // where the material across it begins and ends
        // one that is level with a face leaves two smaller windows beside it, which go through
        let is_window = matches!(o.kind, Shape::Window(_));
        let filled = match if is_window {
            [0, 1, 5][d.row(3)]
        } else {
            d.pick(6)
        } {
            0 => None,
            1 => {
                // from one wall to where more than half of the way to the middle is free
                let deep = d.between(0.1, 0.45) * 0.5 * o.width;
                let size = [across[0], deep + 1.0];
                let y = 0.5 * o.width - deep + 0.5 * size[1];
                bars.push(bar([place[0], y], size, [low, low + thick])?);
                None
            }
            2 => Some([0.0, thick]),
            3 => Some([high - thick, high]),
            4 => {
                bars.push(bar(place, across, [0.0, thick])?);
                bars.push(bar(place, across, [high - thick, high])?);
                Some([0.0, high])
            }
            _ => Some([low, low + thick]),
        };
        if let (Some(filled), true) = (filled, bars.is_empty()) {
            bars.push(bar(place, across, filled)?);
        }
        let turn = d.between(0.0, 180.0);
        let tool = lowered(&prism(o.outline.clone(), 0.0, high + 2.0)?, 1.0)?;
        let set = Affine::turn_z(turn).then(Affine::shift(middle));
        part = part.cut(&tool.moved(set)?)?;
        for b in bars {
            part = part.union(&b.moved(set)?)?;
        }
        let (open, closed) = (HoleEnd::Open, HoleEnd::Closed);
        let (from_top, kind) = match filled {
            None => (is_upright, o.found(high, open, open)),
            Some([low, top]) if low == 0.0 && top == high => {
                (is_upright, o.found(high, closed, closed))
            }
            Some([low, top]) => {
                let from_top = if is_upright { top < high } else { low == 0.0 };
                let depth = if from_top { high - top } else { low };
                (from_top, o.found(depth, open, closed))
            }
        };
        let (z, way) = if from_top { (high, -1.0) } else { (0.0, 1.0) };
        let at = middle + v3(0.0, 0.0, z);
        made.push((kind, to.point(at), to.vector(v3(0.0, 0.0, way))));
    }
    let part = part.moved(to)?;
    let is_opening = |kind: FeatureKind| kind.goes_through().is_some();
    Ok(judged_of(&part, &made, high, 1e-6, is_opening))
}
