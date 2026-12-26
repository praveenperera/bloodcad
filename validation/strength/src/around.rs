//! Planes through the stress around each place
//!
//! A solver that evens out the tip of a corner says how it does that, and this counts the same thing with its own code
//! on its own mesh. So it judges the sums of such a solver, and never whether evening out is right

use crate::case::{Case, Inside};
use crate::field::Field;
use crate::mesh::Mesh;
use crate::point::{Point, bounds, point};
use crate::tensor::Tensor;

/// The most cubes that a part is cut into for this
const MOST_CUBES: f64 = 3_000_000.0;
/// The most cubes that all balls together may look at. A thin wall in a thick part would take minutes for each mesh
const MOST_LOOKS: f64 = 1.5e9;
/// How far the plane reaches around a place, in mm, and how many times the thickness of a thin wall
pub const FIT: f64 = 2.0;
const FIT_OF_WALL: f64 = 1.15;

/// The largest stress that planes of least squares have at their own places, over the stiffness, by `Tensor::whole`
/// and by `Felt::between`
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fitted {
    /// Whether near places count more, down to nothing at the end of its reach
    pub is_near: bool,
    /// By the largest of von Mises, pull and push
    pub whole: f64,
    /// By what takes layers apart
    pub between: f64,
}

/// The stress in small cubes
struct Cubes {
    size: f64,
    from: Point,
    wide: [usize; 3],
    stress: Vec<Option<Tensor>>,
}

/// A cube and the way to it from the place that is looked at
type Near = (Tensor, Point);

impl Field {
    /// Both ways to count, since nobody can blame a solver for the difference between them. Empty for a part with a
    /// core, since a plane through skin and core belongs to neither, and for one too large or too thin to be cut finely
    /// enough
    pub fn fits(&self, mesh: &Mesh, case: &Case, thinnest: f64) -> Vec<Fitted> {
        if matches!(case.inside, Inside::Core { .. }) {
            return vec![];
        }
        let least = FIT.min(FIT_OF_WALL * thinnest);
        // cubes narrower than a slot never join its two sides
        let cubes = self.cubes(mesh, case, least / 8.0);
        // by the shape alone, so that all meshes of a part get the same answer
        let filled = cubes.stress.iter().flatten().count() as f64;
        let looks = filled / 27.0 * (2.0 * FIT / cubes.size).powi(3);
        if looks > MOST_LOOKS {
            return vec![];
        }
        if least < 3.9 * cubes.size {
            return vec![];
        }
        let mut out = [false, true].map(|is_near| Fitted {
            is_near,
            whole: 0.0,
            between: 0.0,
        });
        for at in self.places(mesh, &cubes) {
            let all = cubes.ball(at, FIT);
            let reach = FIT.min(FIT_OF_WALL * thickness(&all));
            let ball: Vec<Near> = all
                .into_iter()
                .filter(|one| one.1.dot(one.1) <= reach * reach)
                .collect();
            for own in &mut out {
                let fade = if own.is_near { reach } else { f64::INFINITY };
                if let Some(stress) = plane(&ball, fade) {
                    let e = case.stuff.stiffness;
                    own.whole = own.whole.max(stress.whole() / e);
                    own.between = own.between.max(stress.felt(case.up).between() / e);
                }
            }
        }
        out.into()
    }

    /// The largest mean stress of a ball around any place, over the stiffness. A mean loses the peak of a bend, so a
    /// solver that does this is wrong. It is a mistake to be planted
    pub fn evened_out(&self, mesh: &Mesh, case: &Case, thinnest: f64, reach: f64) -> (f64, f64) {
        let cubes = self.cubes(mesh, case, reach.min(FIT_OF_WALL * thinnest) / 8.0);
        let e = case.stuff.stiffness;
        let mut out = (0.0f64, 0.0f64);
        for at in self.places(mesh, &cubes) {
            let ball = cubes.ball(at, reach);
            let share = 1.0 / ball.len().max(1) as f64;
            let mean = (ball.iter()).fold(Tensor::default(), |sum, (own, _)| sum.plus(*own, share));
            out.0 = out.0.max(mean.whole() / e);
            out.1 = out.1.max(mean.felt(case.up).between() / e);
        }
        out
    }

    fn cubes(&self, mesh: &Mesh, case: &Case, wanted: f64) -> Cubes {
        let (low, high) = bounds(mesh.points.iter().copied());
        let room = high - low;
        let size = wanted.max((room.x * room.y * room.z / MOST_CUBES).cbrt());
        let wide = room.array().map(|x| (x / size) as usize + 1);
        let mut out = Cubes {
            size,
            from: low,
            wide,
            stress: vec![None; wide.iter().product()],
        };
        for (t, own) in self.within.iter().enumerate() {
            let [a, b, c, d] = mesh.corners(t);
            let (u, v, w) = (b - a, c - a, d - a);
            let all = u.dot(v.cross(w));
            let (least, most) = bounds([a, b, c, d]);
            for (i, j, k) in out.within(least - low, most - low) {
                let d = out.middle(i, j, k) - a;
                let f = d.dot(v.cross(w)) / all;
                let g = d.dot(w.cross(u)) / all;
                let h = d.dot(u.cross(v)) / all;
                if f < -1e-9 || g < -1e-9 || h < -1e-9 || f + g + h > 1.0 + 1e-9 {
                    continue;
                }
                let strain = own[0]
                    .times(1.0 - f - g - h)
                    .plus(own[1], f)
                    .plus(own[2], g)
                    .plus(own[3], h);
                let at = out.number(i, j, k);
                out.stress[at] = Some(case.stuff.stress(strain, case.up));
            }
        }
        out
    }

    /// The corners of the mesh, and the middle of every third cube of the part, since corners are far apart inside
    fn places(&self, mesh: &Mesh, cubes: &Cubes) -> Vec<Point> {
        let corners = mesh
            .points
            .iter()
            .zip(&self.is_corner)
            .filter(|one| *one.1)
            .map(|one| *one.0);
        let mut out: Vec<Point> = corners.collect();
        for k in (0..cubes.wide[2]).step_by(3) {
            for j in (0..cubes.wide[1]).step_by(3) {
                for i in (0..cubes.wide[0]).step_by(3) {
                    if cubes.stress[cubes.number(i, j, k)].is_some() {
                        out.push(cubes.middle(i, j, k));
                    }
                }
            }
        }
        out
    }
}

impl Cubes {
    fn number(&self, i: usize, j: usize, k: usize) -> usize {
        (k * self.wide[1] + j) * self.wide[0] + i
    }
    fn middle(&self, i: usize, j: usize, k: usize) -> Point {
        self.from + point(i as f64 + 0.5, j as f64 + 0.5, k as f64 + 0.5) * self.size
    }
    /// The cubes along one axis whose middles may lie between two distances from the first one
    fn span(&self, axis: usize, low: f64, high: f64) -> std::ops::Range<usize> {
        let from = (low / self.size - 0.5 - 1e-6).max(0.0).ceil() as usize;
        let to = ((high / self.size + 0.5 + 1e-6).max(0.0) as usize).min(self.wide[axis]);
        from.min(to)..to
    }
    /// The cubes whose middles may lie in a box
    fn within(
        &self,
        low: Point,
        high: Point,
    ) -> impl Iterator<Item = (usize, usize, usize)> + use<> {
        let (x, y, z) = (
            self.span(0, low.x, high.x),
            self.span(1, low.y, high.y),
            self.span(2, low.z, high.z),
        );
        z.flat_map(move |k| {
            let x = x.clone();
            y.clone()
                .flat_map(move |j| x.clone().map(move |i| (i, j, k)))
        })
    }

    /// The cubes within a distance of a place that hang together with it. The other side of a slot does not
    fn ball(&self, at: Point, reach: f64) -> Vec<Near> {
        let (to, more) = (at - self.from, point(reach, reach, reach));
        let (low, high) = (to - more, to + more);
        let [x, y, z] = [0, 1, 2].map(|k| self.span(k, low.array()[k], high.array()[k]));
        let (wide, deep, tall) = (x.len(), y.len(), z.len());
        let mut open: Vec<Option<Near>> = vec![None; wide * deep * tall];
        let (mut first, mut least) = (0, f64::INFINITY);
        for (i, j, k) in self.within(low, high) {
            let Some(stress) = self.stress[self.number(i, j, k)] else {
                continue;
            };
            let d = self.middle(i, j, k) - at;
            if d.dot(d) > reach * reach {
                continue;
            }
            let own = ((k - z.start) * deep + j - y.start) * wide + i - x.start;
            open[own] = Some((stress, d));
            if d.dot(d) < least {
                (first, least) = (own, d.dot(d));
            }
        }
        let mut out = vec![];
        let mut next = vec![first];
        while let Some(own) = next.pop() {
            let Some(near) = open.get_mut(own).and_then(Option::take) else {
                continue;
            };
            out.push(near);
            let (i, j, k) = (own % wide, own / wide % deep, own / wide / deep);
            let steps = [
                (i > 0).then(|| own - 1),
                (i + 1 < wide).then_some(own + 1),
                (j > 0).then(|| own - wide),
                (j + 1 < deep).then_some(own + wide),
                (k > 0).then(|| own - wide * deep),
                (k + 1 < tall).then_some(own + wide * deep),
            ];
            next.extend(
                steps
                    .into_iter()
                    .flatten()
                    .filter(|step| open[*step].is_some()),
            );
        }
        out
    }
}

/// The thickness of a flat wall that has its material spread like these cubes
fn thickness(ball: &[Near]) -> f64 {
    let spread = spread_of(ball, f64::INFINITY);
    spread.map_or(0.0, |(_, _, spread)| {
        (12.0 * spread.mains()[2].max(0.0)).sqrt()
    })
}

/// How much a cube counts, when nothing does any more at the distance `fade`
fn weight(d: Point, fade: f64) -> f64 {
    1.0 - d.dot(d) / (fade * fade)
}

/// The weight of some cubes, their middle and how they spread around it
fn spread_of(ball: &[Near], fade: f64) -> Option<(f64, Point, Tensor)> {
    let (sum, middle) = ball
        .iter()
        .fold((0.0, Point::default()), |(sum, middle), (_, d)| {
            let w = weight(*d, fade);
            (sum + w, middle + *d * w)
        });
    if sum.is_nan() || sum <= 0.0 {
        return None;
    }
    let middle = middle * (1.0 / sum);
    let mut spread = Tensor::default();
    for (_, d) in ball {
        let e = *d - middle;
        let own = Tensor {
            xx: e.x * e.x,
            yy: e.y * e.y,
            zz: e.z * e.z,
            xy: e.x * e.y,
            yz: e.y * e.z,
            zx: e.z * e.x,
        };
        spread = spread.plus(own, weight(*d, fade) / sum);
    }
    Some((sum, middle, spread))
}

/// What the plane of least squares through the stress in some cubes has at the place itself
fn plane(ball: &[Near], fade: f64) -> Option<Tensor> {
    let (sum, middle, spread) = spread_of(ball, fade)?;
    let [a, b, d] = Point::AXES.map(|axis| spread.on(axis));
    let size = a.dot(b.cross(d));
    // cubes that all lie in one plane or line say nothing about the way out of it
    let slope = if size > 1e-4 * (spread.trace() / 3.0).powi(3) {
        point(
            b.cross(d).dot(middle),
            d.cross(a).dot(middle),
            a.cross(b).dot(middle),
        ) * (1.0 / size)
    } else {
        Point::default()
    };
    Some(ball.iter().fold(Tensor::default(), |out, (stress, d)| {
        out.plus(
            *stress,
            weight(*d, fade) / sum * (1.0 - slope.dot(*d - middle)),
        )
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plane_keeps_a_stress_that_changes_evenly() {
        // a place at the side of a wall: only cubes on one side of it, and the stress grows toward it
        let mut ball = vec![];
        for i in 0..8 {
            for j in -4..=4 {
                for k in -4..=4 {
                    let d = point(f64::from(i) * 0.1, f64::from(j) * 0.1, f64::from(k) * 0.1);
                    ball.push((
                        Tensor {
                            xx: 50.0 - 30.0 * d.x + 4.0 * d.y,
                            ..Tensor::default()
                        },
                        d,
                    ));
                }
            }
        }
        for fade in [f64::INFINITY, 1.5] {
            assert!((plane(&ball, fade).unwrap().xx - 50.0).abs() < 1e-9);
        }
        assert!((thickness(&ball) - 0.8).abs() < 0.01);
    }
}
