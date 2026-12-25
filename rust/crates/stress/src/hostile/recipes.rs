//! Runs of Booleans on shapes that are hard on purpose

use bloodcad_kernel::{
    Affine, Loop, ORIGIN, Operation, Profile, RoundOptions, Section, ShapeError, Solid, Tolerance,
    V2, V3, cylinder, extrude, loft, v2, v3,
};

use crate::cases::{Case, Family, block_at};
use crate::dice::Dice;
use crate::hostile::judge::MOST_ASTRAY;

/// A solid and what to do to it, one step after the other
#[derive(Clone, Debug)]
pub struct Recipe {
    /// The solid to start with
    pub first: Solid,
    /// What to do with which tool
    pub steps: Vec<(Operation, Solid)>,
    /// Places that have to be compared, besides random ones
    pub spots: Vec<V3>,
    /// The volume at the end, where it is known
    pub volume: Option<KnownVolume>,
    /// Whether all tools go in with one call, as `join_all` and `cut_all` take them. All steps have to
    /// do the same then
    pub together: bool,
}

/// What the last result of a recipe should hold, in mm³
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct KnownVolume {
    /// All of it, as if nothing was too thin
    pub whole: f64,
    /// What the kernel may lose or gain, as it can take a gap or a wall no wider than
    /// [`MOST_ASTRAY`] for nothing. A face beside one can move across it with all of its area
    pub thin: f64,
}

/// A family of recipes
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hostile {
    /// Blocks with whole coordinates, where the answer is exact
    Whole,
    /// Blocks whose faces lie on planes 1e-12 to 1e-3 mm apart. Every cell between the planes is
    /// compared
    Planes,
    /// The same, turned
    TurnedPlanes,
    /// The same with 30 steps
    LongPlanes,
    /// Wedges that all have one edge in common, or nearly so
    Hinge,
    /// Pyramids that all have their tip in one place, or nearly so
    Tips,
    /// Needles and wedges with angles down to a thousandth of a degree
    Slivers,
    /// Cylinders that touch along a line, or nearly so
    Tangent,
    /// Walls and gaps of 0.1 to 100 specks
    Walls,
    /// Shapes of 1e-3 mm beside some of 1e5 mm
    Sizes,
    /// Curves whose facets are only a few specks long
    Fine,
    /// 30 holes that come closer to each other than a speck
    Holes,
    /// Plates with holes, pockets, bosses and wedges in sizes that people draw, one after the other
    Ordinary,
    /// The same, up to a million mm from the origin
    Far,
    /// Round outlines of any radius with thousands of points, cut across
    Curves,
    /// Hollow boxes in each other
    Hollow,
    /// Faces that cross at angles down to 0.00001 of a turn, in sizes that people draw
    Ramps,
    /// Pairs of all kinds of shapes, those of the other searches
    Shapes,
    /// Many solids joined or cut with one call
    Many,
    /// 100 steps that all end at one edge or corner, each beside the others
    Same,
    /// 100 steps that each reach a little farther than the last
    Creep,
}

/// Distances around those that the kernel looks at
const NEAR: [f64; 22] = [
    0.0, 1e-12, 1e-10, 1e-9, 1e-8, 1e-7, 3e-7, 6e-7, 9e-7, 1.1e-6, 2e-6, 3.9e-6, 5e-6, 9e-6,
    1.5e-5, 1.9e-5, 2.1e-5, 2.6e-5, 4.5e-5, 9e-5, 2e-4, 1e-3,
];

fn near(d: &mut Dice) -> f64 {
    d.sign() * NEAR[d.row(NEAR.len())]
}

fn some_operation(d: &mut Dice) -> Operation {
    match d.pick(5) {
        0 | 1 => Operation::Union,
        2 | 3 => Operation::Cut,
        _ => Operation::Intersect,
    }
}

/// Union or cut, so that something is left after many steps
fn join_or_cut(d: &mut Dice) -> Operation {
    if d.one_in(2) {
        Operation::Union
    } else {
        Operation::Cut
    }
}

pub(crate) fn between(low: V3, high: V3) -> Result<Solid, ShapeError> {
    use bloodcad_kernel::{BoxPosition, block};
    block(high - low, BoxPosition::Corner(low))
}

/// Planes across each axis, and blocks that reach from one to another
struct Cells {
    planes: [Vec<f64>; 3],
    /// First the block to start with
    blocks: Vec<(Operation, [[usize; 2]; 3])>,
}

impl Cells {
    fn new(d: &mut Dice, planes: [Vec<f64>; 3], steps: usize, long: bool) -> Self {
        let pair = |d: &mut Dice, count: usize| {
            let one = d.row(count);
            let other = (one + 1 + d.row(count - 1)) % count;
            [one.min(other), one.max(other)]
        };
        // the kernel makes no block thinner than a speck, and of 30 random ones some always would be
        let row = |d: &mut Dice, planes: &[f64]| {
            let mut found = pair(d, planes.len());
            while long && planes[found[1]] - planes[found[0]] < 3e-5 {
                found = pair(d, planes.len());
            }
            found
        };
        let blocks = (0..=steps)
            .map(|i| {
                let op = if i == 0 {
                    Operation::Union
                } else if long {
                    join_or_cut(d)
                } else {
                    some_operation(d)
                };
                (op, [0, 1, 2].map(|k| row(d, &planes[k])))
            })
            .collect();
        Self { planes, blocks }
    }

    fn place(&self, at: [usize; 3]) -> V3 {
        v3(
            self.planes[0][at[0]],
            self.planes[1][at[1]],
            self.planes[2][at[2]],
        )
    }

    fn recipe(&self, by: Affine, is_exact: bool) -> Result<Recipe, ShapeError> {
        let mut solids = self.blocks.iter().map(|(op, room)| {
            let block = between(
                self.place(room.map(|r| r[0])),
                self.place(room.map(|r| r[1])),
            )?;
            Ok((*op, block.moved(by)?))
        });
        let (_, first) = solids.next().expect("there is a block to start with")?;
        let steps = solids.collect::<Result<_, ShapeError>>()?;
        let mut spots = Vec::new();
        let mut volume = KnownVolume::default();
        let mut surface = 0.0;
        let counts = [0, 1, 2].map(|k| self.planes[k].len() - 1);
        for z in 0..counts[2] {
            for y in 0..counts[1] {
                for x in 0..counts[0] {
                    let (low, high) = (self.place([x, y, z]), self.place([x + 1, y + 1, z + 1]));
                    // off the middle, so that no line up from there meets a diagonal
                    let size = high - low;
                    spots.push(
                        by.point(low + v3(0.5171 * size.x, 0.4867 * size.y, 0.5093 * size.z)),
                    );
                    if self.holds([x, y, z]) {
                        volume.whole += size.x * size.y * size.z;
                        for (axis, face) in [
                            (0, size.y * size.z),
                            (1, size.z * size.x),
                            (2, size.x * size.y),
                        ] {
                            let c = [x, y, z];
                            let has_low = c[axis] > 0 && {
                                let mut n = c;
                                n[axis] -= 1;
                                self.holds(n)
                            };
                            let has_high = c[axis] + 1 < counts[axis] && {
                                let mut n = c;
                                n[axis] += 1;
                                self.holds(n)
                            };
                            let exposed = usize::from(!has_low) + usize::from(!has_high);
                            surface += face * exposed as f64;
                        }
                    }
                }
            }
        }
        if !is_exact {
            // a surface that moves by up to `MOST_ASTRAY` everywhere changes volume by at most its
            // area times that, or the outer box area when nothing should be left
            let long = self.planes.each_ref().map(|p| p[p.len() - 1] - p[0]);
            let box_area = 2.0 * (long[0] * long[1] + long[1] * long[2] + long[2] * long[0]);
            volume.thin = surface.max(box_area) * MOST_ASTRAY;
        }
        Ok(Recipe {
            first,
            steps,
            spots,
            volume: Some(volume),
            together: false,
        })
    }

    fn holds(&self, cell: [usize; 3]) -> bool {
        self.blocks.iter().fold(false, |is, (op, room)| {
            let has = (0..3).all(|k| (room[k][0]..room[k][1]).contains(&cell[k]));
            match op {
                Operation::Union => is || has,
                Operation::Cut => is && !has,
                Operation::Intersect => is && has,
            }
        })
    }
}

fn whole_planes(d: &mut Dice) -> [Vec<f64>; 3] {
    let count = 4 + d.row(4);
    [0, 1, 2].map(|_| (0..count).map(|i| i as f64).collect())
}

/// Two or three groups of planes that nearly lie on each other
fn near_planes(d: &mut Dice) -> [Vec<f64>; 3] {
    [0, 1, 2].map(|_| {
        let mut all = Vec::new();
        for group in 0..2 + d.pick(2) {
            let at = 2.0 * group as f64 + d.between(0.0, 1.0);
            all.push(at);
            all.extend((0..d.pick(3)).map(|_| at + near(d)));
        }
        all.sort_by(f64::total_cmp);
        all.dedup();
        all
    })
}

/// A prism over an outline, from below zero up to a height
pub(crate) fn prism(points: &[V2], low: f64, high: f64) -> Result<Solid, ShapeError> {
    extrude(
        &Profile::new(Loop::polygon(points)?)?,
        high - low,
        Tolerance::STANDARD,
    )?
    .moved(Affine::shift(v3(0.0, 0.0, low)))
}

pub(crate) fn around(degrees: f64, radius: f64) -> V2 {
    let (s, c) = bloodcad_kernel::trig::sin_cos(degrees.to_radians());
    v2(radius * c, radius * s)
}

fn wedge(d: &mut Dice) -> Result<Solid, ShapeError> {
    let start = if d.one_in(2) {
        30.0 * d.pick(12) as f64
    } else {
        d.between(0.0, 360.0)
    };
    let open = if d.one_in(3) {
        d.tiny(-3.0, 1.0)
    } else {
        d.between(10.0, 170.0)
    };
    let tip = v2(near(d), near(d)) * if d.one_in(2) { 0.0 } else { 1.0 };
    let long = d.between(2.0, 6.0);
    let low = if d.one_in(2) { 0.0 } else { near(d) };
    prism(
        &[
            tip,
            tip + around(start, long),
            tip + around(start + open, long),
        ],
        low - 1.0 - d.pick(2) as f64,
        1.0 + d.pick(2) as f64,
    )
}

fn pyramid(d: &mut Dice) -> Result<Solid, ShapeError> {
    let tip = v3(near(d), near(d), near(d)) * if d.one_in(2) { 0.0 } else { 1.0 };
    let turn = d.turn();
    let start = d.between(0.0, 360.0);
    let sides = 3 + d.pick(4);
    let wide = d.tiny(-2.0, 0.7);
    let mut points: Vec<V3> = (0..sides)
        .map(|i| {
            let at = around(start + 360.0 * i as f64 / sides as f64, wide);
            turn.vector(v3(at.x, at.y, 3.0)) + tip
        })
        .collect();
    points.push(tip);
    Solid::hull_of_points(&points).map_err(|_| bloodcad_kernel::ShapeErrorKind::Degenerate.into())
}

fn sliver(d: &mut Dice) -> Result<Solid, ShapeError> {
    let long = d.between(2.0, 12.0);
    let width = d.tiny(-5.0, 0.0);
    match d.pick(3) {
        0 => prism(
            &[v2(0.0, 0.0), v2(long, 0.0), v2(d.between(0.0, long), width)],
            -1.0,
            1.0,
        ),
        1 => block_at(v3(long, width, d.tiny(-5.0, 0.5)), ORIGIN),
        _ => {
            let base = Profile::new(Loop::polygon(&[
                v2(0.0, 0.0),
                v2(long, 0.0),
                v2(long, width),
            ])?)?;
            let top = Profile::new(Loop::polygon(&[
                v2(0.0, 0.0),
                v2(long, -width),
                v2(long, 2.0 * width),
            ])?)?;
            loft(
                &[Section::at_height(base, -1.0), Section::at_height(top, 1.0)],
                Tolerance::STANDARD,
            )
        }
    }
}

pub(crate) fn bar(
    radius: f64,
    low: f64,
    high: f64,
    at: V2,
    tolerance: Tolerance,
) -> Result<Solid, ShapeError> {
    cylinder(
        radius,
        high - low,
        RoundOptions {
            at: v3(at.x, at.y, low),
            tolerance,
            ..RoundOptions::default()
        },
    )
}

pub(crate) fn plain(first: Solid, steps: Vec<(Operation, Solid)>) -> Recipe {
    Recipe {
        first,
        steps,
        spots: Vec::new(),
        volume: None,
        together: false,
    }
}

/// Starts with one shape and goes on with others of the same kind
fn row_of(
    d: &mut Dice,
    count: u64,
    mut one: impl FnMut(&mut Dice) -> Result<Solid, ShapeError>,
) -> Result<Recipe, ShapeError> {
    let first = one(d)?;
    let steps = (0..count)
        .map(|_| Ok((some_operation(d), one(d)?)))
        .collect::<Result<_, ShapeError>>()?;
    Ok(plain(first, steps))
}

impl Recipe {
    fn moved(self, by: Affine) -> Result<Self, ShapeError> {
        Ok(Self {
            first: self.first.moved(by)?,
            steps: self
                .steps
                .iter()
                .map(|(op, s)| Ok((*op, s.moved(by)?)))
                .collect::<Result<_, ShapeError>>()?,
            spots: self.spots.iter().map(|&p| by.point(p)).collect(),
            volume: self.volume,
            together: self.together,
        })
    }

    fn sometimes_turned(self, d: &mut Dice) -> Result<Self, ShapeError> {
        let by = d.place(20.0);
        if d.one_in(2) {
            Ok(self)
        } else {
            self.moved(by)
        }
    }

    /// The recipe of a seed
    pub fn build(family: Hostile, seed: u64) -> Result<Self, ShapeError> {
        let mut d = Dice::new(seed);
        let d = &mut d;
        match family {
            Hostile::Whole => {
                let planes = whole_planes(d);
                let steps = 1 + d.row(30);
                Cells::new(d, planes, steps, true).recipe(Affine::IDENTITY, true)
            }
            Hostile::Planes | Hostile::TurnedPlanes => {
                let planes = near_planes(d);
                let steps = 1 + d.row(4);
                let by = if family == Hostile::Planes {
                    Affine::IDENTITY
                } else {
                    d.place(20.0)
                };
                Cells::new(d, planes, steps, false).recipe(by, false)
            }
            Hostile::LongPlanes => {
                let planes = near_planes(d);
                let by = if d.one_in(2) {
                    Affine::IDENTITY
                } else {
                    d.place(20.0)
                };
                Cells::new(d, planes, 30, true).recipe(by, false)
            }
            Hostile::Hinge => {
                let count = 1 + d.pick(6);
                row_of(d, count, wedge)?.sometimes_turned(d)
            }
            Hostile::Tips => {
                let count = 1 + d.pick(4);
                row_of(d, count, pyramid)
            }
            Hostile::Slivers => {
                let count = 1 + d.pick(3);
                row_of(d, count, |d| {
                    let by = if d.one_in(3) {
                        Affine::shift(d.shift(0.5))
                    } else {
                        Affine::turn_z(d.tiny(-4.0, 2.0)).then(Affine::shift(v3(
                            d.between(-1.0, 1.0),
                            near(d),
                            near(d),
                        )))
                    };
                    sliver(d)?.moved(by)
                })?
                .sometimes_turned(d)
            }
            Hostile::Tangent => {
                let t = Tolerance::new(0.05, d.between(5.0, 30.0))?;
                let r = d.between(1.0, 3.0);
                let first = bar(r, 0.0, 4.0, v2(0.0, 0.0), t)?;
                let steps = (0..1 + d.pick(3))
                    .map(|_| {
                        let own = d.between(0.5, 2.5);
                        let away = if d.one_in(2) {
                            r + own
                        } else {
                            (r - own).abs()
                        };
                        let turn = if d.one_in(2) {
                            90.0 * d.pick(4) as f64
                        } else {
                            d.between(0.0, 360.0)
                        };
                        let low = d.pick(3) as f64 - 1.0 + near(d);
                        let high = 3.0 + d.pick(3) as f64 + near(d);
                        let at = around(turn, away + near(d));
                        Ok((some_operation(d), bar(own, low, high, at, t)?))
                    })
                    .collect::<Result<_, ShapeError>>()?;
                plain(first, steps).sometimes_turned(d)
            }
            Hostile::Walls => {
                let wall = |d: &mut Dice| 2e-5 * d.tiny(-1.0, 2.0);
                let first = block_at(v3(6.0, 6.0, 4.0), ORIGIN)?;
                let mut steps = Vec::new();
                let mut x = -2.5;
                for _ in 0..1 + d.pick(4) {
                    let wide = d.between(0.2, 1.0);
                    let deep = if d.one_in(2) { 3.0 } else { 2.0 - wall(d) };
                    let tool =
                        between(v3(x, -2.0, -deep), v3(x + wide, d.between(-1.0, 4.0), 5.0))?;
                    steps.push((Operation::Cut, tool));
                    x += wide + wall(d);
                }
                plain(first, steps).sometimes_turned(d)
            }
            Hostile::Sizes => {
                let large = d.tiny(1.0, 5.0);
                let first = block_at(v3(large, large, d.between(1.0, 10.0)), ORIGIN)?;
                let steps = (0..1 + d.pick(4))
                    .map(|_| {
                        let size = d.tiny(-3.0, 1.0);
                        let at = v3(
                            large * d.between(-0.5, 0.5),
                            large * d.between(-0.5, 0.5),
                            first.bounds().high.z + if d.one_in(2) { 0.0 } else { size * 0.4 },
                        );
                        let tool = if d.one_in(2) {
                            block_at(v3(size, size, size), at)?
                        } else {
                            bar(size, 0.0, size, v2(0.0, 0.0), Tolerance::STANDARD)?
                                .moved(Affine::shift(at))?
                        };
                        Ok((join_or_cut(d), tool))
                    })
                    .collect::<Result<_, ShapeError>>()?;
                plain(first, steps).sometimes_turned(d)
            }
            Hostile::Fine => {
                // corners of a round outline that lie so close to each other
                let step = 2e-5 * d.tiny(-1.0, 2.0);
                let count = 60 + d.row(240);
                let radius = d.tiny(-2.0, 2.0);
                let sweep = (step * count as f64 / radius).min(3.0);
                let mut points: Vec<V2> = (0..=count)
                    .map(|i| {
                        let turn = sweep * i as f64 / count as f64;
                        around(turn.to_degrees(), radius)
                    })
                    .collect();
                points.push(v2(0.0, 0.0));
                let high = d.between(0.1, 1.0);
                let first = prism(&points, 0.0, high)?;
                let tool = block_at(v3(0.01, 0.01, high), v3(0.0, 0.0, 0.0))?;
                Ok(plain(first, vec![(join_or_cut(d), tool)]))
            }
            Hostile::Holes => {
                let t = Tolerance::new(0.05, 30.0)?;
                let first = block_at(v3(20.0, 20.0, 2.0), ORIGIN)?;
                let steps = (0..30)
                    .map(|i| {
                        let row = f64::from(i % 6);
                        let column = f64::from(i / 6);
                        let own = 1.5 + near(d);
                        let at = v2(3.0 * row - 7.5 + near(d), 3.0 * column - 6.0 + near(d));
                        Ok((Operation::Cut, bar(own, -2.0, 2.0, at, t)?))
                    })
                    .collect::<Result<_, ShapeError>>()?;
                Ok(plain(first, steps))
            }
            Hostile::Ordinary => ordinary(d),
            Hostile::Far => {
                let r = ordinary(d)?;
                let reach = d.tiny(2.0, 5.9);
                r.moved(d.turn().then(Affine::shift(d.shift(reach))))
            }
            Hostile::Curves => {
                let radius = d.tiny(-1.0, 3.0);
                let step = d.tiny(-4.6, -1.0);
                let count = 60 + d.row(300);
                let sweep = (step * count as f64 / radius).min(3.0);
                let (points, _) = pie(radius, sweep, count);
                let high = d.between(0.1, 1.0);
                let far = points[count / 2];
                let first = prism(&points, 0.0, high)?;
                let size = 0.02 + 0.2 * step * count as f64;
                let tool = block_at(v3(size, size, 0.5 * high), v3(far.x, far.y, high))?;
                Ok(plain(first, vec![(join_or_cut(d), tool)]))
            }
            Hostile::Hollow => {
                let count = 2 + d.pick(6);
                let size = d.between(4.0, 10.0);
                let mut now = size;
                let first = block_at(v3(size, size, size), ORIGIN)?;
                let steps = (0..count)
                    .map(|i| {
                        now = (now - 2.0 * near(d).abs() - if d.one_in(2) { 0.5 } else { 0.0 })
                            .max(0.1);
                        let at = v3(near(d), 0.0, 0.0) * if d.one_in(2) { 0.0 } else { 1.0 };
                        let op = if i % 2 == 0 {
                            Operation::Cut
                        } else {
                            Operation::Union
                        };
                        Ok((op, block_at(v3(now, now, now), at)?))
                    })
                    .collect::<Result<_, ShapeError>>()?;
                plain(first, steps).sometimes_turned(d)
            }
            Hostile::Ramps => {
                let first = between(ORIGIN, v3(20.0, 10.0, 5.0))?;
                let steps = (0..1 + d.pick(3))
                    .map(|_| {
                        let rise = d.tiny(-5.0, -1.0);
                        let (long, start) = (d.between(5.0, 40.0), d.between(-5.0, 15.0));
                        let level = if d.one_in(2) { 5.0 } else { 0.0 };
                        let tool = prism(
                            &[
                                v2(start, level),
                                v2(start + long, level - rise * long),
                                v2(start + long, level + rise * long),
                            ],
                            d.between(-2.0, 4.0),
                            12.0,
                        )?;
                        // it stands up, with its long side along the plate
                        let turn = Affine::turn_x(90.0)
                            .then(Affine::shift(v3(0.0, 10.0, 0.0)))
                            .then(Affine::turn_z(if d.one_in(2) {
                                0.0
                            } else {
                                d.tiny(-3.0, 1.0)
                            }));
                        Ok((some_operation(d), tool.moved(turn)?))
                    })
                    .collect::<Result<_, ShapeError>>()?;
                plain(first, steps).sometimes_turned(d)
            }
            Hostile::Shapes => {
                let kinds = Family::ALL;
                let case = Case::build(kinds[d.row(kinds.len())], d.roll())?;
                Ok(plain(case.p, vec![(some_operation(d), case.q)]))
            }
            Hostile::Same => same_place(d, false),
            Hostile::Creep => same_place(d, true),
            Hostile::Many => {
                let count = 2 + d.pick(6);
                let mut r = match d.pick(3) {
                    0 => ordinary(d)?,
                    1 => row_of(d, count, wedge)?,
                    _ => row_of(d, count, pyramid)?,
                };
                let op = join_or_cut(d);
                for step in &mut r.steps {
                    step.0 = op;
                }
                r.together = true;
                r.sometimes_turned(d)
            }
        }
    }
}

/// A block that 100 tools change at one edge
fn same_place(d: &mut Dice, creeps: bool) -> Result<Recipe, ShapeError> {
    let first = between(ORIGIN, v3(10.0, 10.0, 10.0))?;
    let kind = d.pick(2) + if creeps { 0 } else { 2 };
    let op = join_or_cut(d);
    let creep = 2e-5 * d.tiny(-1.0, 0.4);
    let steps = (0..100)
        .map(|i| {
            let i = f64::from(i);
            let sign = if op == Operation::Cut { -1.0 } else { 1.0 };
            let level = match kind {
                0 | 1 => 10.0 + sign * i * creep,
                _ => 10.0 + d.between(-creep, creep),
            };
            let (low, high) = if op == Operation::Cut {
                (level, 11.0)
            } else {
                (9.0, level)
            };
            let tool = match kind {
                // over half of the top
                0 => between(v3(5.0, -1.0, low), v3(11.0, 11.0, high))?,
                // over a strip that is a little longer each time
                1 => between(v3(5.0, -1.0, low), v3(8.0 + i * creep, 11.0, high))?,
                2 => between(
                    v3(5.0 + d.between(-creep, creep), -1.0, low),
                    v3(11.0, 11.0, high),
                )?,
                // bars that all touch the edge
                _ => {
                    let own = d.between(0.5, 3.0);
                    let turn = d.between(0.0, 90.0);
                    let middle = v2(10.0, 10.0) + around(turn, own + d.between(-creep, creep));
                    bar(own, d.between(-1.0, 5.0), 11.0, middle, Tolerance::STANDARD)?
                }
            };
            Ok((op, tool))
        })
        .collect::<Result<_, ShapeError>>()?;
    plain(first, steps).sometimes_turned(d)
}

/// A round piece of pie with its tip at the origin, and how far its corners are from each other
pub(crate) fn pie(radius: f64, sweep: f64, count: usize) -> (Vec<V2>, f64) {
    let mut points: Vec<V2> = (0..=count)
        .map(|i| around((sweep * i as f64 / count as f64).to_degrees(), radius))
        .collect();
    points.push(v2(0.0, 0.0));
    (points, radius * sweep / count as f64)
}

/// A plate and what people do to one
fn ordinary(d: &mut Dice) -> Result<Recipe, ShapeError> {
    let half = |d: &mut Dice, most: u64| 0.5 * (1 + d.pick(2 * most)) as f64;
    let size = v3(20.0 + half(d, 40), 10.0 + half(d, 30), 2.0 + half(d, 10));
    let first = between(ORIGIN, size)?;
    let steps = (0..2 + d.pick(10))
        .map(|_| {
            let grid = d.one_in(2);
            let mut at = |most: f64| {
                let p = d.between(0.0, most);
                if grid { (2.0 * p).round() / 2.0 } else { p }
            };
            let place = v2(at(size.x), at(size.y));
            let (low, high) = match d.pick(3) {
                // through, blind and on top, mostly flush with something
                0 => (-1.0, size.z + 1.0),
                1 => (size.z - half(d, 3), size.z + 1.0),
                _ => (size.z, size.z + half(d, 6)),
            };
            let tool = match d.pick(4) {
                0 | 1 => bar(half(d, 5), low, high, place, Tolerance::STANDARD)?,
                2 => between(
                    v3(place.x, place.y, low),
                    v3(place.x + half(d, 12), place.y + half(d, 12), high),
                )?,
                _ => {
                    let long = half(d, 12);
                    let turn = 15.0 * d.pick(24) as f64;
                    prism(
                        &[
                            place,
                            place + around(turn, long),
                            place + around(turn + 90.0, long),
                        ],
                        low,
                        high,
                    )?
                }
            };
            let op = if low == size.z {
                Operation::Union
            } else {
                Operation::Cut
            };
            Ok((op, tool))
        })
        .collect::<Result<_, ShapeError>>()?;
    plain(first, steps).sometimes_turned(d)
}

impl Hostile {
    /// All of them
    pub const ALL: [Self; 21] = [
        Self::Whole,
        Self::Planes,
        Self::TurnedPlanes,
        Self::LongPlanes,
        Self::Hinge,
        Self::Tips,
        Self::Slivers,
        Self::Tangent,
        Self::Walls,
        Self::Sizes,
        Self::Fine,
        Self::Holes,
        Self::Ordinary,
        Self::Far,
        Self::Curves,
        Self::Hollow,
        Self::Ramps,
        Self::Shapes,
        Self::Many,
        Self::Same,
        Self::Creep,
    ];

    /// The word for it on the command line
    pub fn name(self) -> &'static str {
        match self {
            Self::Whole => "whole",
            Self::Planes => "planes",
            Self::TurnedPlanes => "turned-planes",
            Self::LongPlanes => "long-planes",
            Self::Hinge => "hinge",
            Self::Tips => "tips",
            Self::Slivers => "slivers",
            Self::Tangent => "tangent",
            Self::Walls => "walls",
            Self::Sizes => "sizes",
            Self::Fine => "fine",
            Self::Holes => "holes",
            Self::Ordinary => "ordinary",
            Self::Far => "far",
            Self::Curves => "curves",
            Self::Hollow => "hollow",
            Self::Ramps => "ramps",
            Self::Shapes => "shapes",
            Self::Many => "many",
            Self::Same => "same",
            Self::Creep => "creep",
        }
    }
}
