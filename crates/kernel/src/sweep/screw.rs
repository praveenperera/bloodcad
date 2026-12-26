//! Screw threads: rods, the tools for their holes, and single ridges

use std::f64::consts::TAU;
use std::sync::Arc;

use super::error::SweepError;
use super::{Soup, revolve};
use crate::affine::Affine;
use crate::budget::{check_triangles, step};
use crate::error::ShapeErrorKind::TooFine;
use crate::faces::{SmoothPatch, SurfaceAccuracy};
use crate::ids::{Id, PointId};
use crate::path::Path;
use crate::plane::{Axis, Direction};
use crate::primitive::{RoundOptions, cone};
use crate::profile::Profile;
use crate::solid::Solid;
use crate::surface::Surface;
use crate::tolerance::{MOST_POINTS, MOST_TRIANGLES, REACH, SPECK, Tolerance};
use crate::trig::{cos, sin_cos_degrees};
use crate::trimmed::fit::{helical_error, helical_surface};
use crate::vector::{V2, V3, v2, v3};
use crate::wire::Hand;

/// The fewest facets of a turn
const LEAST_FACETS: usize = 8;

/// The sizes of a screw thread in mm
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThreadSize {
    /// The nominal size, across the crests, such as 8 for M8
    pub diameter: f64,
    /// The way up of each turn, such as 1.25 for M8. Printed threads work best with 1.5 or more
    pub pitch: f64,
    /// The length of the rod or of the hole
    pub length: f64,
    /// The gap between a printed rod and its hole, from crest to groove on each side
    ///
    /// The rod gives up half of it and the cutter adds the other half, so that both fit when given
    /// the same value. Between the flanks of an ISO thread the gap is half as wide. Facets do not
    /// take any of it, as those of the cutter lie around the true thread and those of the rod in it
    pub clearance: f64,
}

/// The shape of a screw thread
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThreadOptions {
    /// Flats that a real thread has at its crest, as a share of the pitch
    pub crest: f64,
    /// Flats at the bottom of the groove, as a share of the pitch
    pub root: f64,
    /// Height of the ridge. When left out, the flanks are those of an ISO thread, which meet at 60
    /// degrees
    pub depth: Option<f64>,
    /// The way it turns as it climbs
    pub hand: Hand,
    /// Slopes both ends by 45 degrees over the depth of the thread, so that a nut finds its way
    pub lead_in: bool,
    /// How closely facets follow the surface
    pub tolerance: Tolerance,
}

impl Default for ThreadOptions {
    fn default() -> Self {
        Self {
            crest: 0.125,
            root: 0.25,
            depth: None,
            hand: Hand::Right,
            lead_in: true,
            tolerance: Tolerance::STANDARD,
        }
    }
}

impl ThreadOptions {
    /// How much of the pitch each flank takes
    fn flank(&self) -> f64 {
        (1.0 - self.crest - self.root) / 2.0
    }

    /// Checks all sizes of a thread and gives the height of its ridge
    fn depth_of(&self, size: ThreadSize) -> Result<f64, SweepError> {
        let ThreadSize {
            diameter,
            pitch,
            length,
            clearance,
        } = size;
        let is_size = diameter > SPECK
            && pitch > SPECK
            && length > SPECK
            && diameter <= REACH
            && length <= REACH;
        let is_shape = (0.0..=REACH).contains(&clearance)
            && self.crest > 0.0
            && self.root > 0.0
            && self.crest + self.root < 0.95;
        if !is_size || !is_shape {
            return Err(SweepError::BadSize);
        }
        // half of the flank rises over half of the pitch that the flats leave, at 30 degrees off
        // square
        let depth = self
            .depth
            .unwrap_or_else(|| self.flank() * pitch * 3f64.sqrt());
        let is_depth = depth > SPECK;
        if !is_depth {
            return Err(SweepError::BadSize);
        }
        let leaves_core = diameter / 2.0 - clearance / 2.0 - depth >= pitch * 0.05;
        if !leaves_core || self.lead_in && length < 2.0 * depth + SPECK {
            return Err(SweepError::TooLarge);
        }
        Ok(depth)
    }
}

/// Threaded rod that stands on the origin
pub fn threaded_rod(size: ThreadSize, options: &ThreadOptions) -> Result<Solid, SweepError> {
    let depth = options.depth_of(size)?;
    let outer = size.diameter / 2.0 - size.clearance / 2.0;
    let screw = Screw {
        inner: outer - depth,
        outer,
        pitch: size.pitch,
        length: size.length,
        begins: 0.0,
        facets: FacetSide::Inside,
    };
    let sleeve = if options.lead_in {
        screw.sloped_sleeve(depth)
    } else {
        screw.sleeve()
    };
    screw.trimmed(&sleeve, options)
}

/// The solid to cut from a part for a threaded hole, standing on the origin
///
/// It reaches 1% of the pitch past both ends, so that a cut through a part of the same height leaves
/// no skin. With `lead_in` the mouth of the hole is as wide as the thread is deep
pub fn thread_cutter(size: ThreadSize, options: &ThreadOptions) -> Result<Solid, SweepError> {
    let depth = options.depth_of(size)?;
    // the ridge of the nut is cut off at its crest, so the groove of the tool is less deep than the
    // screw
    let outer = size.diameter / 2.0 + size.clearance / 2.0;
    let past = 0.01 * size.pitch;
    let screw = Screw {
        inner: outer - depth,
        outer,
        pitch: size.pitch,
        length: size.length + 2.0 * past,
        // it moves down by as much in the end, and a rod on the same place has to fit into it
        begins: past,
        facets: FacetSide::Around,
    };
    let mut tool = screw.trimmed(&screw.sleeve(), options)?;
    if options.lead_in {
        let round = RoundOptions {
            tolerance: options.tolerance,
            ..RoundOptions::default()
        };
        let mouth = cone(outer + past, outer - depth, depth + past, round)?;
        let up = Affine::shift(v3(0.0, 0.0, screw.length));
        for place in [Affine::IDENTITY, Affine::turn_x(180.0).then(up)] {
            tool = tool.union(&mouth.moved(place)?)?;
        }
    }
    let tool = tool.moved(Affine::shift(v3(0.0, 0.0, -past)))?;
    Ok(tool.proven()?)
}

/// On which side of the true thread its facets lie
#[derive(Clone, Copy, PartialEq, Eq)]
enum FacetSide {
    Inside,
    Around,
}

impl FacetSide {
    /// Adds the two triangles that lie on this side of the winding surface between four corners
    fn add_quad(self, soup: &mut Soup, corners: [PointId; 4], hand: Hand) {
        let [a, b, c, d] = corners.map(|p| soup.points[p]);
        let out = (c - a).cross(d - b);
        // a left-handed winding is inside out until all of it is flipped
        let out = match hand {
            Hand::Right => out,
            Hand::Left => out * -1.0,
        };
        // how far one diagonal lies in front of the other. Where the corners lie in a plane, both do
        let ahead = ((a + c) - (b + d)).dot(out);
        let is_flat = ahead.abs() <= 1e-9 * out.len();
        let [a, b, c, d] = corners;
        if is_flat {
            soup.quad(corners);
        } else if (ahead > 0.0) == (self == Self::Around) {
            soup.triangle([a, b, c]);
            soup.triangle([a, c, d]);
        } else {
            soup.triangle([a, b, d]);
            soup.triangle([b, c, d]);
        }
    }
}

/// A screw between two radii, before its ends are cut
#[derive(Clone, Copy)]
struct Screw {
    inner: f64,
    outer: f64,
    pitch: f64,
    length: f64,
    /// The height at which the middle of a groove is over +x
    begins: f64,
    facets: FacetSide,
}

impl Screw {
    /// At least as long as asked, with rough ends below 0 and above it
    fn rough(self, o: &ThreadOptions) -> Result<Solid, SweepError> {
        let Self {
            inner,
            outer,
            pitch,
            length,
            begins,
            facets,
        } = self;
        let around = o.tolerance.facets(outer, TAU).max(LEAST_FACETS);
        let turns = (length / pitch).ceil() + 3.0;
        if turns > MOST_POINTS as f64 || 10.0 * around as f64 * turns > MOST_TRIANGLES as f64 {
            return Err(TooFine.into());
        }
        // one turn of the outline, from the middle of the groove up to the middle of the next
        let rise = o.root / 2.0 + o.flank();
        let tooth = [
            v2(inner, 0.0),
            v2(inner, o.root / 2.0),
            v2(outer, rise),
            v2(outer, rise + o.crest),
            v2(inner, 1.0 - o.root / 2.0),
        ];
        // a facet is nearest to the axis in its middle
        let stretch = match facets {
            FacetSide::Inside => 1.0,
            FacetSide::Around => 1.0 / cos(TAU / 2.0 / around as f64),
        };
        let tooth = tooth.map(|p| v2(p.x * stretch, p.y));
        let wide = tooth.len();
        let steps = around * turns as usize;
        let side = match o.hand {
            Hand::Right => 1.0,
            Hand::Left => -1.0,
        };
        check_triangles(2 * wide * steps)?;
        let mut soup = Soup::default();
        // column `s` of the winding strip. Its upper rim is the lower rim one turn later
        for s in 0..=steps + around {
            step(wide)?;
            let (sin, cos) = sin_cos_degrees(side * 360.0 * (s % around) as f64 / around as f64);
            let low = begins + (s as f64 / around as f64 - 1.5) * pitch;
            for p in tooth {
                soup.points
                    .push(v3(p.x * cos, p.x * sin, low + p.y * pitch));
            }
        }
        let r_in = inner * stretch;
        let r_out = outer * stretch;
        let point = |s: usize, k: usize| {
            let row = if k == wide {
                (s + around) * wide
            } else {
                s * wide + k
            };
            PointId::new(row)
        };
        let add_strip = |soup: &mut Soup, s: usize, k: usize| {
            let corners = [
                point(s, k),
                point(s + 1, k),
                point(s + 1, k + 1),
                point(s, k + 1),
            ];
            facets.add_quad(soup, corners, o.hand);
        };

        // root bands (k = 0 and k = 4) lie on one exact cylinder
        soup.begin(Surface::Cylinder {
            axis: Axis::default(),
            radius: r_in,
            hollow: false,
        });
        for s in 0..steps {
            step(2)?;
            add_strip(&mut soup, s, 0);
            add_strip(&mut soup, s, 4);
        }
        // crest band (k = 2) lies on one exact cylinder
        soup.begin(Surface::Cylinder {
            axis: Axis::default(),
            radius: r_out,
            hollow: false,
        });
        for s in 0..steps {
            step(1)?;
            add_strip(&mut soup, s, 2);
        }
        // lower (k = 1) and upper (k = 3) helical flanks split into open <= 90 deg patches
        let chunk = (around / 4).max(1);
        let z_per_rad = side * pitch / TAU;
        for k in [1usize, 3usize] {
            let p0 = v3(tooth[k].x, 0.0, tooth[k].y * pitch);
            let p1 = v3(tooth[k + 1].x, 0.0, tooth[k + 1].y * pitch);
            let mut s0 = 0;
            while s0 < steps {
                let s1 = (s0 + chunk).min(steps);
                let theta_from = side * TAU * s0 as f64 / around as f64;
                let sweep = side * TAU * (s1 - s0) as f64 / around as f64;
                let z_from = begins + (s0 as f64 / around as f64 - 1.5) * pitch;
                let max_error = helical_error(r_out, sweep, z_per_rad);
                if max_error <= o.tolerance.chord
                    && let Some(spline) = helical_surface(
                        1,
                        vec![0.0, 0.0, 1.0, 1.0],
                        &[p0, p1],
                        r_out,
                        theta_from,
                        sweep,
                        z_from,
                        z_per_rad,
                    )
                {
                    soup.begin_patch(SmoothPatch::from_spline(
                        Arc::new(spline),
                        true,
                        SurfaceAccuracy::Approximate { max_error },
                    ));
                } else {
                    soup.begin(Surface::Free);
                }
                for s in s0..s1 {
                    step(1)?;
                    add_strip(&mut soup, s, k);
                }
                s0 = s1;
            }
        }
        // the first and last turn close with fans around the axis (trimmed away by the sleeve)
        soup.begin(Surface::Free);
        let bottom = soup.points.push(v3(0.0, 0.0, begins - pitch));
        let last = soup.points[point(steps, 0)].z;
        let top = soup.points.push(v3(0.0, 0.0, last + 0.5 * pitch));
        for s in 0..around {
            soup.triangle([bottom, point(s + 1, 0), point(s, 0)]);
        }
        for k in 0..wide {
            soup.triangle([bottom, point(0, k), point(0, k + 1)]);
        }
        for s in steps..steps + around {
            soup.triangle([top, point(s, 0), point(s + 1, 0)]);
        }
        for k in 0..wide {
            soup.triangle([top, point(steps, k + 1), point(steps, k)]);
        }
        if o.hand == Hand::Left {
            soup.flip();
        }
        soup.orient_splines();
        Ok(soup.into_solid()?)
    }

    /// Outline of what stays: all between the two ends
    fn sleeve(self) -> Vec<V2> {
        let wide = self.outer * 1.5;
        vec![v2(wide, 0.0), v2(wide, self.length), v2(0.0, self.length)]
    }

    /// The same inside a cone at either end that is `slope` high
    fn sloped_sleeve(self, slope: f64) -> Vec<V2> {
        // a little outside of the crests, so that no face of the sleeve lies on them
        let past = self.outer * 0.02;
        let wide = self.outer + past;
        vec![
            v2(self.inner, 0.0),
            v2(wide, slope + past),
            v2(wide, self.length - slope - past),
            v2(self.inner, self.length),
            v2(0.0, self.length),
        ]
    }

    /// The part of the screw inside of a sleeve, whose half outline goes out from the origin and back
    /// to the axis
    fn trimmed(self, sleeve: &[V2], o: &ThreadOptions) -> Result<Solid, SweepError> {
        let screw = self.rough(o)?;
        let mut side = Path::start(v2(0.0, 0.0))?;
        for &p in sleeve {
            side.line_to(p)?;
        }
        let sleeve = revolve(&Profile::new(side.close()?)?, 360.0, o.tolerance)?;
        Ok(screw.intersect(&sleeve)?.proven()?)
    }
}

/// Only the ridge of a thread, to join to a rod or to cut from a hole
///
/// The ridge winds on a wall, and all sizes count at that wall. What shows outside of it reaches from
/// `-half_width` to `height + half_width`. The flanks go on for 0.3 mm inside the wall, so that both
/// join. The hidden foot is wider by as much, and reaches further down and up
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RidgeOptions {
    /// Height of the tooth. 0.6 of the pitch when left out
    pub depth: Option<f64>,
    /// Half the width of the tooth at the wall. When left out, as much as leaves 0.16 of the pitch
    /// between the turns inside the wall. Turns that would meet there are `TooLarge`
    pub half_width: Option<f64>,
    /// Half the width of a flat crest. Zero gives a sharp edge
    pub crest: f64,
    /// The way it turns as it climbs
    pub hand: Hand,
    /// Points the tooth at the axis, to cut an internal thread
    pub inward: bool,
    /// How closely facets follow the surface
    pub tolerance: Tolerance,
}

impl Default for RidgeOptions {
    fn default() -> Self {
        Self {
            depth: None,
            half_width: None,
            crest: 0.0,
            hand: Hand::Right,
            inward: false,
            tolerance: Tolerance::STANDARD,
        }
    }
}

/// How far a ridge goes into its wall, in mm
const RIDGE_ROOT: f64 = 0.3;

/// The ridge of a thread on a wall of `radius`. See [`RidgeOptions`]. This is the `thread` of brepjs
///
/// The middle of the tooth starts on +x at z = 0 and climbs to `height`, counterclockwise unless it is
/// left-handed. Both ends are cut off flat, in a plane through the axis
pub fn thread_ridge(
    radius: f64,
    pitch: f64,
    height: f64,
    options: &RidgeOptions,
) -> Result<Solid, SweepError> {
    let &RidgeOptions {
        crest,
        hand,
        inward,
        tolerance,
        ..
    } = options;
    let depth = options.depth.unwrap_or(0.6 * pitch);
    let is_size = [radius, pitch, height, depth].iter().all(|&x| x > SPECK)
        && [radius, height, depth].iter().all(|&x| x <= REACH);
    if !is_size {
        return Err(SweepError::BadSize);
    }
    // half the width at the hidden foot, where both flanks are further apart than at the wall
    let half = match options.half_width {
        Some(wall) => wall + (wall - crest) / depth * RIDGE_ROOT,
        None => 0.42 * pitch,
    };
    let is_width = options.half_width.unwrap_or(half) > SPECK;
    let is_crest = crest >= 0.0 && crest < half;
    if !is_width || !is_crest {
        return Err(SweepError::BadSize);
    }
    // neighboring turns would merge, and an inward tooth has to stop short of the axis
    let inside = if inward { depth } else { RIDGE_ROOT };
    if half > pitch / 2.0 || radius - inside <= SPECK {
        return Err(SweepError::TooLarge);
    }
    let side = if inward { -1.0 } else { 1.0 };
    let foot = radius - side * RIDGE_ROOT;
    let tip = radius + side * depth;
    let tooth: Vec<V2> = if crest > 0.0 {
        vec![
            v2(foot, -half),
            v2(tip, -crest),
            v2(tip, crest),
            v2(foot, half),
        ]
    } else {
        vec![v2(foot, -half), v2(tip, 0.0), v2(foot, half)]
    };
    let turns = height / pitch;
    let steps = tolerance.facets(foot.max(tip), turns * TAU);
    if steps > MOST_POINTS {
        return Err(TooFine.into());
    }
    let turn = match hand {
        Hand::Right => 360.0,
        Hand::Left => -360.0,
    };
    let wide = tooth.len();
    check_triangles(2 * wide * steps)?;
    let mut soup = Soup::default();
    for i in 0..=steps {
        step(wide)?;
        let t = i as f64 / steps as f64;
        let (s, c) = sin_cos_degrees(turn * turns * t);
        for p in &tooth {
            soup.points.push(v3(p.x * c, p.x * s, p.y + height * t));
        }
    }
    let at = |ring: usize, k: usize| PointId::new(ring * wide + k);
    let fan: Vec<[usize; 3]> = (2..wide).map(|k| [0, k - 1, k]).collect();

    // end caps in planes through the axis at t = 0 and t = 1
    let mut cap_start = Vec::with_capacity(fan.len());
    let mut cap_end = Vec::with_capacity(fan.len());
    for &[a, b, c] in &fan {
        cap_start.push([at(0, c), at(0, b), at(0, a)]);
        cap_end.push([at(steps, a), at(steps, b), at(steps, c)]);
    }
    let flip = {
        let mut check_soup = Soup::of(soup.points.clone());
        for &tri in &cap_start {
            check_soup.triangle(tri);
        }
        for &tri in &cap_end {
            check_soup.triangle(tri);
        }
        for i in 0..steps {
            for k in 0..wide {
                let next = (k + 1) % wide;
                check_soup.quad([at(i, k), at(i, next), at(i + 1, next), at(i + 1, k)]);
            }
        }
        check_soup.signed_volume6() < 0.0
    };
    let cap_surface = |tris: &[[PointId; 3]]| -> Surface {
        let mut sum = V3::default();
        for &[a, b, c] in tris {
            let [pa, pb, pc] = if flip { [a, c, b] } else { [a, b, c] }.map(|id| soup.points[id]);
            sum = sum + (pb - pa).cross(pc - pa);
        }
        Direction::new(sum).map_or(Surface::Free, |outward| Surface::Flat {
            through: soup.points[tris[0][0]],
            outward,
        })
    };
    let start_surface = cap_surface(&cap_start);
    let end_surface = cap_surface(&cap_end);

    soup.begin(start_surface);
    for &tri in &cap_start {
        soup.triangle(tri);
    }
    soup.begin(end_surface);
    for &tri in &cap_end {
        soup.triangle(tri);
    }

    let turn_rad = match hand {
        Hand::Right => TAU,
        Hand::Left => -TAU,
    };
    let max_r = foot.max(tip);
    let z_per_rad = pitch / turn_rad;
    let chunks = ((turns * 4.0).ceil().max(1.0) as usize).min(steps);

    for k in 0..wide {
        let next = (k + 1) % wide;
        let is_crest = crest > 0.0 && k == 1;
        let is_root = next == 0;
        if is_crest || is_root {
            soup.begin(Surface::Cylinder {
                axis: Axis::default(),
                radius: if is_crest { tip } else { foot },
                hollow: if is_crest { inward } else { !inward },
            });
            for i in 0..steps {
                step(1)?;
                soup.quad([at(i, k), at(i, next), at(i + 1, next), at(i + 1, k)]);
            }
        } else {
            let p0 = v3(tooth[k].x, 0.0, tooth[k].y);
            let p1 = v3(tooth[next].x, 0.0, tooth[next].y);
            for c in 0..chunks {
                let s0 = c * steps / chunks;
                let s1 = (c + 1) * steps / chunks;
                if s0 == s1 {
                    continue;
                }
                let t0 = s0 as f64 / steps as f64;
                let t1 = s1 as f64 / steps as f64;
                let theta_from = turn_rad * turns * t0;
                let sweep = turn_rad * turns * (t1 - t0);
                let z_from = height * t0;
                let max_error = helical_error(max_r, sweep, z_per_rad);
                if max_error <= tolerance.chord
                    && let Some(spline) = helical_surface(
                        1,
                        vec![0.0, 0.0, 1.0, 1.0],
                        &[p0, p1],
                        max_r,
                        theta_from,
                        sweep,
                        z_from,
                        z_per_rad,
                    )
                {
                    soup.begin_patch(SmoothPatch::from_spline(
                        Arc::new(spline),
                        true,
                        SurfaceAccuracy::Approximate { max_error },
                    ));
                } else {
                    soup.begin(Surface::Free);
                }
                for i in s0..s1 {
                    step(1)?;
                    soup.quad([at(i, k), at(i, next), at(i + 1, next), at(i + 1, k)]);
                }
            }
        }
    }

    if flip {
        soup.flip();
    }
    soup.orient_splines();
    Ok(soup.into_solid()?.proven()?)
}
