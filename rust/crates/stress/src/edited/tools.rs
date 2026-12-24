//! Holes, pockets and bosses in parts from a workshop, judged by points of the tool

use bloodcad_kernel::trig::{pow, tan};
use bloodcad_kernel::{
    Direction, Drawing, DrillHead, DrillOptions, Loop, Plane, Profile, RectanglePosition,
    Tolerance, V3, v2,
};

use super::{EditedVerdict, FACETS, Tried, Wanted};
use crate::dice::Dice;
use crate::machined::{Machined, MachinedPart};

/// What was done, in the numbers that a point is held against
enum Tool {
    Drill(DrillOptions),
    /// A rectangle of this half width and half height below or above a plane
    Pocket {
        on: Plane,
        half: [f64; 2],
        depth: f64,
    },
    Boss {
        on: Plane,
        half: [f64; 2],
        height: f64,
    },
}

/// A part with one more hole, pocket or boss
pub(super) struct Tooled {
    pub(super) tried: Tried,
    tool: Tool,
}

fn rectangle([x, y]: [f64; 2]) -> Option<Drawing> {
    let outline = Loop::rectangle(2.0 * x, 2.0 * y, RectanglePosition::default()).ok()?;
    Some(Profile::new(outline).ok()?.into())
}

impl Tooled {
    pub(super) fn of(seed: u64) -> Option<Self> {
        let mut d = Dice::new(seed);
        let family = Machined::ALL[d.row(Machined::ALL.len())];
        let part = MachinedPart::build(family, seed).ok()?.solid;
        let on = part.sketch_plane(None).ok()?;
        let near = on.to_world(v2(d.between(-8.0, 8.0), d.between(-8.0, 8.0)));
        let sizes = [d.between(1.0, 5.0), d.between(1.0, 5.0)];
        let deep = d.between(0.5, 6.0);
        let lean = v2(d.between(-0.5, 0.5), d.between(-0.5, 0.5));
        let kind = d.pick(6);
        let (tool, after) = match kind {
            4 => {
                let made = part.pocket(&rectangle(sizes)?, deep, None, Tolerance::STANDARD);
                let half = sizes;
                (
                    Tool::Pocket {
                        on,
                        half,
                        depth: deep,
                    },
                    made,
                )
            }
            5 => {
                let made = part.boss(&rectangle(sizes)?, deep, None, Tolerance::STANDARD);
                let half = sizes;
                (
                    Tool::Boss {
                        on,
                        half,
                        height: deep,
                    },
                    made,
                )
            }
            _ => {
                let [radius, wide] = [sizes[0], sizes[0] + 0.5 * sizes[1]];
                let down = on.normal().vector() * -1.0;
                let leaning = down + on.x().vector() * lean.x + on.y().vector() * lean.y;
                let way = if kind == 3 { leaning } else { down };
                let head = match kind {
                    1 => DrillHead::Counterbore {
                        radius: wide,
                        depth: 0.4 * deep,
                    },
                    2 => DrillHead::Countersink {
                        radius: wide,
                        degrees: 90.0,
                    },
                    _ => DrillHead::Plain,
                };
                let options = DrillOptions {
                    depth: (d.pick(2) == 0).then_some(deep),
                    head,
                    ..DrillOptions::through(near, Direction::new(way).ok()?, radius)
                };
                (Tool::Drill(options), part.drill(&options))
            }
        };
        Some(Self {
            tried: Tried {
                what: format!("tool {kind}"),
                before: part,
                after: after.map_err(|e| e.to_string()),
            },
            tool,
        })
    }

    pub(super) fn judged(&self, seed: u64) -> EditedVerdict {
        let what = &self.tried.what;
        let made = match &self.tried.after {
            Ok(made) => made,
            Err(why) => return EditedVerdict::refused(&format!("{what}: {why}")),
        };
        let mut v = EditedVerdict::default();
        v.check_soundness(what, made);
        let (at, reach) = self.tool.room();
        let mut d = Dice::new(seed ^ 0x5eed);
        let close = |d: &mut Dice| at + d.shift(reach);
        v.check_points(&mut d, &self.tried, made, close, |p| self.tool.wanted(p));
        v
    }
}

/// Points this far from the border of a tool are clear of it, also where its walls have facets
const CLEAR: f64 = 2.0 * FACETS;

impl Tool {
    /// A place and how far around it the tool changes something
    fn room(&self) -> (V3, f64) {
        match self {
            Self::Drill(o) => (o.at, 1.5 * o.radius + 4.0),
            Self::Pocket { on, half, depth: z }
            | Self::Boss {
                on,
                half,
                height: z,
            } => {
                let far = pow(half[0] * half[0] + half[1] * half[1] + z * z, 0.5);
                (on.origin(), 1.2 * far)
            }
        }
    }

    fn wanted(&self, p: V3) -> Wanted {
        // how far a point lies inside of the tool, below zero outside
        let (inside, is_added) = match self {
            Self::Drill(o) => {
                let along = (p - o.at).dot(o.axis.vector());
                let radial = (p - o.at - o.axis.vector() * along).len();
                let wide = match o.head {
                    DrillHead::Plain => o.radius,
                    DrillHead::Counterbore { radius, depth } => {
                        if (along - depth).abs() < CLEAR {
                            return Wanted::Unsaid;
                        }
                        if along < depth { radius } else { o.radius }
                    }
                    DrillHead::Countersink { radius, degrees } => {
                        let half = degrees / 2.0 * std::f64::consts::PI / 180.0;
                        (radius - along * tan(half)).max(o.radius)
                    }
                };
                // whether a drill with a depth or a head takes what lies above its mouth is not said
                // here, as it depends on how the part leans there
                if along < CLEAR && radial < wide + CLEAR {
                    return Wanted::Unsaid;
                }
                let below = o.depth.map_or(f64::INFINITY, |depth| depth - along);
                ((wide - radial).min(below).min(along), false)
            }
            Self::Pocket { on, half, depth } => (in_block(*on, *half, [-depth, 0.0], p), false),
            Self::Boss { on, half, height } => (in_block(*on, *half, [0.0, *height], p), true),
        };
        if inside.abs() < CLEAR {
            Wanted::Unsaid
        } else if inside < 0.0 {
            Wanted::AsBefore(p)
        } else if is_added {
            Wanted::Material
        } else {
            Wanted::Nothing
        }
    }
}

fn in_block(on: Plane, half: [f64; 2], [low, high]: [f64; 2], p: V3) -> f64 {
    let flat = on.to_local(p);
    let up = (p - on.origin()).dot(on.normal().vector());
    (half[0] - flat.x.abs())
        .min(half[1] - flat.y.abs())
        .min(up - low)
        .min(high - up)
}
