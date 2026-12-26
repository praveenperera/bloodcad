//! Solids from outlines: prisms, lofts and bodies of revolution

mod along;
mod bent;
mod error;
mod frames;
mod guides;
mod joined;
mod laws;
mod outline;
mod prism;
mod revolve;
mod rings;
mod rod;
mod round;
mod screw;
mod shaped;
mod shares;
mod smooth;
mod stations;
mod surface;
mod wall;
mod walls;

use crate::affine::Affine;
use crate::budget::{check_triangles, step};
use crate::error::{
    ShapeError,
    ShapeErrorKind::{Folded, Mismatch, OutOfReach, Tangled, TooFine},
};
use crate::faces::{FaceNumber, Faces};
use crate::ids::{Id, PointId, Table};
use crate::plane::Direction;
use crate::profile::{FacetCounts, Profile, facets_apart, loops_meet, raise_facets};
use crate::region::Region;
use crate::solid::Solid;
use crate::surface::Surface;
use crate::tolerance::{JOIN, MOST_TRIANGLES, REACH, Tolerance, longest_reach};
use crate::vector::{V3, v3};
use rings::{Rings, Rows, ruled_rows};
use walls::wall_between;

pub use along::{SweepOptions, SweepStop, sweep, sweep_between};
pub use error::SweepError;
pub use frames::SweepFrame;
pub use guides::SweepGuides;
pub(crate) use joined::Placed;
pub use laws::{SizeStop, SweepSize, SweepTwist, TwistStop};
pub use outline::SweepChange;
pub use prism::{ExtrudeOptions, ScaleLaw, extrude_beveled, extrude_shaped};
pub use revolve::revolve;
pub(crate) use revolve::{revolve_with, turn_steps};
pub(crate) use rings::quad_twist;
pub(crate) use rod::stepped_rod;
pub use screw::{
    RidgeOptions, ThreadOptions, ThreadSize, thread_cutter, thread_ridge, threaded_rod,
};
pub(crate) use shaped::loft_paired;
pub use shaped::{LoftCourse, LoftOptions, loft_shaped};
pub use surface::{SurfaceSweepError, SurfaceSweepOptions};
pub use wall::SweepWall;

/// A profile placed in space for a loft. The sketch plane is the x-y plane before `place`
#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    /// The outline and its holes
    pub profile: Profile,
    /// Where it goes
    pub place: Affine,
}

impl Section {
    /// The profile, level, at height `z`
    pub fn at_height(profile: Profile, z: f64) -> Self {
        Self {
            profile,
            place: Affine::shift(v3(0.0, 0.0, z)),
        }
    }

    /// The largest factor by which the placement stretches a length in the sketch plane
    fn stretch(&self) -> f64 {
        let Affine { x, y, .. } = self.place;
        longest_reach(x.dot(x), y.dot(y), x.dot(y))
    }

    /// A direction along the normal of the sketch plane
    fn up(&self) -> V3 {
        self.place.x.cross(self.place.y)
    }
}

/// A face under construction: its surface and its first triangle
pub(crate) struct Run {
    surface: Surface,
    first: usize,
}

/// Points and triangles under construction
#[derive(Default)]
pub(crate) struct Soup {
    pub(crate) points: Table<PointId, V3>,
    pub(crate) triangles: Vec<[PointId; 3]>,
    /// The faces in order
    runs: Vec<Run>,
}

/// The start, the end and nothing else
const ENDS: usize = 2;

impl Soup {
    /// Points without triangles
    pub(crate) fn of(points: Table<PointId, V3>) -> Self {
        Self {
            points,
            ..Self::default()
        }
    }

    /// Adds a face. The triangles that follow belong to it, up to the next face
    pub(crate) fn begin(&mut self, surface: Surface) {
        self.runs.push(Run {
            surface,
            first: self.triangles.len(),
        });
    }

    /// Adds a triangle, unless two of its corners are one point
    pub(crate) fn triangle(&mut self, [a, b, c]: [PointId; 3]) {
        if a != b && b != c && c != a {
            self.triangles.push([a, b, c]);
        }
    }

    /// How many triangles there are so far
    pub(crate) fn triangle_count(&self) -> usize {
        self.triangles.len()
    }

    /// Fills the quad `a b c d` along its shorter diagonal
    pub(crate) fn quad(&mut self, [a, b, c, d]: [PointId; 4]) {
        let ac = (self.points[a] - self.points[c]).len();
        let bd = (self.points[b] - self.points[d]).len();
        // the margin keeps the choice stable when both diagonals have the same length
        if ac <= bd * (1.0 + 1e-9) || a == b || b == c || c == d || d == a {
            self.triangle([a, b, c]);
            self.triangle([a, c, d]);
        } else {
            self.triangle([a, b, d]);
            self.triangle([b, c, d]);
        }
    }

    /// Turns every triangle over
    pub(crate) fn flip(&mut self) {
        for t in &mut self.triangles {
            t.swap(1, 2);
        }
    }

    /// Proves the surface closed, and tells its faces by the angles between its triangles
    pub(crate) fn into_unnamed_solid(self) -> Result<Solid, ShapeError> {
        Solid::from_triangles(self.points, self.triangles, None)
    }

    /// Turns every triangle over, and the surfaces of the faces with them
    pub(crate) fn turn_over(&mut self) {
        self.flip();
        for run in &mut self.runs {
            run.surface = run.surface.flipped();
        }
    }

    /// Proves the surface closed
    pub(crate) fn into_solid(self) -> Result<Solid, ShapeError> {
        let Self {
            points,
            triangles,
            runs,
        } = self;
        let ends = runs
            .iter()
            .skip(1)
            .map(|r| r.first)
            .chain([triangles.len()]);
        let mut of = Table::with_capacity(triangles.len());
        for (i, end) in ends.enumerate() {
            while of.len() < end {
                of.push(FaceNumber::new(i));
            }
        }
        let sides = Some(runs.len().saturating_sub(ENDS));
        let surfaces = runs.into_iter().map(|r| r.surface).collect();
        Solid::from_triangles(
            points,
            triangles,
            Some(Faces::new(of, surfaces).with_sides(sides)),
        )
    }
}

/// The sections as they become rings, and how many facets each curve got in all of them
struct FacetedSections {
    regions: Vec<Region>,
    facets: FacetCounts,
}

/// Takes `times` as many facets as `facets` says
fn section_regions(
    sections: &[Section],
    facets: &FacetCounts,
    times: usize,
) -> Result<FacetedSections, ShapeError> {
    let mut finer = sections[0].profile.finer(facets, times);
    // a line that joins a curve in another section needs as many points as the curve
    for s in sections {
        raise_facets(&mut finer, &s.profile.finer(facets, times));
    }
    let regions = sections
        .iter()
        .map(|s| s.profile.region_with(&finer))
        .collect::<Result<_, _>>()?;
    Ok(FacetedSections {
        regions,
        facets: finer,
    })
}

/// Whether loops of one of the sections meet each other
fn any_meet(sections: &[Section]) -> Result<bool, ShapeError> {
    let mut loops = sections.iter().map(|s| loops_meet(s.profile.loops()));
    loops.find(|met| *met != Ok(false)).unwrap_or(Ok(false))
}

/// Fails unless each section lies on one side of its neighbors' planes
fn check_order(sections: &[Section], rows: &[Vec<V3>], forward: bool) -> Result<(), ShapeError> {
    for i in 1..sections.len() {
        for (k, far) in [(i - 1, i), (i, i - 1)] {
            let normal = sections[k].up().unit();
            let is_ahead = (k < far) == forward;
            for &p in &rows[far] {
                let side = normal.dot(p - sections[k].place.origin);
                let clears = (if is_ahead { side } else { -side }) > JOIN;
                if !clears {
                    return Err(Folded.at(p));
                }
            }
        }
    }
    Ok(())
}

/// Ruled surface through the sections in order, closed by the first and last profile
///
/// All sections need the same edges in the same order. Edge `i` of one section joins edge `i` of
/// the next, so circular corners of different radius make cone-like bands. Lines that turn against
/// each other make walls that twist, and are cut into facets within the tolerance. Each section
/// must lie on one side of its neighbors' planes. Fails with `Tangled` when a twist pulls the bands
/// through each other
pub fn loft(sections: &[Section], tolerance: Tolerance) -> Result<Solid, ShapeError> {
    let Some(first) = sections.first() else {
        return Err(Mismatch.into());
    };
    // every section gets the facet count that its roundest partner needs
    let mut wanted = first.profile.facets(tolerance.shrunk(first.stretch()));
    for s in sections {
        let own = s.profile.facets(tolerance.shrunk(s.stretch()));
        if !own.iter().map(Vec::len).eq(wanted.iter().map(Vec::len)) {
            return Err(Mismatch.into());
        }
        raise_facets(&mut wanted, &own);
    }
    loft_with(sections, &wanted, tolerance)
}

/// The same with at least so many facets for each curve, which are no fewer than the tolerance asks for
/// in any section
pub(crate) fn loft_with(
    sections: &[Section],
    wanted: &FacetCounts,
    tolerance: Tolerance,
) -> Result<Solid, ShapeError> {
    let [first, .., last] = sections else {
        return Err(Mismatch.into());
    };
    let meet = || any_meet(sections);
    let FacetedSections { regions, facets } =
        facets_apart(meet, |times| section_regions(sections, wanted, times))?;
    if 2 * regions[0].point_count() * sections.len() > MOST_TRIANGLES {
        return Err(TooFine.into());
    }
    check_triangles(2 * regions[0].point_count() * (sections.len() - 1))?;
    let rows: Vec<Vec<V3>> = regions
        .iter()
        .zip(sections)
        .map(|(r, s)| r.placed(s.place))
        .collect();
    // the sections run along the normal of the first, or against it
    let up = first.up();
    let forward = up.dot(rows[1][0] - rows[0][0]) > 0.0;
    check_order(sections, &rows, forward)?;
    let outline = regions[0].outline();
    let Rows {
        places,
        steps: gaps,
    } = ruled_rows(&outline, &rows, tolerance)?;
    let mut rings = Rings { places, outline };
    let pieces = rings.split_sides(tolerance)?;
    let wide = rings.places[0].len();
    let mut soup = Soup {
        points: rings.places.concat().into(),
        ..Soup::default()
    };
    let at = |ring: usize, i: usize| PointId::new(ring * wide + i);

    let back = up.unit() * if forward { -1.0 } else { 1.0 };
    soup.begin(Surface::Flat {
        through: first.place.origin,
        outward: Direction::of_unit(back),
    });
    let cap = regions[0].triangles_split(&pieces)?;
    for &[a, b, c] in &cap {
        soup.triangle([c, b, a]);
    }
    let ahead = last.up().unit();
    let is_away = ahead.dot(rows[rows.len() - 2][0] - last.place.origin) < 0.0;
    let away = if is_away { ahead } else { ahead * -1.0 };
    soup.begin(Surface::Flat {
        through: last.place.origin,
        outward: Direction::of_unit(away),
    });
    let is_same = regions[regions.len() - 1] == regions[0];
    // the walls of a prism stand on loops that stay apart, and its ends lie in two planes. So only
    // the way the ends are filled could go wrong, and looking at that is quicker than comparing all
    // triangles
    let is_turned =
        (last.place.x - first.place.x).len() > 0.0 || (last.place.y - first.place.y).len() > 0.0;
    let is_prism = sections.len() == 2
        && !is_turned
        && is_same
        && pieces.iter().all(|&k| k <= 1)
        && regions[0].is_covered(&cap);
    let lid = if is_same {
        cap
    } else {
        regions[regions.len() - 1].triangles_split(&pieces)?
    };
    let top = rings.places.len() - 1;
    for t in &lid {
        soup.triangle(t.map(|p| at(top, p.row())));
    }
    let mut layer = 0;
    for (pair, &steps) in sections.windows(2).zip(&gaps) {
        let mut start = 0;
        // the side of the ring before it was split
        let mut side = 0;
        for (l, counts) in facets.iter().enumerate() {
            let n = rings.outline[l];
            let mut k = 0;
            for (e, &count) in counts.iter().enumerate() {
                // the pieces of a whole circle are one wall
                if !sections.iter().all(|s| s.profile.loops()[l].goes_on(e)) {
                    soup.begin(wall_between(&pair[0], &pair[1], l, e, forward));
                }
                for _ in 0..count {
                    for _ in 0..pieces[side] {
                        let (a, b) = (start + k, start + (k + 1) % n);
                        step(steps)?;
                        for ring in layer..layer + steps {
                            soup.quad([at(ring, a), at(ring, b), at(ring + 1, b), at(ring + 1, a)]);
                        }
                        k += 1;
                    }
                    side += 1;
                }
            }
            start += n;
        }
        layer += steps;
    }
    if !forward {
        soup.flip();
    }
    // the facets of the outline are off by a chord, and those of a wall that twists by half of one
    let s = soup.into_solid()?.with_chords(tolerance.most_off());
    // sections that turn too far against each other pull the walls through each other
    match if is_prism { None } else { s.self_crossing()? } {
        Some(place) => Err(Tangled.at(place)),
        None => Ok(s),
    }
}

/// Straight prism from the x-y plane to `height`, which may be negative
pub fn extrude(profile: &Profile, height: f64, tolerance: Tolerance) -> Result<Solid, ShapeError> {
    let is_in_reach = height.abs() <= REACH;
    if !is_in_reach {
        return Err(OutOfReach.into());
    }
    loft(
        &[
            Section::at_height(profile.clone(), 0.0),
            Section::at_height(profile.clone(), height),
        ],
        tolerance,
    )
}
