//! Curves and surfaces of faces, each in one of the ways that programs write them

use std::f64::consts::PI;

use feruscad_kernel::trig::{atan2, cos, sin_cos};
use feruscad_kernel::{Affine, V2, V3, v2, v3};

use super::profile::{Piece, Side};
use super::records::{Link, Records, UP, Units, real, row};
use crate::dice::Dice;

/// A curve in space from one corner to another
#[derive(Clone, Copy)]
pub(super) enum Way {
    Line(V3, V3),
    /// Goes from `start` so far as `sweep` from the first axis to the second one
    Arc {
        center: V3,
        x: V3,
        y: V3,
        radius: f64,
        start: f64,
        sweep: f64,
    },
    Free([V3; 4]),
}

/// Controls of a spline with their weights
type Controls<T> = Vec<(T, f64)>;

/// An arc as a row of quadratic controls, two for each part of it and one more
fn round(start: f64, sweep: f64) -> Controls<V2> {
    let parts = (sweep.abs() / (0.6 * PI)).ceil().max(1.0);
    let half = sweep / parts / 2.0;
    let weight = cos(half);
    (0..=2 * parts as usize)
        .map(|i| {
            let (sin, cos) = sin_cos(start + half * i as f64);
            let way = v2(cos, sin);
            if i % 2 == 0 {
                (way, 1.0)
            } else {
                (way * (1.0 / weight), weight)
            }
        })
        .collect()
}

/// How often each knot counts, and the knots, for controls whose parts meet in one of them
fn knots(degree: usize, controls: usize) -> (String, String) {
    let parts = (controls - 1) / degree;
    let times = (0..=parts).map(|i| {
        if i == 0 || i == parts {
            degree + 1
        } else {
            degree
        }
    });
    (row(times), row((0..=parts).map(|i| real(i as f64))))
}

/// Writes the faces of one body
pub(super) struct Pen<'a> {
    pub(super) records: &'a mut Records,
    pub(super) dice: &'a mut Dice,
    pub(super) units: Units,
    /// Where the body is drawn
    pub(super) place: Affine,
}

impl Pen<'_> {
    pub(super) fn point(&mut self, at: V3) -> Link {
        let at = self.place.point(at);
        self.records.point(self.units, at)
    }

    fn direction(&mut self, way: V3) -> Link {
        let way = self.place.vector(way);
        self.records.direction(way)
    }

    fn frame(&mut self, at: V3, z: V3, x: V3) -> Link {
        let (at, z, x) = (
            self.place.point(at),
            self.place.vector(z),
            self.place.vector(x),
        );
        self.records.frame(self.units, at, z, x)
    }

    fn size(&self, length: f64) -> String {
        real(length / self.units.scale)
    }

    fn vector(&mut self, way: V3) -> Link {
        // the length of the direction counts for nothing, as the format makes it one
        let scale = self.dice.between(0.5, 2.0);
        let along = self.direction(way * scale);
        let length = self.size(way.len());
        self.records.add(format!("VECTOR('',{along},{length})"))
    }

    /// The record of a curve, and whether it runs the way that it should
    pub(super) fn curve(&mut self, way: Way) -> (Link, bool) {
        let (made, forward) = self.bare_curve(way);
        if self.dice.one_in(8) {
            let around = format!("SURFACE_CURVE('',{made},(),.CURVE_3D.)");
            return (self.records.add(around), forward);
        }
        (made, forward)
    }

    fn bare_curve(&mut self, way: Way) -> (Link, bool) {
        let forward = self.dice.one_in(2);
        let as_spline = self.dice.one_in(5);
        match way {
            Way::Line(from, to) if as_spline => {
                let ends = [self.point(from), self.point(to)];
                let made = self.records.add(format!("POLYLINE('',{})", row(ends)));
                (made, true)
            }
            Way::Line(from, to) => {
                let along = if forward { to - from } else { from - to };
                let foot = from + along * self.dice.between(-1.0, 1.0);
                let (foot, along) = (self.point(foot), self.vector(along));
                let made = self.records.add(format!("LINE('',{foot},{along})"));
                (made, forward)
            }
            Way::Arc {
                center,
                x,
                y,
                radius,
                start,
                sweep,
            } => {
                if as_spline {
                    let controls = round(start, sweep);
                    let place = |p: V2| center + (x * p.x + y * p.y) * radius;
                    let controls = controls.into_iter().map(|(p, w)| (place(p), w));
                    return (self.spline_curve(2, &controls.collect::<Vec<_>>()), true);
                }
                let up = x.cross(y);
                let turns_left = sweep > 0.0;
                let axis = if forward == turns_left { up } else { up * -1.0 };
                let (sin, cos) = sin_cos(self.dice.between(0.0, 2.0 * PI));
                let frame = self.frame(center, axis, x * cos + y * sin);
                let size = self.size(radius);
                let made = self.records.add(format!("CIRCLE('',{frame},{size})"));
                (made, forward)
            }
            Way::Free(controls) => {
                let controls: Controls<V3> = controls.into_iter().map(|p| (p, 1.0)).collect();
                (self.spline_curve(3, &controls), true)
            }
        }
    }

    fn spline_curve(&mut self, degree: usize, controls: &[(V3, f64)]) -> Link {
        let points: Vec<Link> = controls.iter().map(|&(p, _)| self.point(p)).collect();
        let (times, knots) = knots(degree, controls.len());
        let points = row(points);
        let form = ".UNSPECIFIED.,.F.,.F.";
        let made = if controls.iter().all(|&(_, w)| w == 1.0) {
            format!(
                "B_SPLINE_CURVE_WITH_KNOTS('',{degree},{points},{form},{times},{knots},.UNSPECIFIED.)"
            )
        } else {
            let weights = row(controls.iter().map(|&(_, w)| real(w)));
            format!(
                "(BOUNDED_CURVE()B_SPLINE_CURVE({degree},{points},{form})\
                 B_SPLINE_CURVE_WITH_KNOTS({times},{knots},.UNSPECIFIED.)CURVE()\
                 GEOMETRIC_REPRESENTATION_ITEM()RATIONAL_B_SPLINE_CURVE({weights})\
                 REPRESENTATION_ITEM(''))"
            )
        };
        self.records.add(made)
    }

    /// A plane through a point that faces `normal`, with the face within `reach` of the point. The
    /// second value says whether the record faces that way too
    pub(super) fn plane(&mut self, at: V3, normal: V3, side: V3, reach: f64) -> (Link, bool) {
        let forward = self.dice.one_in(2);
        if self.dice.one_in(6) {
            let other = normal.cross(side);
            let reach = reach * self.dice.between(1.1, 2.0);
            let corner = |a: f64, b: f64| (at + (side * a + other * b) * reach, 1.0);
            let grid = vec![
                vec![corner(-1.0, -1.0), corner(-1.0, 1.0)],
                vec![corner(1.0, -1.0), corner(1.0, 1.0)],
            ];
            return (self.spline_surface([1, 1], &grid), true);
        }
        let axis = if forward { normal } else { normal * -1.0 };
        let frame = self.frame(at, axis, side);
        (self.records.add(format!("PLANE('',{frame})")), forward)
    }

    /// Rows of controls along the first direction. It faces along the first direction cross the
    /// second one
    fn spline_surface(&mut self, [u, v]: [usize; 2], grid: &[Vec<(V3, f64)>]) -> Link {
        let mut points = Vec::new();
        for line in grid {
            let line: Vec<Link> = line.iter().map(|&(p, _)| self.point(p)).collect();
            points.push(row(line));
        }
        let points = row(points);
        let (times_u, knots_u) = knots(u, grid.len());
        let (times_v, knots_v) = knots(v, grid[0].len());
        let form = ".UNSPECIFIED.,.F.,.F.,.F.";
        let ends = format!("{times_u},{times_v},{knots_u},{knots_v},.UNSPECIFIED.");
        let made = if grid.iter().flatten().all(|&(_, w)| w == 1.0) {
            format!("B_SPLINE_SURFACE_WITH_KNOTS('',{u},{v},{points},{form},{ends})")
        } else {
            let weights = row(grid
                .iter()
                .map(|line| row(line.iter().map(|&(_, w)| real(w)))));
            format!(
                "(BOUNDED_SURFACE()B_SPLINE_SURFACE({u},{v},{points},{form})\
                 B_SPLINE_SURFACE_WITH_KNOTS({ends})GEOMETRIC_REPRESENTATION_ITEM()\
                 RATIONAL_B_SPLINE_SURFACE({weights})REPRESENTATION_ITEM('')SURFACE())"
            )
        };
        self.records.add(made)
    }

    /// What a piece leaves behind that turns around the third axis, facing to the right of the
    /// piece
    pub(super) fn turned_surface(&mut self, piece: Piece) -> (Link, bool) {
        let to_space = |p: V2| v3(p.x, 0.0, p.y);
        let touches_axis = piece.from.x == 0.0 || piece.to.x == 0.0;
        let is_free = matches!(piece.side, Side::Free { .. });
        if !touches_axis && (is_free && self.dice.one_in(2) || self.dice.one_in(6)) {
            let (degree, along) = controls_of(piece);
            let around = round(0.0, 2.0 * PI);
            let line = |&(c, w): &(V2, f64)| {
                let at = |&(p, own): &(V2, f64)| (v3(p.x * c.x, p.x * c.y, p.y), w * own);
                along.iter().map(at).collect()
            };
            let grid: Vec<Vec<_>> = around.iter().map(line).collect();
            return (self.spline_surface([2, degree], &grid), true);
        }
        // a ball would need a circle that crosses the axis
        let is_tube = matches!(piece.side, Side::Arc { center, .. } if center.x > 0.0);
        if is_free || is_tube && self.dice.one_in(6) {
            let (curve, forward) = self.curve(space_of(piece, to_space, v3(1.0, 0.0, 0.0), UP));
            let is_up = self.dice.one_in(2);
            let foot = v3(0.0, 0.0, self.dice.between(-5.0, 5.0));
            let foot = self.point(foot);
            let up = self.direction(if is_up { UP } else { UP * -1.0 });
            let axis = self.records.add(format!("AXIS1_PLACEMENT('',{foot},{up})"));
            let made = format!("SURFACE_OF_REVOLUTION('',{curve},{axis})");
            return (self.records.add(made), forward == is_up);
        }
        let rise = piece.to - piece.from;
        let mut axis = if self.dice.one_in(2) { UP } else { UP * -1.0 };
        let (sin, cos) = sin_cos(self.dice.between(0.0, 2.0 * PI));
        let side = v3(cos, sin, 0.0);
        match piece.side {
            Side::Line if rise.y == 0.0 => {
                let normal = UP * -rise.x.signum();
                let reach = piece.from.x.max(piece.to.x);
                self.plane(v3(0.0, 0.0, piece.from.y), normal, side, reach)
            }
            Side::Line if rise.x == 0.0 => {
                let foot = UP * self.dice_height();
                let frame = self.frame(foot, axis, side);
                let size = self.size(piece.from.x);
                let made = format!("CYLINDRICAL_SURFACE('',{frame},{size})");
                (self.records.add(made), rise.y > 0.0)
            }
            Side::Line => {
                let slope = rise.x / rise.y;
                let opens = if slope > 0.0 { UP } else { UP * -1.0 };
                let t = self.dice.between(0.0, 1.0);
                let at = piece.from + rise * t;
                let radius = if touches_axis && self.dice.one_in(2) {
                    0.0
                } else {
                    at.x
                };
                let height = if radius == 0.0 {
                    if piece.from.x == 0.0 {
                        piece.from.y
                    } else {
                        piece.to.y
                    }
                } else {
                    at.y
                };
                let angle = atan2(rise.x.abs(), rise.y.abs());
                let frame = self.frame(v3(0.0, 0.0, height), opens, side);
                let size = self.size(radius);
                let made = format!("CONICAL_SURFACE('',{frame},{size},{})", real(angle));
                (self.records.add(made), rise.y > 0.0)
            }
            Side::Arc { center, is_left } => {
                let tube = self.size(piece.from.distance_to(center));
                if center.x == 0.0 {
                    // a ball has no axis of its own
                    axis = v3(cos * 0.6, sin * 0.6, 0.8);
                    let side = v3(-sin, cos, 0.0);
                    let frame = self.frame(v3(0.0, 0.0, center.y), axis, side);
                    let made = format!("SPHERICAL_SURFACE('',{frame},{tube})");
                    return (self.records.add(made), is_left);
                }
                let frame = self.frame(v3(0.0, 0.0, center.y), axis, side);
                let ring = self.size(center.x);
                let made = format!("TOROIDAL_SURFACE('',{frame},{ring},{tube})");
                (self.records.add(made), is_left)
            }
            Side::Free { .. } => unreachable!("a free piece is written above"),
        }
    }

    fn dice_height(&mut self) -> f64 {
        self.dice.between(-50.0, 50.0)
    }

    /// What a piece leaves behind that goes up by `height`, facing to the right of the piece
    pub(super) fn pulled_surface(&mut self, piece: Piece, height: f64) -> (Link, bool) {
        let to_space = |p: V2| v3(p.x, p.y, 0.0);
        let way = piece.to - piece.from;
        let is_free = matches!(piece.side, Side::Free { .. });
        if is_free && self.dice.one_in(2) || self.dice.one_in(6) {
            let (degree, along) = controls_of(piece);
            let line = |&(p, w): &(V2, f64)| {
                let foot = to_space(p);
                vec![(foot, w), (foot + UP * height, w)]
            };
            let grid: Vec<Vec<_>> = along.iter().map(line).collect();
            return (self.spline_surface([degree, 1], &grid), true);
        }
        if is_free || matches!(piece.side, Side::Arc { .. }) && self.dice.one_in(6) {
            let across = [v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0)];
            let (curve, forward) = self.curve(space_of(piece, to_space, across[0], across[1]));
            let is_up = self.dice.one_in(2);
            let length = height * self.dice.between(0.2, 3.0) * if is_up { 1.0 } else { -1.0 };
            let along = self.vector(UP * length);
            let made = format!("SURFACE_OF_LINEAR_EXTRUSION('',{curve},{along})");
            return (self.records.add(made), forward == is_up);
        }
        match piece.side {
            Side::Arc { center, is_left } => {
                let axis = if self.dice.one_in(2) { UP } else { UP * -1.0 };
                let foot = to_space(center) + UP * self.dice_height();
                let frame = self.frame(foot, axis, v3(1.0, 0.0, 0.0));
                let size = self.size(piece.from.distance_to(center));
                let made = format!("CYLINDRICAL_SURFACE('',{frame},{size})");
                (self.records.add(made), is_left)
            }
            _ => {
                let normal = to_space(way.left() * (-1.0 / way.len()));
                let middle = to_space((piece.from + piece.to) * 0.5) + UP * (height / 2.0);
                self.plane(middle, normal, UP, way.len().max(height))
            }
        }
    }
}

/// A piece as a curve in space, whose axes there are `x` and `y`
pub(super) fn space_of(piece: Piece, to_space: impl Fn(V2) -> V3, x: V3, y: V3) -> Way {
    let (from, to) = (to_space(piece.from), to_space(piece.to));
    match piece.side {
        Side::Line => Way::Line(from, to),
        Side::Free { a, b } => Way::Free([from, to_space(a), to_space(b), to]),
        Side::Arc { center, is_left } => {
            let (start, sweep) = piece.span(center, is_left);
            Way::Arc {
                center: to_space(center),
                x,
                y,
                radius: piece.from.distance_to(center),
                start,
                sweep,
            }
        }
    }
}

/// The degree and the controls of a piece
fn controls_of(piece: Piece) -> (usize, Controls<V2>) {
    let ends = |all: &[V2]| all.iter().map(|&p| (p, 1.0)).collect();
    match piece.side {
        Side::Line => (1, ends(&[piece.from, piece.to])),
        Side::Free { a, b } => (3, ends(&[piece.from, a, b, piece.to])),
        Side::Arc { center, is_left } => {
            let (start, sweep) = piece.span(center, is_left);
            let radius = piece.from.distance_to(center);
            let all = round(start, sweep).into_iter();
            (2, all.map(|(p, w)| (center + p * radius, w)).collect())
        }
    }
}
