//! Sweeps, lofts, threads, springs, punches and laps that take long

use std::slice::from_ref;

use bloodcad_kernel::{
    Affine, Affine2, CompressionSpec, Direction, Drawing, ExtrudeOptions, FaceReach, Hand, LapGaps,
    LapSpec, LoftCourse, LoftOptions, Loop, ORIGIN, Plane, PlaneName, Profile, PunchOptions,
    RectanglePosition, RoundOptions, Section, ShapeError, SpringEnds, SpringRise, SpringShape,
    SpringWire, SweepChange, SweepFrame, SweepGuides, SweepOptions, SweepSize, SweepStop,
    SweepTwist, SweepWall, ThreadOptions, ThreadSize, Tolerance, TurnOptions, V2, Wire,
    compression_spring, cylinder, extrude, extrude_shaped, loft_shaped, sweep, sweep_between,
    threaded_rod, v3,
};
use eyre::Result;

use super::{Task, Work, drilled, plate, zigzag};
use crate::cuts::large_ball;

/// A wheel with a jagged rim, `size` times 100 mm in radius
fn wheel(count: usize, size: f64) -> Result<Profile, ShapeError> {
    let rim: Vec<V2> = zigzag(count, 1.03).iter().map(|&p| p * size).collect();
    Profile::new(Loop::polygon(&rim)?)
}

/// A screw line that climbs by 20 mm per turn
fn screw_line(turns: u32, radius: f64) -> Result<Wire, ShapeError> {
    let height = 20.0 * f64::from(turns);
    Wire::helix(20.0, height, radius, Hand::Right, TurnOptions::default())
}

fn swept(turns: u32, options: SweepOptions) -> Result<Work> {
    let (wheel, path) = (wheel(100, 0.05)?, screw_line(turns, 40.0)?);
    Ok(Box::new(move || {
        sweep(&wheel, &path, &options)?;
        Ok(())
    }))
}

pub(super) const TASKS: &[Task] = &[
    Task {
        name: "sweep a wheel up a screw line",
        start: || {
            let options = SweepOptions {
                twist: SweepTwist::Total(720.0),
                size: SweepSize::To(1.5),
                ..SweepOptions::default()
            };
            swept(4, options)
        },
    },
    Task {
        name: "sweep a wall up a screw line",
        start: || {
            let options = SweepOptions {
                twist: SweepTwist::Total(720.0),
                wall: SweepWall::Inside(0.5),
                ..SweepOptions::default()
            };
            swept(6, options)
        },
    },
    Task {
        name: "sweep a wheel along a guide",
        start: || {
            // the profile stands upright with its x toward the axis, so this one is on its left
            let guides = SweepGuides {
                left: Some(screw_line(2, 60.0)?),
                ..SweepGuides::default()
            };
            let options = SweepOptions {
                size: SweepSize::Guides(guides),
                frame: SweepFrame::Upright(Direction::Z),
                ..SweepOptions::default()
            };
            swept(2, options)
        },
    },
    Task {
        name: "sweep between wheels",
        start: || {
            let path = screw_line(8, 40.0)?;
            let stop = |i: usize| {
                Ok(SweepStop {
                    profile: wheel(100, if i.is_multiple_of(2) { 0.05 } else { 0.07 })?,
                    at: i as f64 / 20.0,
                })
            };
            let stops = (0..=20).map(stop).collect::<Result<Vec<_>, ShapeError>>()?;
            let change = SweepChange::Smooth { bulge: 10.0 };
            Ok(Box::new(move || {
                sweep_between(&stops, &path, change, &SweepOptions::default())?;
                Ok(())
            }))
        },
    },
    Task {
        name: "loft smoothly through wheels",
        start: || {
            let floor = |i: usize| {
                let size = if i.is_multiple_of(2) { 0.2 } else { 0.21 };
                Ok(Section::at_height(wheel(400, size)?, 2.0 * i as f64))
            };
            let floors = (0..50).map(floor).collect::<Result<Vec<_>, ShapeError>>()?;
            let options = LoftOptions {
                course: LoftCourse::Smooth { bulge: 10.0 },
                ..LoftOptions::default()
            };
            Ok(Box::new(move || {
                loft_shaped(&floors, &options)?;
                Ok(())
            }))
        },
    },
    Task {
        name: "loft a sheet of holes",
        start: || {
            let sheet = |turn: f64, height: f64| {
                let (outline, holes) = plate()?;
                let mix = |i: usize| holes[(i * 7) % holes.len()].clone();
                let holes = (0..800).map(mix).collect();
                let flat = Drawing::from(Profile::with_holes(outline, holes)?);
                let place = Plane::named(PlaneName::Xy, height)?;
                Ok::<_, ShapeError>(flat.moved(Affine2::turn(turn))?.on(place))
            };
            let (low, high) = (sheet(0.0, 0.0)?, sheet(5.0, 20.0)?);
            Ok(Box::new(move || {
                low.loft(from_ref(&high), &LoftOptions::default())?;
                Ok(())
            }))
        },
    },
    Task {
        name: "twist a wheel",
        start: || {
            let wheel = wheel(400, 0.3)?;
            let options = ExtrudeOptions {
                twist: 720.0,
                end_scale: 1.2,
                ..ExtrudeOptions::default()
            };
            Ok(Box::new(move || {
                extrude_shaped(&wheel, 100.0, &options)?;
                Ok(())
            }))
        },
    },
    Task {
        name: "cut a thread",
        start: || {
            let size = ThreadSize {
                diameter: 60.0,
                pitch: 2.0,
                length: 300.0,
                clearance: 0.3,
            };
            Ok(Box::new(move || {
                threaded_rod(size, &ThreadOptions::default())?;
                Ok(())
            }))
        },
    },
    Task {
        name: "wind a spring",
        start: || {
            let spring = compression_spring(&CompressionSpec {
                wire: SpringWire::Round(2.0),
                coil: 30.0,
                shape: SpringShape::Even,
                turns: 30.0,
                rise: SpringRise::Pitch(5.0),
                ends: SpringEnds::ClosedGround,
                hand: Hand::Right,
                tolerance: Tolerance::STANDARD,
            })?;
            Ok(Box::new(move || {
                spring.solid()?;
                Ok(())
            }))
        },
    },
    Task {
        name: "punch a leaning wheel",
        start: || {
            let outline = Loop::rectangle(300.0, 300.0, RectanglePosition::default())?;
            let s = extrude(&Profile::new(outline)?, 40.0, Tolerance::STANDARD)?;
            let hole = Drawing::from(wheel(600, 1.0)?);
            let hole = hole.on(Plane::named(PlaneName::Xy, 40.0)?);
            let options = PunchOptions {
                draft: 1.0,
                depth: Some(5.0),
                ..PunchOptions::default()
            };
            Ok(Box::new(move || {
                s.punch(&hole, &options)?;
                Ok(())
            }))
        },
    },
    Task {
        name: "move a ball through a plate of pins",
        start: || {
            let s = drilled(9)?;
            let ball = large_ball(200.0)?.moved(Affine::scale(0.01, 0.01, 0.01, ORIGIN))?;
            Ok(Box::new(move || {
                s.minkowski(&ball)?;
                Ok(())
            }))
        },
    },
    Task {
        name: "lap a round wall",
        start: || {
            let wall = cylinder(100.0, 200.0, RoundOptions::default())?.cut(
                &cylinder(94.0, 300.0, RoundOptions::default())?
                    .moved(Affine::shift(v3(0.0, 0.0, -50.0)))?,
            )?;
            Ok(Box::new(move || {
                let faces = wall.faces_at(&[v3(94.0, 0.0, 100.0)], FaceReach::Smooth)?;
                let at = |z| Plane::named(PlaneName::Xy, z);
                wall.split_lap(&LapSpec {
                    at: at(80.0)?,
                    end: at(95.0)?,
                    faces: &faces,
                    thickness: 2.5,
                    gaps: LapGaps::STANDARD,
                    tolerance: Tolerance::new(0.0005, 1.0)?,
                })?;
                Ok(())
            }))
        },
    },
];
