//! Pictures of heights raised from a surface or engraved into it, on one side or all the way around

mod build;
mod drawn;
mod ends;
mod free;
mod ground;
mod net;
mod sheet;

use std::f64::consts::TAU;

use super::error::{DetailError, DetailErrorKind, Room};
use super::heights::HeightMap;
use super::stretch::Tips;
use super::tool::{Floor, LEAST_AREA, REACH_OUT, faces_behind};
use super::{LEAST_GAP, check_depth};
use crate::faces::{END_FACE, FaceNumber, START_FACE};
use crate::skin::{Base, Skin, SkinErrorKind, Span};
use crate::solid::Solid;
use crate::tolerance::{MOST_POINTS, REACH, SPECK, Tolerance};
use crate::trig::{hypot, sin_cos_degrees};
use crate::vector::{V2, V3, v2};
use build::TextureTool;
use ground::Ground;
use net::{Cells, Net, Rise};

pub use drawn::TextureShape;
pub(super) use ends::Rim;
pub use free::FreeSkin;

/// The most cells of one texture. Each takes up some 300 bytes on the way
const MOST_CELLS: f64 = 4e6;

/// How far the height of a texture may be from the length of a dome to its top, in mm. It then ends
/// exactly there
const TIP_MISS: f64 = 0.001;

/// The same for the other top, after that
const TIP_ROUNDING: f64 = 1e-5;

/// How far a texture reaches around its place
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TextureSpan {
    /// This wide in mm, with the place in the middle
    Width(f64),
    /// All the way around a cylinder, a cone, a ball or any other turned face, with this many copies
    /// of the map side by side. The left edge of the map has to fit its right edge, or a step shows
    /// between them
    Around(usize),
}

/// How a texture ends at the top or at the bottom
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextureEnd {
    /// On the face
    #[default]
    Inside,
    /// Past the end of the part, so that no rim is left there. Only for an engraved texture
    Open,
}

/// Sizes of a texture, in mm
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextureOptions {
    /// Across the map
    pub span: TextureSpan,
    /// Along the surface, with the place in the middle. As long as
    /// [`WholeSkin::length`](crate::WholeSkin::length), it covers a whole face. On a ring that
    /// closes, the top edge of the map then has to fit its bottom edge
    pub height: f64,
    /// The highest point over the surface, or the lowest below it, measured square to the surface
    pub relief: f64,
    /// The resolution: no cell is wider or taller than this at the place. Finer parts of the map
    /// are averaged. A texture with a fade has at least two cells each way
    pub cell: f64,
    /// Over this length from its edges the texture runs out to the surface, without a step. For
    /// that it leaves out up to twice [`Texture::margin`] of its height, the most at the very edge.
    /// It does not run out at an open end. Without a fade it ends in a wall, at least as high as
    /// the margin
    pub fade: f64,
    /// The end that "up" points away from
    pub low: TextureEnd,
    /// The end that "up" points to
    pub high: TextureEnd,
    /// The most triangles that the textured face may have in the finished part
    pub most_triangles: usize,
}

impl TextureOptions {
    /// A texture 0.6 mm high or deep in cells of 0.4 mm, with a step at its edges
    pub fn new(span: TextureSpan, height: f64) -> Self {
        Self {
            span,
            height,
            relief: 0.6,
            cell: 0.4,
            fade: 0.0,
            low: TextureEnd::Inside,
            high: TextureEnd::Inside,
            most_triangles: 200_000,
        }
    }
}

/// How true to its size a map lies on a surface
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TextureScale {
    /// The surface unrolls like paper, so all cells are as large as [`Texture::cell`]
    True,
    /// Along the surface all cells are true. Around the axis they get narrower and wider with it
    Around {
        /// The width of the narrowest cells as a share of that at the place. 0 at the top of a dome
        least: f64,
        /// The same for the widest ones
        largest: f64,
        /// The angle between the up direction of the map and the way along the surface, in degrees
        /// from 0 to 90, as a turned map stretches both ways
        turn: f64,
    },
    /// Cells shrink away from the place, sideways to the way there
    Ball {
        /// By how much their width x and their height y shrink at most
        least: V2,
    },
    /// On a free surface only the cells on the row and on the column through the place are true
    Free {
        /// The least width x and the least height y of a cell as shares of those at the place
        least: V2,
        /// The same for the largest ones
        largest: V2,
        /// The most by which the corner of a cell misses a right angle, in degrees
        skew: f64,
    },
}

impl TextureScale {
    /// How many times as wide the widest cells are as those at the place
    fn widest(self) -> f64 {
        match self {
            Self::True | Self::Ball { .. } => 1.0,
            Self::Around { largest, .. } => largest,
            Self::Free { largest, .. } => largest.x,
        }
    }
}

/// A part with a texture, and how it came out
#[derive(Clone, Debug)]
pub struct Texture {
    /// The part with the texture on it
    pub solid: Solid,
    /// Width and height of the cells at the place, in mm. The heights of the map are exact at their
    /// corners
    pub cell: V2,
    /// What becomes of the cells elsewhere
    pub scale: TextureScale,
    /// Triangles of the textured face
    pub triangles: usize,
    /// How far the map stays off the surface where it comes closest, in mm, so that no scraps of
    /// the old surface show. The map runs from here to the full relief
    pub margin: f64,
    /// How far the steepest cell leans out over the ones below it when a round part or the flat
    /// face stands upright, with the up direction of the skin upwards. In degrees, with the lean of
    /// the surface itself. A `fade` counts, and the small wall around a texture without one does
    /// not
    pub overhang: f64,
    /// What the line of a printer has to follow
    pub shape: TextureShape,
}

impl Texture {
    /// The size of the smallest cell, in mm. Next to the top of a dome its width gets close to 0
    pub fn least_cell(&self) -> V2 {
        match self.scale {
            TextureScale::True => self.cell,
            TextureScale::Around { least, turn, .. } => self.cell_around(least, turn),
            TextureScale::Ball { least } | TextureScale::Free { least, .. } => {
                v2(least.x * self.cell.x, least.y * self.cell.y)
            }
        }
    }

    /// The size of the largest cell, in mm
    pub fn largest_cell(&self) -> V2 {
        match self.scale {
            TextureScale::True | TextureScale::Ball { .. } => self.cell,
            TextureScale::Around { largest, turn, .. } => self.cell_around(largest, turn),
            TextureScale::Free { largest, .. } => {
                v2(largest.x * self.cell.x, largest.y * self.cell.y)
            }
        }
    }

    /// A cell where the surface is wider by a factor around the axis, for a map that is turned by
    /// an angle
    fn cell_around(&self, factor: f64, turn: f64) -> V2 {
        let (s, c) = sin_cos_degrees(turn);
        v2(
            self.cell.x * hypot(factor * c, s),
            self.cell.y * hypot(factor * s, c),
        )
    }
}

/// Which way a texture goes from the surface
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Relief {
    Raised,
    Engraved,
}

/// What belongs to the lower and to the upper end of a texture
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Ends<T> {
    low: T,
    high: T,
}

impl Ends<TextureEnd> {
    fn are_inside(self) -> bool {
        self == Self::default()
    }
}

/// Options that make sense on some surface
#[derive(Clone, Copy, Debug)]
struct Settings {
    height: f64,
    relief: f64,
    cell: f64,
    fade: f64,
    ends: Ends<TextureEnd>,
    tolerance: Tolerance,
    most_triangles: usize,
}

impl Settings {
    /// Refuses options that make no texture on any surface
    fn new(o: &TextureOptions, tolerance: Tolerance) -> Result<Self, DetailError> {
        let is_size = |x: f64| x > SPECK && x <= REACH;
        check_depth(o.relief)?;
        let fits = match o.span {
            TextureSpan::Width(w) => is_size(w) && o.fade <= 0.5 * w,
            TextureSpan::Around(copies) => (1..=MOST_POINTS).contains(&copies),
        };
        let is_even = is_size(o.height)
            && is_size(o.cell)
            && (0.0..=0.5 * o.height).contains(&o.fade)
            && fits;
        if !is_even {
            return Err(DetailErrorKind::BadTexture.into());
        }
        Ok(Self {
            height: o.height,
            relief: o.relief,
            cell: o.cell,
            fade: o.fade,
            ends: Ends {
                low: o.low,
                high: o.high,
            },
            tolerance,
            most_triangles: o.most_triangles,
        })
    }

    /// The heights that a texture lies between
    fn heights(&self, relief: Relief) -> Span {
        match relief {
            // the foot of a raised texture reaches below the surface by at least this
            Relief::Raised => Span {
                low: -REACH_OUT - 2.0 * self.tolerance.chord,
                high: self.relief,
            },
            Relief::Engraved => Span {
                low: -self.relief,
                high: 0.0,
            },
        }
    }

    /// How many cells of at most `longest` a length needs
    ///
    /// A texture that runs out has nothing left at its edges, so it needs a corner between them
    fn cells_along(&self, length: f64, longest: f64) -> f64 {
        let least = if self.fade > 0.0 { 2.0 } else { 1.0 };
        (length / longest - 1e-9).ceil().max(least)
    }

    /// How many cells of at most `longest` a map needs each way
    fn cells_in(&self, size: V2, longest: V2) -> Result<(usize, usize), DetailError> {
        let across = self.cells_along(size.x, longest.x);
        let up = self.cells_along(size.y, longest.y);
        let is_coarse = across * up <= MOST_CELLS;
        if !is_coarse {
            return Err(DetailErrorKind::TooFine.into());
        }
        Ok((across as usize, up as usize))
    }
}

/// The tool of a texture with the heights that it was made from
struct Cast {
    net: Net,
    made: TextureTool,
    /// How far the map stays off the surface at least
    margin: f64,
}

/// A map laid out on its surface
struct Layout {
    ground: Ground,
    size: V2,
    cells: Cells,
    scale: TextureScale,
}

impl Skin {
    /// Lays a map of a size on the skin, with the place in its middle. Also returns the skin that
    /// it reaches over
    fn lay_patch(
        &self,
        size: V2,
        heights: Span,
        o: &Settings,
    ) -> Result<(Self, Layout), DetailError> {
        let on = match self.neighbors() {
            Some(wide) => {
                let turn = wide.shape.turn;
                let tall = 0.5 * ((size.x * turn.x.y).abs() + (size.y * turn.y.y).abs());
                self.reaching(Span {
                    low: -tall,
                    high: tall,
                })
            }
            None => self.clone(),
        };
        let bends = on.base.bends(size, heights, o.tolerance)?;
        // the widest cells count
        let most = o.cell / bends.scale.widest();
        let longest = v2(most.min(bends.longest.x), most.min(bends.longest.y));
        let (across, up) = o.cells_in(size, longest)?;
        let layout = Layout {
            size,
            cells: Cells {
                across,
                up,
                copies: 1,
                closes: false,
                rise: Rise::Ends(Tips::default()),
                wide: on.base.row_widths(up, size.y),
            },
            scale: bends.scale,
            ground: Ground::Skin(on.base.clone()),
        };
        Ok((on, layout))
    }

    /// Lays copies of a map all the way around the axis
    fn lay_around(
        &self,
        copies: usize,
        heights: Span,
        o: &Settings,
    ) -> Result<(Self, Layout), DetailError> {
        let mut half = 0.5 * o.height;
        let on = self.reaching(Span {
            low: -half,
            high: half,
        });
        let k = on.turning()?;
        let (first, last) = (k.first(), k.last());
        for (end, s) in [(last, last.s), (first, -first.s)] {
            if end.is_tip() && (s - 0.5 * o.height).abs() <= TIP_MISS {
                half = s;
            }
        }
        if k.turn.y.x.abs() > 1e-9 {
            let place = on.place(v2(0.0, 0.0), 0.0);
            return Err(DetailErrorKind::Skin(SkinErrorKind::NoDirection).at(place));
        }
        // the curve ends at a tip where the map ends too
        let tips = Tips {
            low: first.is_tip() && (first.s + half).abs() <= TIP_ROUNDING,
            high: last.is_tip() && (last.s - half).abs() <= TIP_ROUNDING,
        };
        let lap = match k.lap {
            Some(lap) if o.height > lap + LEAST_GAP => {
                let room = Room::Length {
                    found: o.height,
                    most: lap + LEAST_GAP,
                };
                let end = k.place(0.0, half, 0.0);
                return Err(DetailErrorKind::OverlapsItself.at(end).with_room(room));
            }
            lap => lap.filter(|lap| o.height >= lap - LEAST_GAP),
        };
        let height = lap.unwrap_or(2.0 * half);
        let along = Span {
            low: -0.5 * height,
            high: 0.5 * height,
        };
        let bends = k.band_bends(along, heights, tips, o.tolerance)?;
        let size = v2(TAU * k.radius, height);
        let widest = o.cell / bends.scale.widest();
        let longest = v2(widest.min(bends.longest.x), o.cell.min(bends.longest.y));
        let (across, up) = o.cells_in(size, longest)?;
        let rise = if lap.is_some() {
            Rise::Closes
        } else if k.turn.y.y > 0.0 {
            Rise::Ends(tips)
        } else {
            Rise::Ends(Tips {
                low: tips.high,
                high: tips.low,
            })
        };
        let base = Base::Turned(Box::new(k));
        let layout = Layout {
            size,
            cells: Cells {
                across,
                up,
                copies,
                closes: true,
                rise,
                wide: base.row_widths(up, height),
            },
            scale: bends.scale,
            ground: Ground::Skin(base),
        };
        Ok((on, layout))
    }
}

impl Layout {
    fn cell(&self) -> V2 {
        v2(
            self.size.x / self.cells.across as f64,
            self.size.y / self.cells.up as f64,
        )
    }

    /// Lets the map run out towards its edges. Raised it gets lower there, and engraved higher
    fn run_out(&self, net: &mut Net, relief: Relief, o: &Settings) {
        let runs_out = o.fade > 0.0;
        if !runs_out {
            return;
        }
        for j in 0..=self.cells.up {
            for i in 0..self.cells.columns() {
                let share = (self.edge_gap(i, j, o.ends) / o.fade).min(1.0);
                let height = &mut net.heights[self.cells.point(i, j)];
                *height = match relief {
                    Relief::Raised => *height * share,
                    Relief::Engraved => 1.0 - (1.0 - *height) * share,
                };
            }
        }
    }

    /// Makes the tool that puts a map on a part whose facets lie up to `sag` from the surface
    fn cast(
        &self,
        map: &HeightMap,
        sag: f64,
        relief: Relief,
        o: &Settings,
    ) -> Result<Cast, DetailError> {
        if relief == Relief::Raised && !o.ends.are_inside() {
            let half = 0.5 * self.size.y;
            let y = if o.ends.low == TextureEnd::Open {
                -half
            } else {
                half
            };
            return Err(DetailErrorKind::OffFace.at(self.ground.middle(y)));
        }
        // cells and the triangles that they join into lie off a round surface
        let bent = if self.ground.is_flat() {
            0.0
        } else {
            2.0 * o.tolerance.chord
        };
        let margin = sag + REACH_OUT + bent;
        let shows = o.relief > margin + SPECK;
        if !shows {
            let room = Room::Depth {
                found: o.relief,
                least: margin + SPECK,
            };
            return Err(DetailError::from(DetailErrorKind::BadDepth).with_room(room));
        }
        let mut net = Net::new(map, self.cells.clone());
        self.run_out(&mut net, relief, o);
        let deep = o.relief - margin;
        for h in &mut net.heights {
            *h = match relief {
                Relief::Raised => margin + *h * deep,
                Relief::Engraved => *h * deep - o.relief,
            };
        }
        let made = self.tool(net.clone(), margin, relief, o)?;
        Ok(Cast { net, made, margin })
    }

    /// Joins a part and the tool, and looks whether that met more than the surface or less
    fn put_on(
        &self,
        part: &Solid,
        Cast { net, made, margin }: Cast,
        relief: Relief,
        o: &Settings,
        is_surface: impl Fn([V3; 3]) -> bool,
    ) -> Result<Texture, DetailError> {
        let (solid, textured) = self.joined(part, &made, relief, o, is_surface)?;
        let of = &solid.faces().of;
        let triangles = of.iter().filter(|&&f| f == textured).count();
        if triangles > o.most_triangles {
            let room = Room::Triangles {
                found: triangles,
                most: o.most_triangles,
            };
            return Err(DetailError::from(DetailErrorKind::TooFine).with_room(room));
        }
        Ok(Texture {
            solid,
            cell: self.cell(),
            scale: self.scale,
            triangles,
            margin,
            overhang: made.overhang,
            shape: TextureShape {
                net,
                cell: self.cell(),
                overhang: made.overhang,
            },
        })
    }

    /// The part with the tool, and the number of the textured face
    fn joined(
        &self,
        part: &Solid,
        made: &TextureTool,
        relief: Relief,
        o: &Settings,
        is_surface: impl Fn([V3; 3]) -> bool,
    ) -> Result<(Solid, FaceNumber), DetailError> {
        let TextureTool {
            tool, end_faces, ..
        } = made;
        let is_whole = o.ends.are_inside();
        let floor = if is_whole { Floor::Whole } else { Floor::Open };
        let (solid, textured) = match relief {
            Relief::Raised => (tool.raise(part)?, END_FACE),
            Relief::Engraved => (tool.engrave(part, floor)?, START_FACE),
        };
        if is_whole {
            tool.check_way(part, is_surface, |_| false)?;
        } else {
            made.open.check(tool, part, &solid, is_surface)?;
        }
        // the part has to end before an open end does
        let ends = faces_behind(end_faces, part);
        if solid.area_of_faces(&ends) > LEAST_AREA {
            let end = || self.ground.middle(0.5 * self.size.y);
            let place = solid.spot_on(&ends).unwrap_or_else(end);
            return Err(DetailErrorKind::OffFace.at(place));
        }
        let textured = textured.behind(part);
        let solid = if made.has_rim {
            solid.without_last_face(textured)
        } else {
            solid
        };
        Ok((solid, textured))
    }
}

impl Solid {
    /// Gives the triangles of the last face to another one
    fn without_last_face(self, to: FaceNumber) -> Self {
        let mut faces = self.faces().clone();
        let last = faces.surfaces.len() - 1;
        let of = faces.of.map(|&f| if f.index() == last { to } else { f });
        faces = faces.with_numbers(of).without_numbers_from(last);
        self.with_faces(faces)
    }

    /// Raises a height map from a surface
    ///
    /// The map stands upright on the skin, and a 1 in it reaches `relief` over the surface. The
    /// textured face gets [`END_FACE`] and the edges [`FaceNumber::wall`], counted behind the faces
    /// of the part. Works on flat faces and on all that [`skin_at`](Self::skin_at) finds. All the
    /// way around, and beyond the ends of a cylinder or a bulging face, it goes over smooth
    /// neighbors
    pub fn raised_texture(
        &self,
        map: &HeightMap,
        on: &Skin,
        options: TextureOptions,
        tolerance: Tolerance,
    ) -> Result<Texture, DetailError> {
        self.textured(map, on, options, tolerance, Relief::Raised)
    }

    /// Engraves a height map into a surface
    ///
    /// A 0 in it reaches the depth `relief`, and a 1 stays just below the surface. The textured
    /// face gets [`START_FACE`], counted behind the faces of the part. A texture that comes out on
    /// another side is refused
    pub fn engraved_texture(
        &self,
        map: &HeightMap,
        on: &Skin,
        options: TextureOptions,
        tolerance: Tolerance,
    ) -> Result<Texture, DetailError> {
        self.textured(map, on, options, tolerance, Relief::Engraved)
    }

    fn textured(
        &self,
        map: &HeightMap,
        on: &Skin,
        options: TextureOptions,
        tolerance: Tolerance,
        relief: Relief,
    ) -> Result<Texture, DetailError> {
        let o = Settings::new(&options, tolerance)?;
        let heights = o.heights(relief);
        let (on, layout) = match options.span {
            TextureSpan::Width(w) => on.lay_patch(v2(w, o.height), heights, &o)?,
            TextureSpan::Around(copies) => on.lay_around(copies, heights, &o)?,
        };
        let cast = layout.cast(map, on.sag, relief, &o)?;
        layout.put_on(self, cast, relief, &o, |t| on.is_near(t))
    }
}
