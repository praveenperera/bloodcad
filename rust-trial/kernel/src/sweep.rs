//! `cad/sweep.blood`, `cad/sweep_loft.blood` and `cad/sweep_rings.blood`: straight walls between outlines
//!
//! Not ported: sweeps along a path, turned and smooth lofts

use crate::faces::{FaceNumber, Faces};
use crate::fault::Fault;
use crate::math::{V2, V3, atan2, v3};
use crate::plane::{Affine, Plane, span_circle};
use crate::region::Region;
use crate::sketch::{Drawing, Profile, Sheet, facets_apart, loops_meet, raise_facets};
use crate::solid::{ShapeError, Solid, angle_between};
use crate::surface::{Axis, Curve, Surface};
use crate::tolerance::{JOIN, LEVEL, MOST_POINTS, MOST_TRIANGLES, REACH, SPECK, Tolerance, longest_reach};
use std::f64::consts::PI;

/// Loose triangles on the way to a solid
#[derive(Default, Clone)]
pub struct Soup {
    pub points: Vec<V3>,
    pub corners: Vec<usize>,
    runs: Vec<(Surface, usize)>,
}

impl Soup {
    fn begin(&mut self, surface: Surface) {
        self.runs.push((surface, self.corners.len() / 3));
    }
    fn into_solid(self) -> Result<Solid, ShapeError> {
        let Soup { points, corners, runs } = self;
        if runs.is_empty() || runs[0].1 > 0 {
            return Solid::from_triangles(points, corners, None);
        }
        let mut of = vec![];
        for index in 0..runs.len() {
            let end = runs.get(index + 1).map_or(corners.len() / 3, |r| r.1);
            of.resize(end.max(of.len()), FaceNumber { index });
        }
        let sides = Some(runs.len().saturating_sub(2) as u64);
        let faces = Faces { of, surfaces: runs.iter().map(|r| r.0).collect(), names: vec![], sides };
        Solid::from_triangles(points, corners, Some(faces))
    }
    /// The solid of triangles that all face out or all face in, once it is sound
    pub fn into_proven(self) -> Result<Solid, Fault> {
        let made = match Solid::from_triangles(self.points.clone(), self.corners.clone(), None) {
            Ok(made) => made,
            Err(ShapeError::InsideOut) => {
                let mut corners = self.corners;
                flip_corners(&mut corners);
                Solid::from_triangles(self.points, corners, None)?
            }
            Err(e) => return Err(e.into()),
        };
        if made.is_sound()? { Ok(made) } else { Err(ShapeError::Tangled.into()) }
    }
    pub fn triangle(&mut self, a: usize, b: usize, c: usize) {
        if a != b && b != c && c != a {
            self.corners.extend([a, b, c]);
        }
    }
    /// Two triangles for four corners, split along the shorter diagonal
    pub fn quad(&mut self, a: usize, b: usize, c: usize, d: usize) {
        let ac = self.points[a].minus(self.points[c]).len();
        let bd = self.points[b].minus(self.points[d]).len();
        if ac <= bd * (1.0 + 1e-9) || a == b || b == c || c == d || d == a {
            self.triangle(a, b, c);
            self.triangle(a, c, d);
        } else {
            self.triangle(a, b, d);
            self.triangle(b, c, d);
        }
    }
}

fn flip_corners(corners: &mut [usize]) {
    for t in corners.as_chunks_mut::<3>().0 {
        t.swap(1, 2);
    }
}

/// A profile somewhere in space
pub struct Section {
    pub profile: Profile,
    pub place: Affine,
}

impl Section {
    fn stretch(&self) -> f64 {
        let (x, y) = (self.place.x, self.place.y);
        longest_reach(x.dot(x), y.dot(y), x.dot(y))
    }
}

struct FacetedSections {
    regions: Vec<Region>,
    facets: Vec<Vec<usize>>,
}

fn section_regions(sections: &[Section], facets: &[Vec<usize>], times: usize) -> Result<FacetedSections, ShapeError> {
    let mut finer = sections[0].profile.finer(facets, times);
    for s in sections {
        raise_facets(&mut finer, &s.profile.finer(facets, times));
    }
    let regions =
        sections.iter().map(|s| s.profile.region_with(&finer)).collect::<Result<Vec<Region>, ShapeError>>()?;
    Ok(FacetedSections { regions, facets: finer })
}

fn quad_twist(a: V3, b: V3, c: V3, d: V3) -> f64 {
    let n = c.minus(a).cross(d.minus(b));
    if n.len() < 1e-12 {
        return 0.0;
    }
    a.plus(c).minus(b).minus(d).dot(n.unit()).abs() / 2.0
}

fn ring_twist(outline: &[usize], low: &[V3], high: &[V3]) -> f64 {
    let mut most: f64 = 0.0;
    let mut start = 0;
    for &n in outline {
        for i in 0..n {
            let b = start + (i + 1) % n;
            most = most.max(quad_twist(low[start + i], low[b], high[b], high[start + i]));
        }
        start += n;
    }
    most
}

fn ring_turn(outline: &[usize], low: &[V3], high: &[V3]) -> f64 {
    let mut most: f64 = 0.0;
    let mut start = 0;
    for &n in outline {
        for i in 0..n {
            let (a, b) = (start + i, start + (i + 1) % n);
            let (from, to) = (low[b].minus(low[a]), high[b].minus(high[a]));
            if from.len() < SPECK || to.len() < SPECK {
                continue;
            }
            let up = high[a].plus(high[b]).minus(low[a]).minus(low[b]);
            let (one, other) = (from.cross(up), to.cross(up));
            if one.len() < 1e-9 * from.len() * up.len() || other.len() < 1e-9 * to.len() * up.len() {
                continue;
            }
            most = most.max(angle_between(one, other));
        }
        start += n;
    }
    most
}

fn ruled_steps(outline: &[usize], low: &[V3], high: &[V3], tolerance: Tolerance) -> Result<usize, ShapeError> {
    let far = ((ring_twist(outline, low, high) / tolerance.chord).sqrt() - 1e-9).ceil();
    let wanted = far.max((ring_turn(outline, low, high) / tolerance.step - 1e-9).ceil()).max(1.0);
    if wanted <= MOST_POINTS as f64 { Ok(wanted as usize) } else { Err(ShapeError::TooFine) }
}

fn ruled_rows(outline: &[usize], rows: &[Vec<V3>], tolerance: Tolerance) -> Result<Vec<Vec<V3>>, ShapeError> {
    let mut out = vec![rows[0].clone()];
    for w in rows.windows(2) {
        let steps = ruled_steps(outline, &w[0], &w[1], tolerance)?;
        for j in 1..steps {
            let t = j as f64 / steps as f64;
            out.push(w[0].iter().zip(&w[1]).map(|(a, b)| a.plus(b.minus(*a).times(t))).collect());
        }
        out.push(w[1].clone());
    }
    Ok(out)
}

struct Rings {
    outline: Vec<usize>,
    places: Vec<Vec<V3>>,
}

impl Rings {
    /// Cuts sides that twist too far, and says into how many pieces each one went
    fn split_sides(&mut self, tolerance: Tolerance) -> Result<Vec<usize>, ShapeError> {
        let mut pieces = vec![];
        let mut start = 0;
        let mut outline = vec![];
        for &n in &self.outline {
            for i in 0..n {
                let (a, b) = (start + i, start + (i + 1) % n);
                let mut most: f64 = 0.0;
                for w in self.places.windows(2) {
                    most = most.max(quad_twist(w[0][a], w[0][b], w[1][b], w[1][a]));
                }
                let wanted = (most / tolerance.chord - 1e-9).ceil().max(1.0);
                if !(wanted <= MOST_POINTS as f64) {
                    return Err(ShapeError::TooFine);
                }
                pieces.push(wanted as usize);
            }
            outline.push(pieces[start..].iter().sum());
            start += n;
        }
        let total: usize = outline.iter().sum();
        if total == start {
            return Ok(pieces);
        }
        if 2 * total * self.places.len() > MOST_TRIANGLES {
            return Err(ShapeError::TooFine);
        }
        for row in &mut self.places {
            let mut out = vec![];
            let mut first = 0;
            for &n in &self.outline {
                out.append(&mut ring_cut(&row[first..first + n], &pieces[first..first + n]));
                first += n;
            }
            *row = out;
        }
        self.outline = outline;
        Ok(pieces)
    }
}

fn ring_cut(row: &[V3], pieces: &[usize]) -> Vec<V3> {
    let mut out = vec![];
    for (i, &k) in pieces.iter().enumerate() {
        let (a, b) = (row[i], row[(i + 1) % row.len()]);
        out.extend((0..k).map(|j| a.plus(b.minus(a).times(j as f64 / k as f64))));
    }
    out
}

impl Region {
    fn triangles_split(&self, pieces: &[usize]) -> Result<Vec<usize>, ShapeError> {
        if !pieces.iter().any(|&k| k > 1) {
            return Ok(self.triangles());
        }
        let mut loops: Vec<Vec<V2>> = vec![];
        let mut start = 0;
        for l in &self.loops {
            let mut out = vec![];
            for i in 0..l.len() {
                let (a, b) = (l[i], l[(i + 1) % l.len()]);
                let k = pieces[start + i];
                out.extend((0..k).map(|j| a.plus(b.minus(a).times(j as f64 / k as f64))));
            }
            start += l.len();
            loops.push(out);
        }
        Ok(Region::new(loops)?.triangles())
    }
}

/// A solid between two or more profiles with straight walls
pub fn loft(sections: &[Section], tolerance: Tolerance) -> Result<Solid, Fault> {
    if sections.len() < 2 {
        return Err(ShapeError::Mismatch.into());
    }
    let mut wanted = sections[0].profile.facets(tolerance.shrunk(sections[0].stretch()));
    for s in sections {
        let own = s.profile.facets(tolerance.shrunk(s.stretch()));
        if own.len() != wanted.len() || own.iter().zip(&wanted).any(|(a, b)| a.len() != b.len()) {
            return Err(ShapeError::Mismatch.into());
        }
        raise_facets(&mut wanted, &own);
    }
    let FacetedSections { regions, facets } = facets_apart(
        || sections.iter().any(|s| loops_meet(&s.profile.loops)),
        |times| section_regions(sections, &wanted, times),
    )?;
    let ring = regions[0].point_count();
    if 2 * ring * sections.len() > MOST_TRIANGLES {
        return Err(ShapeError::TooFine.into());
    }
    let rows: Vec<Vec<V3>> = regions.iter().zip(sections).map(|(r, s)| r.placed(&s.place)).collect();
    let last = sections.len() - 1;
    let base = sections[0].place;
    let up = base.x.cross(base.y);
    let forward = up.dot(rows[1][0].minus(rows[0][0])) > 0.0;
    for i in 0..last {
        for k in [i, i + 1] {
            let place = sections[k].place;
            let normal = place.x.cross(place.y).unit();
            let far = if k == i { i + 1 } else { i };
            let ahead = (k == i) == forward;
            for p in &rows[far] {
                let side = normal.dot(p.minus(place.origin));
                if (if ahead { side } else { -side }) <= JOIN {
                    return Err(ShapeError::Folded.into());
                }
            }
        }
    }
    let outline = regions[0].outline();
    let gaps = rows
        .windows(2)
        .map(|w| ruled_steps(&outline, &w[0], &w[1], tolerance))
        .collect::<Result<Vec<usize>, ShapeError>>()?;
    let mut rings = Rings { places: ruled_rows(&outline, &rows, tolerance)?, outline };
    let pieces = rings.split_sides(tolerance)?;
    let mut soup = Soup { points: rings.places.concat(), ..Soup::default() };
    let wide = rings.places[0].len();
    let back = up.unit().times(if forward { -1.0 } else { 1.0 });
    soup.begin(Surface::Flat { through: base.origin, outward: back });
    let cap = regions[0].triangles_split(&pieces)?;
    for t in cap.as_chunks::<3>().0 {
        soup.triangle(t[2], t[1], t[0]);
    }
    let end = sections[last].place;
    let ahead = end.x.cross(end.y).unit();
    let away = if ahead.dot(rows[last - 1][0].minus(end.origin)) < 0.0 { ahead } else { ahead.times(-1.0) };
    soup.begin(Surface::Flat { through: end.origin, outward: away });
    let top = (rings.places.len() - 1) * wide;
    let same = regions[last].loops == regions[0].loops;
    let turned = end.x.minus(base.x).len() > 0.0 || end.y.minus(base.y).len() > 0.0;
    let is_prism = last == 1 && !turned && same && !pieces.iter().any(|&k| k > 1) && regions[0].is_covered(&cap);
    let lid = if same { cap } else { regions[last].triangles_split(&pieces)? };
    for t in lid.as_chunks::<3>().0 {
        soup.triangle(top + t[0], top + t[1], top + t[2]);
    }
    let mut layer = 0;
    for i in 0..last {
        let mut start = layer * wide;
        let mut side = 0;
        for l in 0..facets.len() {
            let n = rings.outline[l];
            let mut k = 0;
            for e in 0..facets[l].len() {
                if e == 0 || sections.iter().any(|s| !s.profile.loops[l].goes_on(e)) {
                    soup.begin(wall_between(&sections[i], &sections[i + 1], l, e, forward));
                }
                for _ in 0..facets[l][e] {
                    for _ in 0..pieces[side] {
                        for step in 0..gaps[i] {
                            let a = start + step * wide + k;
                            let b = start + step * wide + (k + 1) % n;
                            soup.quad(a, b, b + wide, a + wide);
                        }
                        k += 1;
                    }
                    side += 1;
                }
            }
            start += n;
        }
        layer += gaps[i];
    }
    if !forward {
        flip_corners(&mut soup.corners);
    }
    let s = soup.into_solid()?;
    if !is_prism && s.crosses_itself()? {
        return Err(ShapeError::Tangled.into());
    }
    Ok(s)
}

/// The surface that a sweep leaves between the same edge of two profiles
fn wall_between(from: &Section, to: &Section, l: usize, e: usize, forward: bool) -> Surface {
    let here = from.profile.loops[l].curves[e];
    match (here, to.profile.loops[l].curves[e]) {
        (Curve::Line { from: a, to: b }, Curve::Line { from: c, to: d }) => {
            let at = [from.place.flat(a), from.place.flat(b), to.place.flat(c), to.place.flat(d)];
            let normal = at[3].minus(at[0]).cross(at[2].minus(at[1])).unit();
            if at.iter().any(|p| !(p.minus(at[0]).dot(normal).abs() <= LEVEL)) {
                return Surface::Free;
            }
            Surface::Flat { through: at[0], outward: if forward { normal } else { normal.times(-1.0) } }
        }
        (
            Curve::Arc { from: a, center: p, u, v, sweep, .. },
            Curve::Arc { from: b, center: q, u: s, v: t, sweep: turn, .. },
        ) => {
            let low = from.place.flat(p);
            let high = to.place.flat(q);
            let flat = |place: &Affine, d: V2| place.vector(v3(d.x, d.y, 0.0));
            let (u, v) = (flat(&from.place, u), flat(&from.place, v));
            let (s, t) = (flat(&to.place, s), flat(&to.place, t));
            if !span_circle(u, v) || !span_circle(s, t) || (sweep - turn).abs() > 1e-9 {
                return Surface::Free;
            }
            let along = high.minus(low).unit();
            let (r, w) = (u.len(), s.len());
            if [u, v, s, t].iter().any(|d| d.dot(along).abs() > LEVEL) {
                return Surface::Free;
            }
            if from.place.flat(a).minus(low).times(w / r).minus(to.place.flat(b).minus(high)).len() > LEVEL {
                return Surface::Free;
            }
            let hollow = here.turns_right();
            let height = high.minus(low).len();
            if (r - w).abs() <= JOIN {
                return Surface::Cylinder { axis: Axis { through: low, direction: along }, radius: r, hollow };
            }
            let tip = low.plus(high.minus(low).times(r / (r - w)));
            let opens = if w > r { along } else { along.times(-1.0) };
            let degrees = atan2((w - r).abs(), height.abs()) * 180.0 / PI;
            Surface::Cone { axis: Axis { through: tip, direction: opens }, degrees, hollow }
        }
        _ => Surface::Free,
    }
}

impl Sheet {
    /// A prism on the drawing, which goes below the plane for a negative distance
    pub fn extrude(&self, distance: f64) -> Result<Solid, Fault> {
        if !(distance.abs() <= REACH) {
            return Err(ShapeError::OutOfReach.into());
        }
        let tolerance = Tolerance::standard();
        let way = self.plane.normal.times(distance);
        if !way.in_reach() {
            return Err(ShapeError::OutOfReach.into());
        }
        if !(way.dot(self.plane.normal).abs() > JOIN) {
            return Err(ShapeError::Degenerate.into());
        }
        self.drawing.regions(tolerance)?;
        let place = Affine::onto(&self.plane);
        let far = Affine { origin: place.origin.plus(way), ..place };
        let parts = self
            .drawing
            .profiles
            .iter()
            .map(|p| {
                loft(&[Section { profile: p.clone(), place }, Section { profile: p.clone(), place: far }], tolerance)
            })
            .collect::<Result<Vec<Solid>, Fault>>()?;
        Ok(Solid::side_by_side(&parts)?)
    }
}

impl Drawing {
    /// A prism on the drawing that stands on the plane of x and y
    pub fn extrude(self, height: f64) -> Result<Solid, Fault> {
        self.on(Plane::xy()?).extrude(height)
    }
}

impl Solid {
    /// Cuts a drawing into a solid, straight down from its plane to a depth
    pub fn punch(&self, sheet: &Sheet, depth: f64) -> Result<Solid, Fault> {
        if !(depth > crate::tolerance::MEET && depth <= REACH) {
            return Err(Fault::BadSize);
        }
        Ok(crate::boolean::cut(self, &sheet.extrude(-depth)?)?)
    }
}
