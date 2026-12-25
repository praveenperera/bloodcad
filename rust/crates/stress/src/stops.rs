//! How soon long work ends once another thread asks it to
//!
//! The tasks take a second or so, and many are as large as the kernel lets them be

use std::f64::consts::TAU;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use eyre::{Result, WrapErr, bail};
use feruscad_kernel::trig::{sin, sin_cos};
use feruscad_kernel::{
    Affine, Affine2, BarRadius, Budget, CornerCut, CornerJoin, Direction, DirectionRules, Drawing,
    FewerOptions, FillRule, Font, FrameOptions, FreePatch, FreeSurface, GripOptions, HeightMap,
    Loop, Mesh, ORIGIN, OverhangAngle, PatchOptions, Plane, PlaneName, Profile, RectanglePosition,
    RepairOptions, RoundOptions, Section, ShapeError, Skin, Solid, SurfaceOptions, Taper,
    TextOptions, TextureOptions, TextureSpan, Tolerance, V2, V3, WallSide, WallWay, Wire, cylinder,
    extrude, frame, loft, revolve, v2, v3,
};

use crate::cuts::{jagged_pipe, large_ball, large_lattice};
use crate::dice::Dice;
use crate::free::{Free, Plan};
use crate::shells::{Opening, WallCase, WallWork};
use crate::stored::Digits;
use crate::trimmed::Trimmed;

mod curves;

type Work = Box<dyn Fn() -> Result<()> + Sync>;

/// Work that takes long
pub struct Task {
    /// What it does
    pub name: &'static str,
    /// Makes what the work starts from
    start: fn() -> Result<Work>,
}

/// What became of a task that was asked to stop at several moments
#[derive(Clone, Copy, Debug)]
pub struct Stops {
    /// How long it takes when nobody stops it
    pub whole: Duration,
    /// The longest time from the question to the end of the work
    pub latest: Duration,
    /// The share of the whole time after which that question came
    pub asked: f64,
    /// How many of the questions came while the work still went on
    pub met: u32,
}

/// Points of a circle
fn around(count: usize, radius: f64) -> impl Iterator<Item = V2> {
    (0..count).map(move |i| {
        let (s, c) = sin_cos(TAU * i as f64 / count as f64);
        v2(c * radius, s * radius)
    })
}

/// Copies of a loop in rows, `step` apart
fn rows(count: usize, step: f64, one: &Loop) -> Result<Vec<Loop>, ShapeError> {
    let wide = (count as f64).sqrt().ceil() as usize;
    let place = |i: usize| Affine2::shift((i % wide) as f64 * step, (i / wide) as f64 * step);
    (0..count).map(|i| one.moved(place(i))).collect()
}

fn disc() -> Result<Loop, ShapeError> {
    Loop::circle(1.0)
}

fn square() -> Result<Loop, ShapeError> {
    Loop::rectangle(1.0, 1.0, RectanglePosition::default())
}

fn squares(count: usize) -> Result<Drawing, ShapeError> {
    Drawing::from_loops(&rows(count, 3.0, &square()?)?, FillRule::EvenOdd)
}

/// The points of a circle with every other one farther out
fn zigzag(count: usize, by: f64) -> Vec<V2> {
    let rim = around(count, 100.0).enumerate();
    rim.map(|(i, p)| if i % 2 == 0 { p } else { p * by })
        .collect()
}

/// A smooth ring that goes in and out
fn waves() -> Result<Drawing, ShapeError> {
    Drawing::from_loops(&[Loop::through(&zigzag(2000, 1.03))?], FillRule::EvenOdd)
}

/// A strip of 1 mm that winds around itself
fn coil(turns: usize) -> Result<Loop, ShapeError> {
    const STEPS: usize = 40;
    let at = |i: usize, off: f64| {
        let (s, c) = sin_cos(TAU * i as f64 / STEPS as f64);
        v2(c, s) * (5.0 + 2.0 * i as f64 / STEPS as f64 + off)
    };
    let end = turns * STEPS;
    let points: Vec<V2> = (0..=end)
        .map(|i| at(i, 0.0))
        .chain((0..=end).rev().map(|i| at(i, 1.0)))
        .collect();
    Loop::polygon(&points)
}

fn plate() -> Result<(Loop, Vec<Loop>), ShapeError> {
    let outline = Loop::rectangle(200.0, 200.0, RectanglePosition::Corner(v2(-3.0, -3.0)))?;
    Ok((outline, rows(2400, 3.0, &square()?)?))
}

fn lattice() -> Result<Solid> {
    Ok(large_lattice(1_000_000.0)?)
}

/// A plate of 5 mm with round holes in rows
fn drilled(count: usize) -> Result<Solid> {
    let wide = (count as f64).sqrt().ceil() * 3.0 + 3.0;
    let outline = Loop::rectangle(wide, wide, RectanglePosition::Corner(v2(-3.0, -3.0)))?;
    let holes = rows(count, 3.0, &disc()?)?;
    let profile = Profile::with_holes(outline, holes)?;
    Ok(extrude(&profile, 5.0, Tolerance::STANDARD)?)
}

/// A post with its round side
fn post() -> Result<(Solid, Skin)> {
    let s = cylinder(60.0, 200.0, RoundOptions::default())?;
    let on = s.skin_at(v3(0.0, -60.0, 100.0), Direction::Z)?;
    Ok((s, on))
}

/// All tasks
pub fn tasks() -> impl Iterator<Item = &'static Task> {
    TASKS.iter().chain(curves::TASKS)
}

const TASKS: &[Task] = &[
    Task {
        name: "sort loops into a drawing",
        start: || {
            let loops = rows(10_000, 3.0, &disc()?)?;
            Ok(Box::new(move || {
                Drawing::from_loops(&loops, FillRule::EvenOdd)?;
                Ok(())
            }))
        },
    },
    Task {
        name: "fill circles that overlap",
        start: || {
            let loops = rows(6000, 1.5, &disc()?)?;
            Ok(Box::new(move || {
                Drawing::filled(&loops)?;
                Ok(())
            }))
        },
    },
    Task {
        name: "cut a drawing from another",
        start: || {
            let a = squares(15_000)?;
            let b = a.moved(Affine2::shift(0.4, 0.3))?;
            Ok(Box::new(move || {
                a.cut(&b)?;
                Ok(())
            }))
        },
    },
    Task {
        name: "offset squares",
        start: || {
            let d = squares(5000)?;
            Ok(Box::new(move || {
                d.offset(1.2, CornerJoin::Round)?;
                Ok(())
            }))
        },
    },
    Task {
        name: "offset a smooth ring",
        start: || {
            let d = waves()?;
            Ok(Box::new(move || {
                d.offset(-0.5, CornerJoin::Round)?;
                Ok(())
            }))
        },
    },
    Task {
        name: "make arcs of a smooth ring",
        start: || {
            let d = waves()?;
            Ok(Box::new(move || {
                d.as_arcs(2e-5, 1_000_000)?;
                Ok(())
            }))
        },
    },
    Task {
        name: "round corners of a drawing",
        start: || {
            let d = squares(5000)?;
            Ok(Box::new(move || {
                d.cut_corners(CornerCut::Round(0.2), |_| true)?;
                Ok(())
            }))
        },
    },
    Task {
        name: "find thin parts of a drawing",
        start: || {
            let d = squares(2000)?;
            Ok(Box::new(move || {
                d.thin_parts(0.9)?;
                Ok(())
            }))
        },
    },
    Task {
        name: "measure strokes of a coil",
        start: || {
            let d = Drawing::from_loops(&[coil(25)?], FillRule::EvenOdd)?;
            Ok(Box::new(move || {
                d.widths(Tolerance::STANDARD)?;
                Ok(())
            }))
        },
    },
    Task {
        name: "copy a drawing",
        start: || {
            let d = Drawing::filled(&[disc()?])?;
            let place = |i: i32| Affine2::shift(f64::from(i % 71) * 1.7, f64::from(i / 71) * 1.7);
            let places: Vec<Affine2> = (0..5000).map(place).collect();
            Ok(Box::new(move || {
                d.copies(&places)?;
                Ok(())
            }))
        },
    },
    Task {
        name: "draw a text",
        start: || {
            let bytes = include_bytes!("../../../../fonts/inter/Inter-Bold-subset.ttf");
            let font = Font::parse(bytes.as_slice())?;
            let text = "The quick brown fox jumps over the lazy dog\n".repeat(100);
            let options = TextOptions::default();
            Ok(Box::new(move || {
                font.draw(&text, &options)?;
                Ok(())
            }))
        },
    },
    Task {
        name: "extrude a wheel",
        start: || {
            let p = Profile::new(Loop::polygon(&zigzag(9800, 1.02))?)?;
            Ok(Box::new(move || {
                extrude(&p, 5.0, Tolerance::STANDARD)?;
                Ok(())
            }))
        },
    },
    Task {
        name: "extrude a coil",
        start: || {
            let p = Profile::new(coil(120)?)?;
            Ok(Box::new(move || {
                extrude(&p, 5.0, Tolerance::STANDARD)?;
                Ok(())
            }))
        },
    },
    Task {
        name: "check a plate with holes",
        start: || {
            let (outline, holes) = plate()?;
            Ok(Box::new(move || {
                Profile::with_holes(outline.clone(), holes.clone())?;
                Ok(())
            }))
        },
    },
    Task {
        name: "extrude a plate with holes",
        start: || {
            let (outline, holes) = plate()?;
            let p = Profile::with_holes(outline, holes)?;
            Ok(Box::new(move || {
                extrude(&p, 5.0, Tolerance::STANDARD)?;
                Ok(())
            }))
        },
    },
    Task {
        name: "loft a twisted column",
        start: || {
            let profile = Profile::new(Loop::ellipse(20.0, 15.0)?)?;
            let section = |i: i32| {
                let turn = Affine::turn_z(f64::from(i) * 2.0);
                Section {
                    profile: profile.clone(),
                    place: turn.then(Affine::shift(v3(0.0, 0.0, f64::from(i)))),
                }
            };
            let sections: Vec<Section> = (0..400).map(section).collect();
            let fine = Tolerance::new(0.01, 0.8)?;
            Ok(Box::new(move || {
                loft(&sections, fine)?;
                Ok(())
            }))
        },
    },
    Task {
        name: "revolve a wheel",
        start: || {
            let wheel = Loop::polygon(&zigzag(600, 1.02))?;
            let p = Profile::new(wheel.moved(Affine2::shift(150.0, 0.0))?)?;
            let fine = Tolerance::new(0.001, 0.2)?;
            Ok(Box::new(move || {
                revolve(&p, 360.0, fine)?;
                Ok(())
            }))
        },
    },
    Task {
        name: "make a ball",
        start: || {
            Ok(Box::new(|| {
                large_ball(2_000_000.0)?;
                Ok(())
            }))
        },
    },
    Task {
        name: "join two balls",
        start: || {
            let a = large_ball(1_000_000.0)?;
            let b = a.moved(Affine::shift(v3(13.0, 7.0, 5.0)))?;
            Ok(Box::new(move || {
                a.union(&b)?;
                Ok(())
            }))
        },
    },
    // the cut goes through nearly every facet, so there is much to clean
    Task {
        name: "cut a ball from itself, a little aside",
        start: || {
            let a = large_ball(100_000.0)?;
            let b = a.moved(Affine::shift(v3(0.03, 0.02, 0.01)))?;
            Ok(Box::new(move || {
                a.cut(&b)?;
                Ok(())
            }))
        },
    },
    Task {
        name: "cut a lattice from itself, a little aside",
        start: || {
            let a = large_lattice(1_000_000.0)?;
            let b = a.moved(Affine::shift(v3(0.1, 0.17, 0.23)))?;
            Ok(Box::new(move || {
                a.cut(&b)?;
                Ok(())
            }))
        },
    },
    Task {
        name: "drill a lattice",
        start: || {
            let a = lattice()?;
            let options = RoundOptions {
                at: v3(0.0, 0.0, 10.0),
                ..RoundOptions::default()
            };
            let pit = cylinder(2.0, 30.0, options)?;
            Ok(Box::new(move || {
                a.cut(&pit)?;
                Ok(())
            }))
        },
    },
    Task {
        name: "join rods at once",
        start: || {
            let rod = |i: i32| {
                let at = v3(f64::from(i % 40) * 1.5, f64::from(i / 40) * 1.5, 0.0);
                let options = RoundOptions {
                    at,
                    ..RoundOptions::default()
                };
                cylinder(1.0, 10.0, options)
            };
            let rods: Vec<Solid> = (0..1500).map(rod).collect::<Result<_, _>>()?;
            Ok(Box::new(move || {
                Solid::join_all(&rods.iter().collect::<Vec<_>>())?;
                Ok(())
            }))
        },
    },
    Task {
        name: "turn a lattice",
        start: || {
            let s = lattice()?;
            Ok(Box::new(move || {
                s.moved(Affine::turn_x(33.0))?;
                Ok(())
            }))
        },
    },
    Task {
        name: "close a mesh",
        start: || {
            let mesh = lattice()?.to_mesh();
            Ok(Box::new(move || {
                mesh.clone().to_solid()?;
                Ok(())
            }))
        },
    },
    Task {
        name: "section a lattice",
        start: || {
            let s = lattice()?;
            let on = Plane::named(PlaneName::Xy, 1.3)?;
            Ok(Box::new(move || {
                s.section(on)?;
                Ok(())
            }))
        },
    },
    Task {
        name: "measure a gap",
        start: || {
            let a = lattice()?;
            let b = large_ball(1_000_000.0)?.moved(Affine::shift(v3(150.0, 0.0, 0.0)))?;
            Ok(Box::new(move || {
                a.gap_to(&b)?;
                Ok(())
            }))
        },
    },
    Task {
        name: "part a lattice into bodies",
        start: || {
            let s = lattice()?;
            Ok(Box::new(move || {
                s.bodies()?;
                Ok(())
            }))
        },
    },
    Task {
        name: "look for crossings in a lattice",
        start: || {
            let s = lattice()?;
            Ok(Box::new(move || {
                s.self_crossing()?;
                Ok(())
            }))
        },
    },
    Task {
        name: "find the faces of a plate",
        start: || {
            let (outline, holes) = plate()?;
            let p = Profile::with_holes(outline, holes)?;
            let s = extrude(&p, 5.0, Tolerance::STANDARD)?;
            Ok(Box::new(move || {
                s.topology()?;
                Ok(())
            }))
        },
    },
    Task {
        name: "part a plate of pins into bodies",
        start: || {
            let s = squares(5000)?.on(Plane::named(PlaneName::Xy, 0.0)?);
            let s = s.extrude(5.0, Tolerance::STANDARD)?;
            Ok(Box::new(move || {
                s.bodies()?;
                Ok(())
            }))
        },
    },
    Task {
        name: "find the thinnest wall of a lattice",
        start: || {
            let s = lattice()?;
            Ok(Box::new(move || {
                s.thinnest_wall(Taper::STANDARD)?;
                Ok(())
            }))
        },
    },
    Task {
        name: "find the narrowest gap of a ball",
        start: || {
            let s = large_ball(1_000_000.0)?;
            Ok(Box::new(move || {
                s.narrowest_gap(Taper::STANDARD)?;
                Ok(())
            }))
        },
    },
    Task {
        name: "raise a texture",
        start: || {
            let (s, on) = post()?;
            let row = |r: usize| (0..500).map(|c| ((r * c) % 7) as f64 / 6.0).collect();
            let map = HeightMap::new(&(0..200).map(row).collect::<Vec<Vec<f64>>>())?;
            let options = TextureOptions {
                most_triangles: 1_000_000,
                ..TextureOptions::new(TextureSpan::Around(1), 180.0)
            };
            Ok(Box::new(move || {
                s.raised_texture(&map, &on, options, Tolerance::STANDARD)?;
                Ok(())
            }))
        },
    },
    Task {
        name: "cut a grip",
        start: || {
            let (s, on) = post()?;
            Ok(Box::new(move || {
                s.gripped(&on, GripOptions::new(180.0), Tolerance::STANDARD)?;
                Ok(())
            }))
        },
    },
    Task {
        name: "stretch a plate of pins",
        start: || {
            let s = squares(5000)?.on(Plane::named(PlaneName::Xy, 0.0)?);
            let s = s.extrude(5.0, Tolerance::STANDARD)?;
            let at = Plane::named(PlaneName::Xy, 2.0)?;
            Ok(Box::new(move || {
                s.stretched(at, 5.0)?;
                Ok(())
            }))
        },
    },
    Task {
        name: "thicken a free surface",
        start: || {
            let at = |r: i32, c: i32| {
                let (x, y) = (f64::from(c), f64::from(r));
                v3(4.0 * x, 4.0 * y, 3.0 * sin(x) * sin(y))
            };
            let points: Vec<Vec<V3>> = (0..12)
                .map(|r| (0..12).map(|c| at(r, c)).collect())
                .collect();
            let fine = Tolerance::new(0.002, 20.0)?;
            Ok(Box::new(move || {
                FreeSurface::through(&points, SurfaceOptions::default())?.with_thickness(
                    0.5,
                    WallSide::Back,
                    fine,
                )?;
                Ok(())
            }))
        },
    },
    Task {
        name: "loft along guides",
        start: || {
            let plan = Free::Loft.plan(&mut Dice::new(1))?;
            let Plan::Loft(plan) = plan else {
                bail!("a loft has outlines");
            };
            let fine = Tolerance::new(0.002, 20.0)?;
            Ok(Box::new(move || {
                plan.surface()?.filled(fine)?;
                Ok(())
            }))
        },
    },
    Task {
        name: "build a body of trimmed faces",
        start: || {
            let body = Trimmed::Bumpy.body(3)?;
            let fine = Tolerance::new(0.00005, 1.0)?;
            Ok(Box::new(move || {
                body.to_solid(fine)?;
                Ok(())
            }))
        },
    },
    Task {
        name: "lay a patch over a loop",
        start: || {
            let rim: Vec<V3> = around(24, 50.0).map(|p| v3(p.x, p.y, 0.0)).collect();
            let inside = around(200, 0.9).enumerate().map(|(i, p)| {
                let p = p * (5.0 + (i * 7 % 40) as f64);
                v3(p.x, p.y, 10.0 - (p.x * p.x + p.y * p.y) / 250.0)
            });
            let options = PatchOptions {
                points: inside.collect(),
                ..PatchOptions::default()
            };
            let fine = Tolerance::new(0.0005, 5.0)?;
            let rim = Wire::ring_through(&rim)?;
            Ok(Box::new(move || {
                FreePatch::across(&rim, &options)?.with_thickness(1.0, WallSide::Back, fine)?;
                Ok(())
            }))
        },
    },
    Task {
        name: "join a frame",
        start: || {
            let at = |i: usize| v3((i % 10) as f64, (i / 10 % 10) as f64, (i / 100) as f64) * 10.0;
            let points: Vec<V3> = (0..500).map(at).collect();
            let is_bar =
                |&(i, k): &(usize, usize)| (points[i].distance_to(points[k]) - 10.0).abs() < 1.0;
            let bars: Vec<(usize, usize)> = (0..500)
                .flat_map(|i| (i + 1..500).map(move |k| (i, k)))
                .filter(is_bar)
                .collect();
            Ok(Box::new(move || {
                frame(
                    &points,
                    &bars,
                    BarRadius::Even(1.0),
                    &FrameOptions::default(),
                )?;
                Ok(())
            }))
        },
    },
    Task {
        name: "find overhangs of a lattice",
        start: || {
            let s = lattice()?;
            let angle = OverhangAngle::new(45.0)?;
            Ok(Box::new(move || {
                s.overhang_places(angle);
                Ok(())
            }))
        },
    },
    Task {
        name: "compare all ways up of a ball",
        start: || {
            let s = large_ball(200_000.0)?;
            Ok(Box::new(move || {
                s.print_directions(&DirectionRules::default())?;
                Ok(())
            }))
        },
    },
    Task {
        name: "find a better way up for a ball",
        start: || {
            let s = large_ball(200_000.0)?;
            // it holds on wherever it lies, so all ways are measured
            let rules = DirectionRules {
                least_contact: 0.0,
                least_lean: 0.0,
                ..DirectionRules::default()
            };
            Ok(Box::new(move || {
                s.better_print_direction(&rules, |_, area, _| Ok(Some(area)))?;
                Ok(())
            }))
        },
    },
    Task {
        name: "find the surfaces of a file of holes",
        start: || {
            let plate = drilled(2500)?;
            let read = Digits::Binary.of(&plate)?;
            Ok(Box::new(move || {
                read.find_surfaces(None)?;
                Ok(())
            }))
        },
    },
    Task {
        name: "find the faces of a ball from a file",
        start: || {
            let read = Digits::Binary.of(&large_ball(100_000.0)?)?;
            Ok(Box::new(move || {
                read.topology()?;
                Ok(())
            }))
        },
    },
    Task {
        name: "round the rims of many holes",
        start: || {
            let s = drilled(49)?;
            let is_rim = |p: &V3| p.z > 4.9 && p.x > -2.0 && p.x < 20.0;
            let rims: Vec<V3> = s.points().iter().copied().filter(is_rim).collect();
            let edges = s.edges_at(&rims)?;
            Ok(Box::new(move || {
                s.fillet(&edges, 0.2, Tolerance::STANDARD)?;
                Ok(())
            }))
        },
    },
    Task {
        name: "offset a plate with many holes",
        start: || {
            let s = drilled(25)?;
            Ok(Box::new(move || {
                s.offset(0.2, Tolerance::STANDARD)?;
                Ok(())
            }))
        },
    },
    Task {
        name: "hollow a plate with many holes",
        start: || {
            let s = drilled(25)?;
            Ok(Box::new(move || {
                s.any_hollow(0.4, Tolerance::STANDARD, None)?;
                Ok(())
            }))
        },
    },
    Task {
        name: "hollow a jagged pipe over a grid",
        start: || {
            let case = WallCase {
                part: jagged_pipe()?,
                open: vec![
                    Opening {
                        at: ORIGIN,
                        out: v3(0.0, 0.0, -1.0),
                    },
                    Opening {
                        at: v3(0.0, 0.0, 40.0),
                        out: v3(0.0, 0.0, 1.0),
                    },
                ],
                work: WallWork::Inside,
                wall: 4.0,
                cell: Some(0.25),
                label: "pipe".into(),
            };
            Ok(Box::new(move || {
                if case.any()?.way == WallWay::Exact {
                    bail!("made without a grid");
                }
                Ok(())
            }))
        },
    },
    Task {
        name: "take triangles from a ball",
        start: || {
            let ball = large_ball(60_000.0)?;
            Ok(Box::new(move || {
                ball.with_fewer_triangles(0.05, &FewerOptions::default())?;
                Ok(())
            }))
        },
    },
    Task {
        name: "repair a ball with a hole",
        start: || {
            let ball = large_ball(300_000.0)?;
            let places: Vec<[V3; 3]> = ball.triangles().skip(1).map(|t| ball.triangle(t)).collect();
            let open = Mesh::from_places(&places)?;
            Ok(Box::new(move || {
                open.repair(&RepairOptions::default())?;
                Ok(())
            }))
        },
    },
    Task {
        name: "put a hull around a ball",
        start: || {
            let ball = large_ball(300_000.0)?;
            Ok(Box::new(move || {
                Solid::hull_of([&ball])?;
                Ok(())
            }))
        },
    },
];

/// Lets a task run to its end once, and then asks it to stop after each of so many equal shares of
/// that time
pub fn stop_early(task: &Task, tries: u32) -> Result<Stops> {
    let work = (task.start)().wrap_err(task.name)?;
    let begun = Instant::now();
    work().wrap_err(task.name)?;
    let mut stops = Stops {
        whole: begun.elapsed(),
        latest: Duration::ZERO,
        asked: 0.0,
        met: 0,
    };
    for k in 1..=tries {
        let share = f64::from(k) / f64::from(tries + 1);
        let Some(late) = lateness(&work, stops.whole.mul_f64(share)) else {
            continue;
        };
        stops.met += 1;
        if late > stops.latest {
            stops.latest = late;
            stops.asked = share;
        }
    }
    Ok(stops)
}

/// How long the work goes on after another thread asked it to stop. None if it ended before that
fn lateness(work: &Work, after: Duration) -> Option<Duration> {
    let stop = Arc::new(AtomicBool::new(false));
    let budget = Budget {
        stop: Some(stop.clone()),
        ..Budget::default()
    };
    thread::scope(|s| {
        let asking = s.spawn(move || {
            thread::sleep(after);
            stop.store(true, Ordering::Relaxed);
            Instant::now()
        });
        // the answer is that it was stopped, or that it ended before the question
        let _ = budget.run(|| work().is_ok());
        let ended = Instant::now();
        let asked = asking.join().expect("the thread only sleeps");
        ended.checked_duration_since(asked)
    })
}
