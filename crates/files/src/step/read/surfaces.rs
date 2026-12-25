//! The surfaces of faces

use feruscad_kernel::ShapeErrorKind::Mismatch;
use feruscad_kernel::trig::sin_cos_degrees;
use feruscad_kernel::{
    Axis, Direction, EdgeCurve, REACH, Surface, SurfaceSpline, SweptSpline, TrimmedFace,
    TrimmedSurface, V3, v3,
};

use super::book::{Id, Record};
use super::drawing::{Drawing, Unread};
use crate::error::{
    ImportError,
    ImportErrorKind::{BadNumber, BadSyntax, Shape},
};

/// Below this many degrees a cone is no cone
const LEAST_DEGREES: f64 = 1e-9;

/// How a curve leaves a surface behind
#[derive(Clone, Copy)]
enum Sweep {
    Turned,
    Extruded,
}

/// A face that has no outlines yet
fn bare(surface: TrimmedSurface) -> TrimmedFace {
    TrimmedFace {
        surface,
        outlines: Vec::new(),
        is_open_side: false,
    }
}

impl Drawing<'_> {
    /// A surface with the material behind it if `outward`, or in front of it, as a face that has no
    /// outlines yet
    ///
    /// The `bounds` of the face are only needed for a surface without ends
    pub(super) fn surface(
        &mut self,
        id: Id,
        outward: bool,
        bounds: &[Id],
    ) -> Result<TrimmedFace, Unread> {
        let words = self.book.records(id)?;
        if let [r] = &words[..] {
            match r.word() {
                "SURFACE_OF_REVOLUTION" => return self.swept(r, Sweep::Turned, outward, bounds),
                "SURFACE_OF_LINEAR_EXTRUSION" => {
                    return self.swept(r, Sweep::Extruded, outward, bounds);
                }
                "PLANE"
                | "CYLINDRICAL_SURFACE"
                | "CONICAL_SURFACE"
                | "SPHERICAL_SURFACE"
                | "TOROIDAL_SURFACE" => {
                    let surface = self.plain(r, outward)?;
                    return Ok(bare(TrimmedSurface::Plain(surface)));
                }
                _ => {}
            }
        }
        Ok(bare(self.spline_surface(&words)?.simplest(outward)))
    }

    fn plain(&self, r: &Record<'_>, outward: bool) -> Result<Surface, ImportError> {
        let f = self.frame_of(r)?;
        let z = Direction::new(f.z).map_err(|e| r.fault(Shape(e)))?;
        let axis = Axis {
            through: f.at,
            direction: z,
        };
        let hollow = !outward;
        Ok(match r.word() {
            "PLANE" => Surface::Flat {
                through: f.at,
                outward: if outward { z } else { z.reversed() },
            },
            "CYLINDRICAL_SURFACE" => Surface::Cylinder {
                axis,
                radius: self.size(r, 2)?,
                hollow,
            },
            "SPHERICAL_SURFACE" => Surface::Sphere {
                center: f.at,
                radius: self.size(r, 2)?,
                hollow,
            },
            "TOROIDAL_SURFACE" => Surface::Torus {
                axis,
                ring_radius: self.size(r, 2)?,
                tube_radius: self.size(r, 3)?,
                hollow,
            },
            _ => {
                let radius = r.real(2)? * self.units.scale;
                let degrees = r.real(3)? * self.units.angle;
                let is_cone = degrees.abs() > LEAST_DEGREES && degrees.abs() < 90.0;
                // it may start at its tip, where a cylinder needs a size
                if !(0.0..=REACH).contains(&radius) || !is_cone {
                    return Err(r.fault(BadNumber));
                }
                let (sin, cos) = sin_cos_degrees(degrees);
                // with an angle below zero it gets narrower along its axis, so it opens the other
                // way
                let direction = if degrees > 0.0 { z } else { z.reversed() };
                Surface::Cone {
                    axis: Axis {
                        through: f.at - f.z * (radius * cos / sin),
                        direction,
                    },
                    degrees: degrees.abs(),
                    hollow,
                }
            }
        })
    }

    /// A surface that a curve leaves behind
    fn swept(
        &mut self,
        r: &Record<'_>,
        sweep: Sweep,
        outward: bool,
        bounds: &[Id],
    ) -> Result<TrimmedFace, Unread> {
        // how much of it the face takes
        let reach = self.reach(bounds)?;
        let how = match sweep {
            Sweep::Turned => "turned",
            Sweep::Extruded => "extruded",
        };
        let strange = |kind: &str| Unread::Strange(format!("{how} {kind}").into());
        let refused = |e| Unread::Damaged(r.fault(Shape(e)));
        let before = self.work;
        let curve = r.id(1)?;
        let profile = match self.curve(curve) {
            Err(Unread::Strange(kind)) => return Err(strange(&kind)),
            other => other?,
        };
        match profile {
            EdgeCurve::Line => return Err(strange("line")),
            EdgeCurve::Hyperbola { .. } => return Err(strange("hyperbola")),
            EdgeCurve::Parabola { .. } => return Err(strange("parabola")),
            EdgeCurve::Ellipse { .. } | EdgeCurve::Spline(_) => {}
        }
        // a whole turn has nine times the controls of its curve
        self.count_work(r, 5 * (self.work - before))?;
        match sweep {
            Sweep::Extruded => {
                let (along, length) = self.book.vector(r.id(2)?)?;
                // the edges tell how far it goes, but nothing is pulled by zero
                if length == 0.0 {
                    return Err(self.book.fault(r.id(2)?, BadNumber).into());
                }
                let way = Direction::new(along).map_err(refused)?;
                let made = SurfaceSpline::pulled(&profile, way, &reach).map_err(refused)?;
                Ok(bare(made.simplest(outward)))
            }
            Sweep::Turned => {
                let axis = self.axis(r.id(2)?)?;
                let ends = self.cut_ends(curve, &profile)?;
                let SweptSpline {
                    spline,
                    is_open_side,
                } = SurfaceSpline::turned(&profile, axis, &reach, ends).map_err(|e| {
                    // the curve is there twice around the axis, and the file does not say which
                    // part of it counts
                    if e.kind == Mismatch {
                        strange("curve that crosses its axis")
                    } else {
                        refused(e)
                    }
                })?;
                Ok(TrimmedFace {
                    is_open_side,
                    ..bare(spline.simplest(outward))
                })
            }
        }
    }

    fn axis(&self, id: Id) -> Result<Axis, ImportError> {
        let r = self.book.record(id)?;
        if r.word() != "AXIS1_PLACEMENT" {
            return Err(r.fault(BadSyntax));
        }
        const UP: V3 = v3(0.0, 0.0, 1.0);
        let direction = Direction::new(self.book.way(&r, 2, UP)?);
        Ok(Axis {
            through: self.book.point(r.id(1)?, self.units.scale)?,
            direction: direction.map_err(|e| r.fault(Shape(e)))?,
        })
    }
}
