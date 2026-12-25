//! What is common to all views of a sheet

use feruscad_kernel::{Bounds, Color, V3, check_budget, in_parallel, v3};
use rustc_hash::FxHashMap;

use crate::camera::{Cut, rounding};
use crate::error::SheetError;
use crate::mesh::{MOST_TRIANGLES, bounds_of};
use crate::overlap::Overlap;
use crate::paint::part_color;
use crate::part::{Look, Part, whole_bounds};
use crate::words::{lengths, place, short};

/// How far from the origin anything may be, in mm
pub(crate) const FAR: f64 = 1e6;

/// How far the lowest point of a part may be off the bed, in mm
const OFF_BED: f64 = 0.01;

/// A print bed around x = y = 0, at z = 0
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bed {
    width: f64,
    depth: f64,
}

impl Bed {
    /// A bed of this size in mm. Fails for one without a size or larger than a kilometer
    pub fn new(width: f64, depth: f64) -> Result<Self, SheetError> {
        let is_size = |x: f64| x > 0.0 && x <= FAR;
        if !is_size(width) || !is_size(depth) {
            return Err(SheetError::BadBed);
        }
        Ok(Self { width, depth })
    }

    /// Width along x, in mm
    pub fn width(self) -> f64 {
        self.width
    }

    /// Depth along y, in mm
    pub fn depth(self) -> f64 {
        self.depth
    }

    pub(crate) fn corners(self) -> [V3; 4] {
        let (x, y) = (self.width / 2.0, self.depth / 2.0);
        [[-x, -y], [x, -y], [x, y], [-x, y]].map(|[x, y]| v3(x, y, 0.0))
    }
}

/// The narrowest zoom in mm. Places up to a kilometer away still have exact numbers in it, and those
/// fit beside the narrowest view
const NARROWEST_ZOOM: f64 = 1e-6;

/// A part of the scene to look at closely
#[derive(Clone, Copy, Debug)]
pub(crate) struct Zoom {
    pub place: V3,
    pub size: f64,
}

/// Who marked a place
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Marked {
    /// Somebody who wants to see that very place
    Asked,
    /// A search that found something there
    Found,
}

/// A marked place, with its name in the views and what the heading says about it
#[derive(Clone, Debug)]
pub(crate) struct Spot {
    pub at: V3,
    pub name: String,
    pub words: String,
    pub marked: Marked,
}

/// The parts with everything that is drawn beside them
pub(crate) struct Scene<'a> {
    pub parts: &'a [Part],
    /// The number of the first triangle of each part, where all of them are counted
    pub first: Vec<usize>,
    /// Around the parts
    pub part_bounds: Bounds,
    /// Around the parts, the bed and the marked places
    pub bounds: Bounds,
    pub bed: Option<Bed>,
    pub spots: &'a [Spot],
    pub zoom: Option<Zoom>,
    pub overlaps: Vec<Overlap>,
}

impl<'a> Scene<'a> {
    pub fn new(
        parts: &'a [Part],
        bed: Option<Bed>,
        spots: &'a [Spot],
        zoom: Option<Zoom>,
    ) -> Result<Self, SheetError> {
        let mut count = 0;
        let first = parts.iter().map(|p| {
            let first = count;
            count += p.mesh.triangle_count();
            first
        });
        let first = first.collect();
        if count > MOST_TRIANGLES {
            return Err(SheetError::TooManyTriangles);
        }
        let part_bounds = whole_bounds(parts);
        let on_bed = bed.map(|b| bounds_of(b.corners()));
        let mut bounds = part_bounds.join(on_bed.unwrap_or(Bounds::NONE));
        if let Some(z) = zoom {
            // a place far from the parts counts too, as samples have numbers only so large
            let far = bounds.join(bounds_of([z.place])).size().len();
            let least = (far / 1000.0).max(NARROWEST_ZOOM);
            if !z.place.is_in_reach() || !(least..=FAR).contains(&z.size) {
                return Err(SheetError::BadZoom { least });
            }
        }
        bounds = bounds.join(bounds_of(spots.iter().map(|s| s.at)));
        Ok(Self {
            parts,
            first,
            part_bounds,
            bounds,
            bed,
            spots,
            zoom,
            overlaps: find_overlaps(parts)?,
        })
    }

    pub fn color(&self, part: usize) -> Color {
        self.parts[part].color.unwrap_or_else(|| part_color(part))
    }

    pub fn has_glass(&self) -> bool {
        self.parts.iter().any(|p| p.look == Look::SeeThrough)
    }

    pub fn is_flawed(&self) -> bool {
        self.parts.iter().any(Part::is_flawed)
    }

    pub fn is_cut_by(&self, c: Cut) -> bool {
        let slack = rounding(self.bounds, c.away);
        self.parts.iter().any(|p| p.is_cut_by(c, slack))
    }

    /// The lowest height of each part, where the bodies of one part count as a whole
    fn lowest(&self) -> Vec<(&str, f64)> {
        let mut list: Vec<(&str, f64)> = Vec::new();
        let mut places = FxHashMap::default();
        for p in self.parts {
            let low = p.bounds.low.z;
            let Some(owner) = &p.owner else {
                list.push((&p.name, low));
                continue;
            };
            let place = *places.entry(owner).or_insert_with(|| {
                list.push((owner, low));
                list.len() - 1
            });
            list[place].1 = list[place].1.min(low);
        }
        list
    }

    /// Everything that is wrong, one line for each
    pub fn problems(&self) -> Vec<String> {
        let mut list: Vec<String> = self.parts.iter().filter_map(Part::fault).collect();
        for (i, o) in self.overlaps.iter().enumerate() {
            let ([first, second], number) = (o.names(), i + 1);
            let (volume, size, middle) = (short(o.volume), lengths(o.size), place(o.middle));
            list.push(format!(
                "collision {number}: {first} and {second} share about {volume} mm3 in a box of \
                 {size} around {middle}"
            ));
        }
        let Some(bed) = self.bed else {
            return list;
        };
        let b = self.part_bounds;
        let x = bed.width / 2.0 + rounding(self.bounds, v3(1.0, 0.0, 0.0));
        let y = bed.depth / 2.0 + rounding(self.bounds, v3(0.0, 1.0, 0.0));
        if b.low.x < -x || b.high.x > x || b.low.y < -y || b.high.y > y {
            list.push("the parts run off the bed".to_owned());
        }
        for (name, low) in self.lowest() {
            if low > OFF_BED {
                list.push(format!("{name} floats {} mm above the bed", short(low)));
            } else if low < -OFF_BED {
                list.push(format!("{name} reaches {} mm below the bed", short(-low)));
            }
        }
        list
    }
}

/// Where the material of two parts is in the same place, for each pair of them
fn find_overlaps(parts: &[Part]) -> Result<Vec<Overlap>, SheetError> {
    // an open surface has no material to share
    let sound: Vec<&Part> = parts.iter().filter(|p| !p.is_flawed()).collect();
    let numbers: Vec<usize> = (0..sound.len()).collect();
    let found = in_parallel(&numbers, |&i| -> Result<Vec<Overlap>, SheetError> {
        let mut list = Vec::new();
        for other in &sound[i + 1..] {
            check_budget()?;
            list.extend(Overlap::between(sound[i], other)?);
        }
        Ok(list)
    });
    let found: Vec<Vec<Overlap>> = found.into_iter().collect::<Result<_, _>>()?;
    Ok(found.into_iter().flatten().collect())
}
