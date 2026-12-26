//! Path data, and the pen that all shapes are drawn with

use std::f64::consts::TAU;

use feruscad_kernel::{
    Affine2, Chain, ChainPen, ShapeError, V2,
    trig::{atan2, sin_cos_degrees},
    v2,
};

use super::scan::Scan;
use crate::error::ImportErrorKind::{self, BadSyntax};
use crate::outline::check_curves;
use crate::unit::check_scale;

/// The shape of the last curve, which `S` and `T` continue
#[derive(Clone, Copy, Debug)]
enum Bend {
    None,
    /// With its second control point
    Cubic(V2),
    /// With its control point
    Quadratic(V2),
}

/// An arc as a path says it
#[derive(Clone, Copy, Debug)]
pub(super) struct EndArc {
    pub(super) radii: V2,
    /// How far the axes of the ellipse are turned, in degrees
    pub(super) turned: f64,
    /// Whether it takes the long way
    pub(super) is_large: bool,
    /// Whether its angle grows
    pub(super) is_positive: bool,
    pub(super) to: V2,
}

/// The chains of one shape while they are drawn
pub(super) struct Pen {
    place: Affine2,
    open: Option<ChainPen>,
    at: V2,
    start: V2,
    chains: Vec<Chain>,
    /// The curves of all finished chains, and of the shapes before this one
    curves: usize,
}

impl Pen {
    pub(super) fn new(place: Affine2, curves: usize) -> Self {
        Self {
            place,
            open: None,
            at: v2(0.0, 0.0),
            start: v2(0.0, 0.0),
            chains: Vec::new(),
            curves,
        }
    }

    /// What was drawn, and the number of all curves so far
    pub(super) fn into_chains(self) -> (Vec<Chain>, usize) {
        (self.chains, self.curves)
    }

    pub(super) fn move_to(&mut self, to: V2) -> Result<(), ImportErrorKind> {
        self.end(false)?;
        (self.at, self.start) = (to, to);
        Ok(())
    }

    /// Ends the open chain, if there is one
    pub(super) fn end(&mut self, is_closed: bool) -> Result<(), ImportErrorKind> {
        if let Some(pen) = self.open.take() {
            self.curves += pen.curve_count();
            self.chains.extend(pen.finish(is_closed)?);
        }
        if is_closed {
            self.at = self.start;
        }
        Ok(())
    }

    /// Goes on with the open chain, or with a new one at the current point
    pub(super) fn draw(
        &mut self,
        curve: impl FnOnce(&mut ChainPen) -> Result<(), ShapeError>,
    ) -> Result<(), ImportErrorKind> {
        let mut pen = match self.open.take() {
            Some(pen) => pen,
            None => {
                check_scale(&[self.place.x.len(), self.place.y.len()])?;
                ChainPen::new(self.place, self.at)?
            }
        };
        curve(&mut pen)?;
        check_curves(self.curves + pen.curve_count())?;
        self.at = pen.at();
        self.open = Some(pen);
        Ok(())
    }

    pub(super) fn line_to(&mut self, to: V2) -> Result<(), ImportErrorKind> {
        self.draw(|pen| pen.line_to(to))
    }

    /// An arc by the steps in appendix B.2.4 of SVG 2, or a line when a radius is zero
    ///
    /// Radii that are too short for the distance grow. An arc without distance is left out
    pub(super) fn arc_to(&mut self, arc: EndArc) -> Result<(), ImportErrorKind> {
        let (from, to) = (self.at, arc.to);
        let d = (from - to) * 0.5;
        if d.len() == 0.0 {
            return Ok(());
        }
        let (mut a, mut b) = (arc.radii.x.abs(), arc.radii.y.abs());
        if a == 0.0 || b == 0.0 {
            return self.line_to(to);
        }
        let (sine, cosine) = sin_cos_degrees(arc.turned);
        let (x, y) = (v2(cosine, sine), v2(-sine, cosine));
        // half the way from end to start in units of the radii, where the ellipse is a circle
        let mut h = v2(d.dot(x) / a, d.dot(y) / b);
        let grow = h.len();
        if grow > 1.0 {
            a *= grow;
            b *= grow;
            h = h * (1.0 / grow);
        }
        let off = (1.0 - h.dot(h)).max(0.0).sqrt() / h.len();
        let side = v2(h.y * off, -h.x * off);
        let c = if arc.is_large == arc.is_positive {
            side * -1.0
        } else {
            side
        };
        let (u, v) = (x * a, y * b);
        let center = (from + to) * 0.5 + u * c.x + v * c.y;
        let (first, last) = (h - c, h * -1.0 - c);
        let start = atan2(first.y, first.x);
        let turn = atan2(first.cross(last), first.dot(last));
        let sweep = if arc.is_positive && turn < 0.0 {
            turn + TAU
        } else if !arc.is_positive && turn > 0.0 {
            turn - TAU
        } else {
            turn
        };
        self.draw(|pen| pen.arc_to(to, center, [u, v], start, sweep))
    }

    /// Draws path data: every command of SVG, with places from the origin or from the last point
    pub(super) fn path(&mut self, text: &str) -> Result<(), ImportErrorKind> {
        let mut w = Scan::new(text);
        let mut bend = Bend::None;
        let mut is_first = true;
        while w.has_more() {
            let letter = w.take(|b| b.is_ascii_alphabetic()).ok_or(BadSyntax)?;
            let is_relative = letter.is_ascii_lowercase();
            let command = letter.to_ascii_uppercase();
            if is_first && command != b'M' {
                return Err(BadSyntax);
            }
            is_first = false;
            if command == b'Z' {
                self.end(true)?;
                bend = Bend::None;
                continue;
            }
            // a command repeats as long as numbers follow it
            let mut is_again = false;
            loop {
                let base = if is_relative { self.at } else { v2(0.0, 0.0) };
                bend = if is_again && command == b'M' {
                    // more points after a move are lines
                    self.line_to(base + w.point()?)?;
                    Bend::None
                } else {
                    self.command(command, base, bend, &mut w)?
                };
                is_again = true;
                if !w.has_number() {
                    break;
                }
            }
        }
        self.end(false)
    }

    /// Draws one command with its numbers, and tells how its curve ends
    fn command(
        &mut self,
        command: u8,
        base: V2,
        bend: Bend,
        w: &mut Scan<'_>,
    ) -> Result<Bend, ImportErrorKind> {
        let at = self.at;
        match command {
            b'M' => self.move_to(base + w.point()?)?,
            b'L' => self.line_to(base + w.point()?)?,
            b'H' => self.line_to(v2(base.x + w.number()?, at.y))?,
            b'V' => self.line_to(v2(at.x, base.y + w.number()?))?,
            b'C' | b'S' => {
                let a = match (command, bend) {
                    (b'C', _) => base + w.point()?,
                    (_, Bend::Cubic(b)) => at * 2.0 - b,
                    _ => at,
                };
                let (b, to) = (base + w.point()?, base + w.point()?);
                self.draw(|pen| pen.cubic_to(a, b, to))?;
                return Ok(Bend::Cubic(b));
            }
            b'Q' | b'T' => {
                let a = match (command, bend) {
                    (b'Q', _) => base + w.point()?,
                    (_, Bend::Quadratic(a)) => at * 2.0 - a,
                    _ => at,
                };
                let to = base + w.point()?;
                self.draw(|pen| pen.quadratic_to(a, to))?;
                return Ok(Bend::Quadratic(a));
            }
            b'A' => {
                let arc = EndArc {
                    radii: w.point()?,
                    turned: w.number()?,
                    is_large: w.flag()?,
                    is_positive: w.flag()?,
                    to: base + w.point()?,
                };
                self.arc_to(arc)?;
            }
            _ => return Err(BadSyntax),
        }
        Ok(Bend::None)
    }
}
