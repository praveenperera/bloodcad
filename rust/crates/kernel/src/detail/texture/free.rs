//! Textures on free surfaces, which no sheet fits
//!
//! The solid does not know its surface there, so the texture takes it from the surface that the
//! solid was made of

mod bent;
mod net;
#[cfg(test)]
mod tests;
mod way;

use super::{
    Cast, Cells, DetailError, DetailErrorKind, HeightMap, LEAST_GAP, Layout, MOST_CELLS, Relief,
    Rise, Room, Settings, TIP_MISS, Texture, TextureOptions, TextureScale, TextureSpan, Tips,
};
use crate::bounds::Bounds;
use crate::faces::{END_FACE, START_FACE};
use crate::freeform::FreeSurface;
use crate::freeform::error::{FreeformError, FreeformErrorKind};
use crate::freeform::mesh::Seams;
use crate::freeform::net::{End, Lines, Look, Net, Shares, spot_at};
use crate::nearest::closest_on_triangle;
use crate::skin::{PICK, SkinErrorKind, Span};
use crate::solid::Solid;
use crate::tolerance::{JOIN, REACH, SPECK, Tolerance};
use crate::tree::BoxTree;
use crate::vector::{ORIGIN, V2, V3, v2, v3};
use crate::winding::Surrounding;

use super::ground::Ground;
use bent::Reach;
pub(super) use net::NetGround;
use way::{Way, in_front};

/// The most corners of the rough net that tells how fine the cells have to be, each way
const ROUGH: f64 = 96.0;

/// The fewest lines each way that tell how far the facets of a part lie from the surface
const LEAST_LINES: f64 = 48.0;

/// How often a net may turn out too coarse
const MOST_TRIES: usize = 8;

/// How often the search for the place in the middle of a surface halves the way
const HALVES: usize = 36;

/// How far the outside of a part may lean from the front of a surface, as a cosine
const FACING: f64 = 0.5;

/// A place on a free surface where a texture is laid, on either side of a solid made from it
///
/// The surface can come from [`FreeSurface::along`], [`through`](FreeSurface::through),
/// [`loft`](FreeSurface::loft) or any other maker, and the solid from
/// [`filled`](FreeSurface::filled), [`with_thickness`](FreeSurface::with_thickness) or
/// [`down_to`](FreeSurface::down_to). The map stands on the surface with its right along the rows
/// and its up along the columns, as seen from outside of the part. No sheet fits such a surface. On
/// the row and on the column through the place all lengths are true, and elsewhere
/// [`TextureScale::Free`] tells how much the map is stretched
#[derive(Clone, Debug, PartialEq)]
pub struct FreeSkin {
    surface: FreeSurface,
    row: Way,
    column: Way,
    /// Lengths along the row and the column up to the place
    place: V2,
    /// How far the face of the part lies in front of the surface
    height: f64,
}

/// The side of a free surface that the outside of a part lies on
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Outside {
    /// In front of the surface
    Front,
    /// Behind it, where a map runs against the rows
    Back,
}

impl Outside {
    fn sign(self) -> f64 {
        match self {
            Self::Front => 1.0,
            Self::Back => -1.0,
        }
    }
}

/// The part of a surface that a map covers
struct Area {
    /// Its middle in mm along the row and the column
    middle: V2,
    size: V2,
    outside: Outside,
    /// Whether it goes all the way around the rows
    closes: bool,
    rise: Rise,
}

/// A layout, and how far the facets of the part lie from the surface below it
struct Laid {
    layout: Layout,
    sag: f64,
}

impl FreeSurface {
    /// A place for a texture at shares of the way along the rows and the columns, from 0 to 1
    ///
    /// `height` is how far the face of the solid lies in front of the surface. It is 0 for
    /// [`filled`](Self::filled) and [`down_to`](Self::down_to), and for the side of a wall that is
    /// the surface itself. For the front of a wall with the surface in its middle it is half of the
    /// thickness, and for its back the same below 0
    pub fn skin_at(&self, along: f64, up: f64, height: f64) -> Result<FreeSkin, FreeformError> {
        let shares = 0.0..=1.0;
        let is_place = shares.contains(&along) && shares.contains(&up) && height.abs() <= REACH;
        if !is_place {
            return Err(FreeformErrorKind::BadSize.into());
        }
        let row = Way::along_row(&self.net, up, height);
        let column = Way::along_row(&self.net.swapped(), along, -height);
        let has_size = row.length() > SPECK && column.length() > SPECK;
        if !has_size {
            return Err(FreeformErrorKind::Pinched.at(self.spot(along, up)?.at));
        }
        Ok(FreeSkin {
            surface: self.clone(),
            place: v2(row.length_at(along), column.length_at(up)),
            row,
            column,
            height,
        })
    }

    /// A place for a texture in the middle between all edges, with `height` as in
    /// [`skin_at`](Self::skin_at)
    ///
    /// A texture of [`FreeSkin::size`] then covers the whole surface. Leave 0.03 mm where the
    /// surface ends in a curved edge, as the facets of the part cut it a little short
    pub fn whole_skin(&self, height: f64) -> Result<FreeSkin, FreeformError> {
        // the middle of a column depends on where it crosses the row, and the other way around. One
        // place is the middle of both, as the middle of the column lies above the lowest row and
        // below the highest
        let swapped = self.net.swapped();
        let (mut low, mut high) = (0.0, 1.0);
        let mut along = 0.5;
        for _ in 0..HALVES {
            let up = 0.5 * (low + high);
            along = Way::along_row(&self.net, up, height).middle();
            if Way::along_row(&swapped, along, -height).middle() > up {
                low = up;
            } else {
                high = up;
            }
        }
        self.skin_at(along, 0.5 * (low + high), height)
    }
}

impl FreeSkin {
    /// The lengths of the row and of the column through the place, from end to end or once around,
    /// in mm
    pub fn size(&self) -> V2 {
        v2(self.row.length(), self.column.length())
    }

    /// The point on the face at the place
    pub fn spot(&self) -> V3 {
        self.spot_at(self.place.x, self.place.y)
    }

    /// The place on the face at lengths along the row and the column
    fn spot_at(&self, x: f64, y: f64) -> V3 {
        let n = &self.surface.net;
        let line = n.line(&Shares::at(
            n.degree_up,
            &n.stops_up,
            self.column.share_at(y),
        ));
        let along = spot_at(&n.stops_along, self.row.share_at(x));
        in_front(&line, n, along, self.height)
    }

    /// How the surface goes on at the place
    fn look(&self) -> Look {
        let n = &self.surface.net;
        let up = self.column.share_at(self.place.y);
        let along = self.row.share_at(self.place.x);
        n.line(&Shares::at(n.degree_up, &n.stops_up, up)).look(
            n.degree_along,
            &Shares::at(n.degree_along, &n.stops_along, along),
        )
    }

    /// The direction that stands upright when the part is printed: square to the ring through the
    /// place, or up along its column
    fn upright(&self) -> V3 {
        let n = &self.surface.net;
        let here = self.look();
        if Seams::of(&self.surface).rows {
            let up = self.column.share_at(self.place.y);
            let line = n.line(&Shares::at(n.degree_up, &n.stops_up, up));
            let place = |piece: usize, way: f64| {
                line.look(n.degree_along, &Shares::new(n.degree_along, piece, way))
                    .at
            };
            let mut sum = ORIGIN;
            let mut last = place(0, 0.0);
            for piece in 0..n.pieces_along() {
                for t in 1..5 {
                    let next = place(piece, 0.25 * f64::from(t));
                    sum = sum + (last - here.at).cross(next - here.at);
                    last = next;
                }
            }
            if sum.len() > JOIN {
                let sign = if sum.dot(here.up) < 0.0 { -1.0 } else { 1.0 };
                return sum.unit() * sign;
            }
        }
        if here.up.len() > JOIN {
            here.up.unit()
        } else {
            v3(0.0, 0.0, 1.0)
        }
    }

    /// On which side of the surface the outside of a part lies
    fn outside_of(&self, part: &Solid) -> Result<Outside, DetailError> {
        let look = self.look();
        let no_side = || DetailErrorKind::Skin(SkinErrorKind::NoDirection).at(look.at);
        let front = look.front().ok_or_else(no_side)?;
        let at = look.at + front * self.height;
        let no_face = || DetailErrorKind::Skin(SkinErrorKind::OffSurface).at(at);
        let t = part.nearest_triangle(at);
        if (closest_on_triangle(at, part.triangle(t)) - at).len() > PICK {
            return Err(no_face());
        }
        let lean = part.normal(t).unit().dot(front);
        if lean > FACING {
            Ok(Outside::Front)
        } else if lean < -FACING {
            Ok(Outside::Back)
        } else {
            Err(no_face())
        }
    }

    /// The part of the surface below a texture. Refuses one that is longer than the surface or meets
    /// itself
    fn area(&self, outside: Outside, span: TextureSpan, height: f64) -> Result<Area, DetailError> {
        let (all, middle) = (self.size(), self.place);
        let rings = Seams::of(&self.surface);
        let half = 0.5 * height;
        let (low, high) = (middle.y - half, middle.y + half);
        let off = |x: f64, y: f64| DetailErrorKind::OffFace.at(self.spot_at(x, y));
        let overlap = |x: f64, y: f64, found: f64, most: f64| {
            DetailErrorKind::OverlapsItself
                .at(self.spot_at(x, y))
                .with_room(Room::Length { found, most })
        };
        let mut size = v2(all.x, height);
        let rise = if rings.columns {
            if height > all.y + LEAST_GAP {
                return Err(overlap(middle.x, high, height, all.y + LEAST_GAP));
            }
            if height >= all.y - LEAST_GAP {
                size.y = all.y;
                Rise::Closes
            } else {
                Rise::Ends(Tips::default())
            }
        } else {
            if low < -TIP_MISS {
                return Err(off(middle.x, 0.0));
            }
            if high > all.y + TIP_MISS {
                return Err(off(middle.x, all.y));
            }
            let net = &self.surface.net;
            Rise::Ends(Tips {
                low: low <= TIP_MISS && net.is_tip(Lines::Rows, End::First),
                high: high >= all.y - TIP_MISS && net.is_tip(Lines::Rows, End::Last),
            })
        };
        match span {
            TextureSpan::Around(_) => {
                if !rings.rows {
                    return Err(DetailErrorKind::CannotClose.at(self.spot()));
                }
            }
            TextureSpan::Width(wide) => {
                // cells that all end in one point have no width to lay a piece of a map on
                if let Rise::Ends(tips) = rise
                    && (tips.low || tips.high)
                {
                    let tip = self.spot_at(middle.x, if tips.low { 0.0 } else { all.y });
                    return Err(DetailErrorKind::Skin(SkinErrorKind::NoDirection).at(tip));
                }
                size.x = wide;
                let (left, right) = (middle.x - 0.5 * wide, middle.x + 0.5 * wide);
                if rings.rows {
                    let stays_open = wide < all.x - LEAST_GAP;
                    if !stays_open {
                        return Err(overlap(right, middle.y, wide, all.x - LEAST_GAP));
                    }
                } else {
                    if left < -TIP_MISS {
                        return Err(off(0.0, middle.y));
                    }
                    if right > all.x + TIP_MISS {
                        return Err(off(all.x, middle.y));
                    }
                }
            }
        }
        Ok(Area {
            middle,
            size,
            outside,
            closes: matches!(span, TextureSpan::Around(_)),
            rise,
        })
    }

    /// Lays a map on the surface, and tells how far the facets of the part lie from it
    fn lay(
        &self,
        part: &Solid,
        span: TextureSpan,
        heights: Span,
        o: &Settings,
    ) -> Result<Laid, DetailError> {
        let outside = self.outside_of(part)?;
        let a = self.area(outside, span, o.height)?;
        let reach = Reach {
            face: self.height,
            ends: heights.ends().map(|h| self.height + outside.sign() * h),
        };
        let probes = self.probes(&a, reach)?;
        // a rough net tells how fine the cells have to be, and the fine one may ask for a little more
        let wanted = v2(
            o.cells_along(a.size.x, o.cell),
            o.cells_along(a.size.y, o.cell),
        );
        let (mut across, mut up) = (wanted.x.min(ROUGH), wanted.y.min(ROUGH));
        for _ in 0..MOST_TRIES {
            let is_coarse = across * up <= MOST_CELLS;
            if !is_coarse {
                break;
            }
            let (ground, fit) =
                self.ground(&a, [across as usize, up as usize], reach, &probes, o)?;
            if across < wanted.x || up < wanted.y || fit.is_too_coarse() {
                let more = |cells: f64, finer: f64| (cells * finer.max(1e-3) * 1.001).ceil();
                across = wanted.x.max(more(across, fit.finer.x));
                up = wanted.y.max(more(up, fit.finer.y));
                continue;
            }
            // the facets of the part have nothing to do with the cells, and those may be larger
            let lines = [across, up].map(|n| n.max(LEAST_LINES));
            let facets = part.facets();
            let sag = if lines == [across, up] {
                ground.sag(&facets, o)?
            } else {
                let lines = lines.map(|n| n as usize);
                let (finer, _) = self.ground(&a, lines, reach, &probes, o)?;
                finer.sag(&facets, o)?
            };
            let layout = Layout {
                size: a.size,
                cells: Cells {
                    across: across as usize,
                    up: up as usize,
                    copies: match span {
                        TextureSpan::Around(copies) => copies,
                        TextureSpan::Width(_) => 1,
                    },
                    closes: a.closes,
                    rise: a.rise,
                    wide: ground.row_widths(a.size.x / across),
                },
                scale: TextureScale::Free {
                    least: fit.least,
                    largest: fit.largest,
                    skew: fit.skew,
                },
                ground: Ground::Free(ground),
            };
            return Ok(Laid { layout, sag });
        }
        Err(DetailErrorKind::TooFine.at(self.spot()))
    }
}

impl Net {
    /// The same surface with rows and columns swapped, so that its front lies behind
    fn swapped(&self) -> Self {
        let poles = (0..self.along)
            .flat_map(|i| (0..self.up).map(move |j| self.pole(j, i)))
            .collect();
        Self {
            poles,
            along: self.up,
            up: self.along,
            degree_up: self.degree_along,
            degree_along: self.degree_up,
            stops_up: self.stops_along.clone(),
            stops_along: self.stops_up.clone(),
        }
    }
}

impl Cast {
    /// The triangles of the smooth side of the tool, which runs along the surface. So what belongs
    /// to the surface lies close to it
    fn smooth_side(&self, relief: Relief) -> Surrounding {
        let s = &self.made.tool.solid;
        let smooth = match relief {
            Relief::Raised => START_FACE,
            Relief::Engraved => END_FACE,
        };
        let triangles: Vec<[V3; 3]> = s
            .triangles()
            .filter(|&t| s.faces().of[t] == smooth)
            .map(|t| s.triangle(t))
            .collect();
        let boxes = triangles.iter().map(Bounds::of).collect();
        Surrounding::over(&BoxTree::new(boxes), |t| triangles[t])
    }
}

impl Solid {
    /// Raises a height map from a free surface, as [`raised_texture`](Self::raised_texture) does
    /// from other faces
    ///
    /// The solid has to follow the surface within 0.1 mm, as one does that [`FreeSurface`] made
    pub fn raised_free_texture(
        &self,
        map: &HeightMap,
        on: &FreeSkin,
        options: TextureOptions,
        tolerance: Tolerance,
    ) -> Result<Texture, DetailError> {
        self.free_textured(map, on, options, tolerance, Relief::Raised)
    }

    /// Engraves a height map into a free surface, as [`engraved_texture`](Self::engraved_texture)
    /// does into other faces
    ///
    /// The solid has to follow the surface within 0.1 mm, as one does that [`FreeSurface`] made
    pub fn engraved_free_texture(
        &self,
        map: &HeightMap,
        on: &FreeSkin,
        options: TextureOptions,
        tolerance: Tolerance,
    ) -> Result<Texture, DetailError> {
        self.free_textured(map, on, options, tolerance, Relief::Engraved)
    }

    fn free_textured(
        &self,
        map: &HeightMap,
        on: &FreeSkin,
        options: TextureOptions,
        tolerance: Tolerance,
        relief: Relief,
    ) -> Result<Texture, DetailError> {
        let o = Settings::new(&options, tolerance)?;
        let Laid { layout, sag } = on.lay(self, options.span, o.heights(relief), &o)?;
        let cast = layout.cast(map, sag, relief, &o)?;
        let smooth = cast.smooth_side(relief);
        let far = cast.made.away + sag + 2.0 * tolerance.chord + SPECK;
        let is_surface = |t: [V3; 3]| t.iter().all(|&p| smooth.reaches(p, far));
        layout.put_on(self, cast, relief, &o, is_surface)
    }
}

impl Surrounding {
    /// Whether a triangle is up to `far` away from a place
    fn reaches(&self, p: V3, far: f64) -> bool {
        self.nearest2(p, 4.0 * far * far, &mut Vec::new()) <= far * far
    }
}
