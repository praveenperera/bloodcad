//! Everything that a convex tool covers while it moves through a solid

use crate::affine::Affine;
use crate::budget::{check_budget, step};
use crate::error::ShapeErrorKind::TooFine;
use crate::hull::HullError;
use crate::ids::{Side, Table, Triangle};
use crate::solid::Solid;
use crate::tolerance::MOST_TRIANGLES;
use crate::trig::atan2;
use crate::vector::V3;

/// The most pieces of a surface that take a hull each
const MOST_PIECES: usize = 20_000;

/// How far the corners of a flat face may lie off its plane, in mm
const FLAT_ENOUGH: f64 = 1e-4;

/// A bit more than a full turn, in radians
const ONCE_AROUND: f64 = 6.5;

impl Solid {
    /// Whether the solid has no dents
    ///
    /// A dent counts only where it takes something away, so rounding makes none
    pub fn is_convex(&self) -> bool {
        Self::hull_of([self])
            .is_ok_and(|h| h.volume() - self.volume() <= 1e-6 * self.area() + 1e-9 * self.volume())
    }

    /// Everything that the tool covers while its origin moves through the solid
    ///
    /// A ball rounds every outer edge, and a box grows the solid along the axes. The solid may have
    /// any shape, although one with dents takes a hull for each flat piece of its surface. Fails
    /// with [`NotConvex`](HullError::NotConvex) for a tool with dents, and with `TooFine` for more
    /// than 20,000 such pieces
    pub fn minkowski(&self, tool: &Self) -> Result<Self, HullError> {
        if !tool.is_convex() {
            return Err(HullError::NotConvex);
        }
        let swept = |corners: &[V3]| {
            let sums = |&p: &V3| tool.points().iter().map(move |&q| p + q);
            Self::hull_of_points(&corners.iter().flat_map(sums).collect::<Vec<V3>>())
        };
        if self.is_convex() {
            if self.points().len() * tool.points().len() > MOST_TRIANGLES {
                return Err(HullError::Shape(TooFine.into()));
            }
            let corners: Vec<V3> = self.points().iter().copied().collect();
            return swept(&corners);
        }
        // the tool sweeps the inside of the solid with one of its points, and the surface with all
        // of it
        let mut parts = vec![self.moved(Affine::shift(tool.centroid()))?];
        for piece in self.flat_pieces()? {
            check_budget()?;
            parts.push(swept(&piece)?);
        }
        let parts: Vec<&Self> = parts.iter().collect();
        Ok(Self::join_all(&parts)?)
    }

    /// The surface as convex flat pieces: whole faces where they are convex, triangles elsewhere
    fn flat_pieces(&self) -> Result<Vec<Vec<V3>>, HullError> {
        let mut seen = Table::filled(self.triangle_count(), false);
        let mut marked = seen.clone();
        let mut out = Vec::new();
        for t in self.triangles() {
            step(1)?;
            if seen[t] {
                continue;
            }
            let face = self.flat_face_at(t, &mut seen);
            for &k in &face {
                marked[k] = true;
            }
            // the hull of a ring depends in its last bits on where the ring starts
            let mut sides: Vec<Side> = face.iter().flat_map(|k| k.sides()).collect();
            sides.sort_unstable();
            let rims = self.rims(&marked, sides);
            for &k in &face {
                marked[k] = false;
            }
            match rims.as_slice() {
                [ring] if is_convex_ring(ring, self.normal(t).unit()) => out.push(ring.clone()),
                _ => out.extend(face.iter().map(|&k| self.triangle(k).to_vec())),
            }
            if out.len() > MOST_PIECES {
                return Err(HullError::Shape(TooFine.into()));
            }
        }
        Ok(out)
    }

    /// The connected triangles in the plane of a triangle, which are `seen` from then on
    fn flat_face_at(&self, first: Triangle, seen: &mut Table<Triangle, bool>) -> Vec<Triangle> {
        let normal = self.normal(first).unit();
        let from = self.triangle(first)[0];
        let mut face = vec![first];
        seen[first] = true;
        let mut at = 0;
        while let Some(&k) = face.get(at) {
            at += 1;
            for h in k.sides() {
                let across = self.pair()[h];
                let o = across.triangle();
                let tip = self.corner(across.before());
                let is_flush = self.normal(o).unit().dot(normal) >= 1.0 - 1e-6
                    && (tip - from).dot(normal).abs() <= FLAT_ENOUGH;
                if is_flush && !seen[o] {
                    seen[o] = true;
                    face.push(o);
                }
            }
        }
        face
    }
}

/// Whether an outline around a face with this normal goes around once and only turns to the left
fn is_convex_ring(ring: &[V3], normal: V3) -> bool {
    let n = ring.len();
    let mut turn = 0.0;
    for i in 0..n {
        let (from, at, to) = (ring[i], ring[(i + 1) % n], ring[(i + 2) % n]);
        let (a, b) = (at - from, to - at);
        let side = a.cross(b).dot(normal);
        if side < -1e-9 * a.len() * b.len() {
            return false;
        }
        turn += atan2(side, a.dot(b));
    }
    // a ring that winds more than once turns more than once
    turn < ONCE_AROUND
}
