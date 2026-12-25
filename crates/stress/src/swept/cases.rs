//! What the families of sweeps draw

use std::f64::consts::PI;

use feruscad_kernel::trig::sin_cos;
use feruscad_kernel::{
    Affine, Affine2, Direction, Hand, LoftCourse, LoftOptions, Loop, ORIGIN, Profile,
    RectanglePosition, Section, SizeStop, Solid, SweepChange, SweepError, SweepFrame, SweepGuides,
    SweepOptions, SweepSize, SweepStop, SweepTwist, SweepWall, Tolerance, TurnOptions, TwistStop,
    V3, Wire, loft_shaped, sweep_between, v3,
};

use super::necks::neck_outline;
use super::{CHORD, Drawn, End, SweepCase};
use crate::dice::Dice;

/// A kind of random path. All outlines keep their middle on it, so their volume is their area times
/// its length
#[derive(Clone, Copy, Debug)]
enum Way {
    Bend,
    Bezier,
    Lines,
    Helix,
    Ellipse,
    Frame,
}

impl Way {
    /// A bend is twice as likely as the others
    const ALL: [Self; 7] = [
        Self::Bend,
        Self::Bend,
        Self::Bezier,
        Self::Lines,
        Self::Helix,
        Self::Ellipse,
        Self::Frame,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::Bend => "bend",
            Self::Bezier => "bezier",
            Self::Lines => "lines",
            Self::Helix => "helix",
            Self::Ellipse => "ellipse",
            Self::Frame => "frame",
        }
    }

    fn drawn(self, dice: &mut Dice) -> Drawn<Wire> {
        match self {
            Self::Bend => {
                let radius = dice.between(4.0, 40.0);
                let first = dice.between(3.0, 30.0);
                let turn = dice.between(20.0, 150.0);
                Bend {
                    radius,
                    first,
                    turn,
                    last: dice.between(3.0, 30.0),
                }
                .path()
            }
            Self::Bezier => {
                let up = dice.between(20.0, 70.0);
                let near = v3(40.0, 0.0, 30.0) + dice.shift(25.0);
                let far = v3(50.0, 0.0, 100.0) + dice.shift(25.0);
                Wire::bezier(&[ORIGIN, v3(0.0, 0.0, up), near, far])
            }
            Self::Lines => {
                let mut points = vec![ORIGIN];
                let mut at = ORIGIN;
                for _ in 0..2 + dice.pick(3) {
                    at = at + v3(0.0, 0.0, 12.0) + dice.shift(25.0);
                    points.push(at);
                }
                Wire::lines(&points)
            }
            Self::Helix => {
                let pitch = dice.between(4.0, 25.0);
                let height = dice.between(10.0, 50.0);
                let radius = dice.between(5.0, 25.0);
                let hand = if dice.one_in(2) {
                    Hand::Left
                } else {
                    Hand::Right
                };
                Wire::helix(pitch, height, radius, hand, TurnOptions::default())
            }
            Self::Ellipse => {
                let rx = dice.between(12.0, 40.0);
                Wire::ellipse(rx, dice.between(12.0, 40.0), TurnOptions::default())
            }
            Self::Frame => {
                let (x, y) = (dice.between(20.0, 60.0), dice.between(20.0, 60.0));
                Wire::lines(&[
                    ORIGIN,
                    v3(x, 0.0, 0.0),
                    v3(x, y, 0.0),
                    v3(0.0, y, 0.0),
                    ORIGIN,
                ])
            }
        }
    }
}

/// A straight leg up, a bend toward x and another leg
#[derive(Clone, Copy, Debug)]
pub(super) struct Bend {
    pub(super) radius: f64,
    pub(super) first: f64,
    /// In degrees
    pub(super) turn: f64,
    pub(super) last: f64,
}

impl Bend {
    pub(super) fn path(self) -> Drawn<Wire> {
        let (s, c) = sin_cos(self.turn * PI / 180.0);
        let from = v3(0.0, 0.0, self.first);
        let to = v3(self.radius * (1.0 - c), 0.0, self.first + self.radius * s);
        let end = to + v3(s, 0.0, c) * self.last;
        Wire::joined(&[
            Wire::line(ORIGIN, from)?,
            Wire::tangent_arc(from, Direction::Z, to)?,
            Wire::line(to, end)?,
        ])
    }
}

/// Outlines that a sweep can take along
#[derive(Clone, Copy, Debug)]
enum Shape {
    Circle,
    Rectangle,
    SoftRectangle,
    Oval,
    Polygon,
}

impl Shape {
    const ALL: [Self; 5] = [
        Self::Circle,
        Self::Rectangle,
        Self::SoftRectangle,
        Self::Oval,
        Self::Polygon,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::Circle => "circle",
            Self::Rectangle => "rectangle",
            Self::SoftRectangle => "soft rectangle",
            Self::Oval => "oval",
            Self::Polygon => "polygon",
        }
    }

    /// `a` wide and `b` deep
    fn drawn(self, a: f64, b: f64, dice: &mut Dice) -> Drawn<Loop> {
        let middle = RectanglePosition::default();
        match self {
            Self::Circle => Loop::circle(a / 2.0),
            Self::Rectangle => Loop::rectangle(a, b, middle),
            Self::SoftRectangle => Loop::rounded_rectangle(a, b, 0.3 * a.min(b), middle),
            Self::Oval => Loop::ellipse(a / 2.0, b / 2.0),
            Self::Polygon => Loop::polysides(a / 2.0, 3 + dice.row(5), 0.0),
        }
    }
}

pub(super) fn tolerance() -> Drawn<Tolerance> {
    Tolerance::new(CHORD, 12.0)
}

/// A bar, a ring or a tube
pub fn sweep_case(seed: u64) -> Drawn<SweepCase> {
    let mut dice = Dice::new(seed);
    let way = Way::ALL[dice.row(Way::ALL.len())];
    let path = way.drawn(&mut dice)?;
    let (a, b) = (dice.between(3.0, 16.0), dice.between(3.0, 16.0));
    let shape = Shape::ALL[dice.row(Shape::ALL.len())];
    let outline = shape.drawn(a, b, &mut dice)?;
    let round = path.is_closed();
    let twist = random_twist(&mut dice, round);
    let end = dice.between(0.4, 2.0);
    // the mean of the area along the path, as a share of the area at its start
    let (size, share) = match if round { 0 } else { dice.pick(4) } {
        1 => (SweepSize::To(end), (1.0 + end + end * end) / 3.0),
        2 => (
            SweepSize::EasedTo(end),
            end + (end - 1.0) * (end - 1.0) * 13.0 / 35.0,
        ),
        _ => (SweepSize::Same, 1.0),
    };
    let wall = dice.between(0.6, 2.5);
    let wall = match dice.pick(4) {
        0 => SweepWall::Inside(wall),
        1 => SweepWall::Outside(wall),
        _ => SweepWall::Solid,
    };
    let ends = if round { Vec::new() } else { ends_of(&path)? };
    let label = format!(
        "{} of {}, {} {a} {b}, {twist:?}, {size:?}, {wall:?}",
        way.name(),
        path.length(),
        shape.name()
    );
    Ok(SweepCase {
        volume: outline.area() * path.length() * share,
        profile: Profile::new(outline)?,
        path,
        options: SweepOptions {
            twist,
            size,
            wall,
            tolerance: tolerance()?,
            ..SweepOptions::default()
        },
        ends,
        label,
    })
}

/// Where a path starts and ends
pub(super) fn ends_of(path: &Wire) -> Drawn<Vec<End>> {
    Ok(vec![
        End {
            at: path.first_place(),
            way: path.tangent(0.0)?.vector(),
        },
        End {
            at: path.last_place(),
            way: path.tangent(1.0)?.vector(),
        },
    ])
}

fn random_twist(dice: &mut Dice, round: bool) -> SweepTwist {
    let kind = dice.pick(6);
    if round {
        // the outline has to arrive the way it left
        return match kind {
            2 => SweepTwist::Total(360.0),
            3 => SweepTwist::Eased(-360.0),
            _ => SweepTwist::None,
        };
    }
    let mut stops = || {
        let at = dice.between(0.2, 0.8);
        let (middle, last) = (dice.between(-120.0, 120.0), dice.between(-120.0, 120.0));
        [(0.0, 0.0), (at, middle), (1.0, last)]
            .map(|(at, degrees)| TwistStop { at, degrees })
            .to_vec()
    };
    match kind {
        0 | 1 => SweepTwist::None,
        2 => SweepTwist::Total(dice.between(-200.0, 200.0)),
        3 => SweepTwist::PerMm(dice.between(-4.0, 4.0)),
        5 => SweepTwist::EvenStops(stops()),
        _ => SweepTwist::Stops(stops()),
    }
}

/// Outlines that change from stop to stop along a path
#[derive(Clone, Debug)]
pub struct ChangingCase {
    /// The outlines
    pub stops: Vec<SweepStop>,
    /// The way that they go
    pub path: Wire,
    /// How one becomes the next
    pub change: SweepChange,
    /// Everything else about it
    pub options: SweepOptions,
}

impl ChangingCase {
    /// Builds it
    pub fn solid(&self) -> Result<Solid, SweepError> {
        sweep_between(&self.stops, &self.path, self.change, &self.options)
    }
}

/// A duct from a round collar to a flat mouth around a bend
#[derive(Clone, Debug)]
pub struct Duct {
    /// The duct
    pub case: ChangingCase,
    /// How thick its wall is
    pub wall: f64,
    /// How steep it flares against its path at most, about
    pub flare: f64,
    /// What was drawn, for a report
    pub label: String,
}

impl Duct {
    /// The duct of a seed
    pub fn new(seed: u64) -> Drawn<Self> {
        let mut dice = Dice::new(seed);
        let radius = dice.between(8.0, 50.0);
        let collar = dice.between(4.0, 25.0);
        let wall = dice.between(0.8, 3.0);
        let turn = dice.between(10.0, 90.0);
        let width = radius * dice.between(1.0, 4.0);
        let height = (radius * dice.between(0.5, 2.2)).max(4.0 * wall);
        let bend = (radius.max(height / 2.0) + 6.0) * dice.between(1.1, 3.0);
        let path = Bend {
            radius: bend,
            first: collar,
            turn,
            last: collar,
        }
        .path()?;
        let round = Profile::new(Loop::circle(radius)?)?;
        let corner = height.min(width) / 6.0;
        let mouth = Loop::rounded_rectangle(height, width, corner, RectanglePosition::default())?;
        let mouth = Profile::new(mouth)?;
        let straight = collar / path.length();
        let stops = [
            (&round, 0.0),
            (&round, straight),
            (&mouth, 1.0 - straight),
            (&mouth, 1.0),
        ]
        .map(|(profile, at)| SweepStop {
            profile: profile.clone(),
            at,
        });
        // the outline moves fastest halfway, and is squeezed on the inside of the bend
        let tip = feruscad_kernel::v2(width / 2.0 - 0.3 * corner, height / 2.0 - 0.3 * corner);
        let most = (width / 2.0 - radius)
            .abs()
            .max((height / 2.0 - radius).abs())
            .max((tip.len() - radius).abs());
        let squeezed = 1.0 - radius.max(height / 2.0) / bend;
        Ok(Self {
            wall,
            flare: 1.5 * most / (bend * turn * PI / 180.0 * squeezed),
            label: format!(
                "duct of {radius} to {width} x {height}, turn {turn}, bend {bend}, collar \
                 {collar}, wall {wall}"
            ),
            case: ChangingCase {
                stops: stops.to_vec(),
                path,
                change: SweepChange::Eased,
                options: SweepOptions {
                    up: Direction::Y,
                    wall: SweepWall::Inside(wall),
                    tolerance: tolerance()?,
                    ..SweepOptions::default()
                },
            },
        })
    }
}

/// A straight tube from an outline with a neck
#[derive(Clone, Debug)]
pub struct Neck {
    /// The corners of the outline
    pub outline: Vec<feruscad_kernel::V2>,
    /// The wall, on either side of it
    pub wall: SweepWall,
    /// How thick the wall is
    pub thickness: f64,
}

impl Neck {
    /// The tube of a seed
    pub fn new(seed: u64) -> Self {
        let mut dice = Dice::new(seed);
        let outline = neck_outline(&mut dice);
        let thickness = dice.between(0.6, 4.0);
        Self {
            outline,
            wall: if dice.pick(3) > 0 {
                SweepWall::Inside(thickness)
            } else {
                SweepWall::Outside(thickness)
            },
            thickness,
        }
    }

    /// Builds it, 10 mm high
    pub fn solid(&self) -> Drawn<Result<Solid, SweepError>> {
        let options = SweepOptions {
            wall: self.wall,
            ..SweepOptions::default()
        };
        let path = Wire::line(ORIGIN, v3(0.0, 0.0, 10.0))?;
        let profile = Profile::new(Loop::polygon(&self.outline)?)?;
        Ok(feruscad_kernel::sweep(&profile, &path, &options))
    }
}

/// A bend that is mostly too tight for its outline
#[derive(Clone, Debug)]
pub struct TightBend {
    profile: Profile,
    options: SweepOptions,
    bend: Bend,
    /// What was drawn, for a report
    pub label: String,
}

impl TightBend {
    /// The bend of a seed
    pub fn new(seed: u64) -> Drawn<Self> {
        let mut dice = Dice::new(seed);
        let (a, b) = (dice.between(3.0, 30.0), dice.between(3.0, 30.0));
        let (wall, first) = (dice.between(0.5, 2.5), dice.between(2.0, 20.0));
        let shape = [Shape::Circle, Shape::Rectangle, Shape::Oval, Shape::Polygon][dice.row(4)];
        let outline = match shape {
            Shape::Polygon => Loop::polysides(a, 3 + dice.row(6), 0.0)?,
            _ => shape.drawn(2.0 * a, 2.0 * b, &mut dice)?,
        };
        let wall = match dice.pick(3) {
            0 => SweepWall::Solid,
            1 => SweepWall::Inside(wall.min(0.3 * a.min(b))),
            _ => SweepWall::Outside(wall),
        };
        let chord = dice.between(0.01, 0.1);
        let options = SweepOptions {
            wall,
            tolerance: Tolerance::new(chord, dice.between(2.0, 15.0))?,
            ..SweepOptions::default()
        };
        let turn = dice.between(20.0, 150.0);
        let radius = a * dice.between(0.3, 1.0);
        Ok(Self {
            label: format!("{} {a} {b}, {wall:?}, turn {turn}", shape.name()),
            profile: Profile::new(outline)?,
            options,
            bend: Bend {
                radius,
                first,
                turn,
                last: 5.0,
            },
        })
    }

    /// Builds it, and if the bend is too tight once more with the radius that is asked for
    pub fn tries(&self) -> Drawn<Vec<Result<Solid, SweepError>>> {
        let mut bend = self.bend;
        let mut out = Vec::new();
        for _ in 0..2 {
            let made = feruscad_kernel::sweep(&self.profile, &bend.path()?, &self.options);
            let least = match made {
                Err(SweepError::TightBend { least, .. }) => Some(least),
                _ => None,
            };
            out.push(made);
            let Some(least) = least else {
                break;
            };
            bend.radius = least;
        }
        Ok(out)
    }
}

/// An outline of any kind, some with a hole
pub(super) fn mixed_outline(dice: &mut Dice, size: f64, holed: bool) -> Drawn<Profile> {
    let (a, b) = (size * dice.between(0.6, 1.4), size * dice.between(0.6, 1.4));
    let turn = Affine2::turn(dice.between(-20.0, 20.0));
    let shape = Shape::ALL[dice.row(Shape::ALL.len())];
    let outline = shape.drawn(a, b, dice)?.moved(turn)?;
    if holed {
        Profile::with_holes(outline, vec![Loop::circle(0.12 * size)?])
    } else {
        Profile::new(outline)
    }
}

fn mixed_wall(dice: &mut Dice, size: f64) -> SweepWall {
    let wall = size * dice.between(0.05, 0.12);
    match dice.pick(4) {
        0 => SweepWall::Inside(wall),
        1 => SweepWall::Outside(wall),
        _ => SweepWall::Solid,
    }
}

/// Outlines that change on the way, with every frame and kind of size
pub fn changing_case(seed: u64) -> Drawn<ChangingCase> {
    let mut dice = Dice::new(seed);
    let way = Way::ALL[dice.row(5)];
    let path = way.drawn(&mut dice)?;
    let count = 2 + dice.row(3);
    let holed = dice.one_in(4);
    let mut stops = Vec::new();
    for i in 0..count {
        let at = match i {
            0 => 0.0,
            i if i == count - 1 => 1.0,
            i => (i as f64 + dice.between(-0.3, 0.3)) / (count - 1) as f64,
        };
        stops.push(SweepStop {
            profile: mixed_outline(&mut dice, 8.0, holed)?,
            at,
        });
    }
    let bulge = dice.between(0.0, 6.0);
    let change = match dice.pick(3) {
        0 => SweepChange::Smooth { bulge },
        1 => SweepChange::Straight,
        _ => SweepChange::Eased,
    };
    let aside = dice.shift(30.0);
    let frame = match dice.pick(5) {
        0 => SweepFrame::Bending,
        1 => SweepFrame::Upright(Direction::X),
        2 => SweepFrame::Upright(Direction::new(v3(0.3, 1.0, 0.2))?),
        3 => SweepFrame::Toward(path.moved(Affine::shift(aside))?),
        _ => SweepFrame::Steady,
    };
    let (x, y) = (dice.between(0.5, 1.5), dice.between(0.5, 1.5));
    let middle = dice.between(0.2, 0.8);
    let sizes = [(0.0, 1.0, 1.0), (middle, x, y), (1.0, y, x)]
        .map(|(at, x, y)| SizeStop { at, x, y })
        .to_vec();
    let size = match dice.pick(4) {
        0 => SweepSize::Stops(sizes),
        1 => SweepSize::EvenStops(sizes),
        _ => SweepSize::Same,
    };
    let turn = dice.between(-90.0, 90.0);
    let twist = if dice.one_in(3) {
        SweepTwist::Total(turn)
    } else {
        SweepTwist::None
    };
    Ok(ChangingCase {
        stops,
        path,
        change,
        options: SweepOptions {
            frame,
            up: Direction::Y,
            twist,
            size,
            wall: mixed_wall(&mut dice, 8.0),
            tolerance: tolerance()?,
        },
    })
}

/// A path beside the way along z, on the side that `way` points to
fn beside_way(dice: &mut Dice, way: V3, long: f64) -> Drawn<Wire> {
    let corners = dice.one_in(2);
    let points =
        [0.0, 1.0, 2.0, 3.0].map(|i| way * dice.between(5.0, 12.0) + v3(0.0, 0.0, long * i / 3.0));
    if corners {
        Wire::lines(&points)
    } else {
        Wire::bezier(&points)
    }
}

/// An outline that reaches out to paths beside the way
pub fn guided_case(seed: u64) -> Drawn<SweepCase> {
    let mut dice = Dice::new(seed);
    let holed = dice.one_in(4);
    let profile = mixed_outline(&mut dice, 10.0, holed)?;
    let straight = dice.pick(3) > 0;
    let long = dice.between(20.0, 60.0);
    let path = if straight {
        Wire::line(ORIGIN, v3(0.0, 0.0, long))?
    } else {
        Way::Bezier.drawn(&mut dice)?
    };
    let kind = dice.pick(3);
    let size = if straight {
        let mut beside = |way: V3| beside_way(&mut dice, way, long);
        let right = beside(v3(1.0, 0.0, 0.0))?;
        let left = beside(v3(-1.0, 0.0, 0.0))?;
        let top = beside(v3(0.0, 1.0, 0.0))?;
        let bottom = beside(v3(0.0, -1.0, 0.0))?;
        let which = 1 + dice.pick(15);
        match kind {
            0 => SweepSize::WidthTo(right),
            1 => SweepSize::ReachTo(right),
            _ => SweepSize::Guides(SweepGuides {
                right: (which & 1 != 0).then_some(right),
                left: (which & 2 != 0).then_some(left),
                top: (which & 4 != 0).then_some(top),
                bottom: (which & 8 != 0).then_some(bottom),
            }),
        }
    } else {
        let guide = path.moved(Affine::shift(v3(dice.between(7.0, 15.0), 0.0, 0.0)))?;
        if kind == 0 {
            SweepSize::WidthTo(guide)
        } else {
            SweepSize::ReachTo(guide)
        }
    };
    let wall = mixed_wall(&mut dice, 10.0);
    Ok(SweepCase {
        // the guides decide it
        volume: f64::NAN,
        ends: ends_of(&path)?,
        label: format!("{size:?}, {wall:?}"),
        profile,
        path,
        options: SweepOptions {
            size,
            wall,
            tolerance: tolerance()?,
            ..SweepOptions::default()
        },
    })
}

/// A loft between random outlines, straight or smooth, some with tips
#[derive(Clone, Debug)]
pub struct LoftCase {
    /// The outlines
    pub sections: Vec<Section>,
    /// How they join
    pub options: LoftOptions,
}

impl LoftCase {
    /// The loft of a seed
    pub fn new(seed: u64) -> Drawn<Self> {
        let mut dice = Dice::new(seed);
        let count = 1 + dice.pick(4);
        let holed = dice.one_in(4);
        let mut sections = Vec::new();
        let mut z = 0.0;
        for _ in 0..count {
            let profile = mixed_outline(&mut dice, 16.0, holed)?;
            let tilt = Affine::turn_x(dice.between(-12.0, 12.0));
            let aside = dice.shift(3.0);
            sections.push(Section {
                profile,
                place: tilt.then(Affine::shift(v3(aside.x, aside.y, z))),
            });
            z += dice.between(8.0, 25.0);
        }
        let ruled = dice.one_in(2);
        let bulge = dice.between(0.0, 8.0);
        let low = v3(dice.between(-3.0, 3.0), 0.0, -dice.between(6.0, 14.0));
        let high = v3(dice.between(-3.0, 3.0), 0.0, z);
        // a hole cannot end in a tip
        let start_point = (dice.one_in(3) && !holed).then_some(low);
        let end_point = ((dice.one_in(3) || count == 1) && !holed).then_some(high);
        Ok(Self {
            sections,
            options: LoftOptions {
                course: if ruled {
                    LoftCourse::Ruled
                } else {
                    LoftCourse::Smooth { bulge }
                },
                start_point,
                end_point,
                tolerance: tolerance()?,
            },
        })
    }

    /// Builds it
    pub fn solid(&self) -> Result<Solid, SweepError> {
        loft_shaped(&self.sections, &self.options)
    }
}
