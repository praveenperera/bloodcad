//! One view of a sheet: its place, its scale and its pixels

mod annotate;
mod marks;
mod outline;

use bloodcad_kernel::{Color, V3, check_budget, v3};

use crate::camera::{Axis, Camera, Cut, View, rounding};
use crate::error::SheetError;
use crate::ink::{FINE, Ink, Line};
use crate::layer::{Blade, Layer, Owner, Seen, Spare, Tally};
use crate::paint::{self, INK, INSIDE, PAPER, PROBLEM, brightness, shaded};
use crate::part::{Look, Paint};
use crate::picture::{Picture, mixed, rgb};
use crate::raster::Patch;
use crate::scene::Scene;

/// A view with its size and its scale, before it has a place on a sheet
#[derive(Clone, Debug)]
pub(crate) struct Frame {
    pub view: View,
    pub camera: Camera,
    pub width: usize,
    pub height: usize,
    /// Pixels per mm
    pub scale: f64,
    /// Whether it has a larger scale than the other straight views
    pub enlarged: bool,
    /// The pixel where `middle` shows
    pub center: [f64; 2],
    /// The middle of what is seen, as the camera sees it
    pub middle: V3,
    /// Width of one dot of the letters in pixels
    pub size: usize,
    /// Room for the upright ruler in pixels
    pub ruler: f64,
}

/// Where a view is on a finished sheet, to find a place of the part in the picture
#[derive(Clone, Debug)]
pub struct Pane {
    left: usize,
    top: usize,
    pub(crate) frame: Frame,
}

impl Pane {
    pub(crate) fn new(left: usize, top: usize, frame: Frame) -> Self {
        Self { left, top, frame }
    }

    /// What it shows
    pub fn view(&self) -> View {
        self.frame.view
    }

    /// Its left border in pixels
    pub fn left(&self) -> usize {
        self.left
    }

    /// Its upper border in pixels
    pub fn top(&self) -> usize {
        self.top
    }

    /// Its width in pixels
    pub fn width(&self) -> usize {
        self.frame.width
    }

    /// Its height in pixels
    pub fn height(&self) -> usize {
        self.frame.height
    }

    /// Pixels per mm
    pub fn scale(&self) -> f64 {
        self.frame.scale
    }

    /// Whether it has a larger scale than the other straight views
    pub fn is_enlarged(&self) -> bool {
        self.frame.enlarged
    }

    /// Where a point of the part shows on the sheet, in pixels from the left and the top
    pub fn pixel_of(&self, p: V3) -> [f64; 2] {
        let [x, y] = self.frame.inside(p);
        [self.left as f64 + x, self.top as f64 + y]
    }
}

/// A drawn view, and how many of its samples lie within a patch that shows the inner side of a
/// surface
pub(crate) struct Drawn {
    pub picture: Picture,
    pub inner: usize,
}

/// The nearest surfaces of a view, before they become pixels
pub(crate) struct Surfaces {
    pub solid: Layer,
    /// See-through parts, if there are any
    glass: Option<Layer>,
    /// The color of each triangle, over all parts
    colors: Vec<Color>,
    /// The points of each part on the sample grid
    seen: Vec<Vec<V3>>,
    /// The cut on the sample grid
    blade: Option<Blade>,
    /// How far a surface may stand in front of an edge that is seen, in mm
    beside: f64,
}

impl Frame {
    /// Where a point shows, in pixels from the left and the top
    fn inside(&self, p: V3) -> [f64; 2] {
        let s = self.camera.see(p);
        [
            self.center[0] + (s.x - self.middle.x) * self.scale,
            self.center[1] - (s.y - self.middle.y) * self.scale,
        ]
    }

    /// A point on the sample grid, with its height toward the viewer in mm
    fn sample(&self, p: V3) -> V3 {
        let [x, y] = self.inside(p);
        v3(x * FINE as f64, y * FINE as f64, self.camera.see(p).z)
    }

    fn blade(&self, c: Cut, slack: f64) -> Blade {
        // the distance past the plane is linear on the sample grid, so three steps give its slopes
        let per_mm = self.scale * FINE as f64;
        let a = c.away.dot(self.camera.right) / per_mm;
        let b = -c.away.dot(self.camera.up) / per_mm;
        let along = c.away.dot(self.camera.toward);
        let o = self.sample(c.through);
        Blade {
            a,
            b,
            c: along,
            d: -(a * o.x + b * o.y + along * o.z),
            slack,
        }
    }

    /// Draws everything but the names and rulers
    pub fn draw(&self, s: &Scene, spare: &mut Spare) -> Result<Drawn, SheetError> {
        let surfaces = self.surfaces(s, spare)?;
        let Surfaces { solid, glass, .. } = &surfaces;
        let mut ink = spare.ink(solid);
        for (part, seen) in s.parts.iter().zip(&surfaces.seen) {
            check_budget()?;
            self.outline(part, seen, &surfaces, &mut ink);
        }
        let over: Vec<&Layer> = [solid].into_iter().chain(glass).collect();
        ink.clear_crowds(&over);
        let drawn = self.finish(s, &surfaces, &ink);
        spare.give_back([surfaces.solid].into_iter().chain(surfaces.glass), ink);
        Ok(drawn)
    }

    /// Finds the nearest surface at every sample
    pub fn surfaces(&self, s: &Scene, spare: &mut Spare) -> Result<Surfaces, SheetError> {
        let (width, height) = (self.width * FINE, self.height * FINE);
        let cut = self.view.cut();
        let slack = rounding(s.bounds, self.camera.toward);
        let mut out = Surfaces {
            blade: cut.map(|c| self.blade(c, rounding(s.bounds, c.away))),
            solid: spare.layer(width, height),
            glass: s.has_glass().then(|| spare.layer(width, height)),
            colors: Vec::new(),
            seen: Vec::with_capacity(s.parts.len()),
            // an edge is a line without width, so the surface beside it may stand in front by its
            // slope
            beside: 2.0 * slack + 1.0 / (self.scale * FINE as f64),
        };
        for (i, p) in s.parts.iter().enumerate() {
            check_budget()?;
            let places: Vec<V3> = p.mesh.points.iter().map(|&q| self.sample(q)).collect();
            self.color_triangles(s, i, &mut out.colors);
            let layer = match (p.look, &mut out.glass) {
                (Look::SeeThrough, Some(glass)) => glass,
                _ => &mut out.solid,
            };
            let patches = p.mesh.corners.iter().zip(s.first[i]..);
            let patches = patches.filter_map(|(t, number)| {
                let corners = t.map(|c| places[c as usize]);
                Some((Patch::of(corners, width, height)?, number))
            });
            if let Some(blade) = &out.blade {
                let mut tally = Tally::over(&places, width, height);
                for (patch, number) in patches {
                    layer.draw_cut(&patch, number, slack, blade, &mut tally);
                }
                out.solid.close_cut(blade, &tally, i, slack);
            } else {
                for (patch, number) in patches {
                    layer.draw(&patch, number, slack);
                }
            }
            out.seen.push(places);
        }
        Ok(out)
    }

    /// Adds the color of each triangle of a part, as it looks from here
    fn color_triangles(&self, s: &Scene, part: usize, colors: &mut Vec<Color>) {
        let p = &s.parts[part];
        let usual = s.color(part);
        let marks = p.paint.iter().zip(&p.own).zip(&p.mesh.normals);
        colors.extend(marks.map(|((paint, own), &normal)| {
            // marks keep their color, whatever way they face
            let (base, least) = match paint {
                Paint::Plain => (own.unwrap_or(usual), 0.0),
                Paint::Overhang => (paint::HANGING, 0.75),
                Paint::Chosen => (paint::CHOSEN, 0.75),
            };
            let lit = brightness(self.camera.see(normal));
            shaded(base, least + (1.0 - least) * lit)
        }));
    }

    /// Mixes samples into pixels and adds soft shade in corners
    fn finish(&self, s: &Scene, surfaces: &Surfaces, ink: &Ink) -> Drawn {
        let Surfaces {
            solid,
            glass,
            colors,
            ..
        } = surfaces;
        let mut picture = Picture::blank(self.width, self.height, PAPER);
        self.draw_paper(&mut picture, s.bed);
        // with several parts, the hatching has to show whose material it is
        let hatch = if s.parts.len() > 1 { 9 } else { 4 };
        let marks = self.overlap_marks(s);
        let in_front = |i: usize| glass.as_ref().filter(|g| g.depth[i] > solid.depth[i]);
        for y in 0..self.height {
            for (x, pixel) in picture.row_mut(y).iter_mut().enumerate() {
                let [red, green, blue] = *pixel;
                let paper = rgb(red, green, blue);
                let shade = solid.shade(x, y, self.scale);
                let color_at = |u: usize, v: usize| {
                    let i = v * solid.width + u;
                    let mut c = match solid.owner[i].seen() {
                        Seen::Nothing => paper,
                        Seen::Outside(t) => colors[t],
                        Seen::Inside => INSIDE,
                        Seen::Shared => PROBLEM,
                        Seen::CutFace(part) => {
                            // hatching runs the other way in every second part
                            let along = if part % 2 == 0 { v } else { solid.height - v };
                            if (u + along) % 27 < hatch {
                                shaded(s.color(part), 0.62)
                            } else {
                                paint::CUT
                            }
                        }
                    };
                    if shade < 1.0 && solid.owner[i] != Owner::NOTHING {
                        c = shaded(c, shade);
                    }
                    if let Some(glass) = in_front(i) {
                        let color = match glass.owner[i].seen() {
                            Seen::Outside(t) => colors[t],
                            _ => INSIDE,
                        };
                        c = mixed(c, color, 0.34);
                    }
                    match ink.line[i] {
                        Line::None => c,
                        Line::Faint => mixed(c, INK, 0.3),
                        Line::Crease => mixed(c, INK, 0.85),
                        Line::Outline => mixed(c, INK, 0.95),
                        Line::Torn => PROBLEM,
                    }
                };
                let (left, top) = (x * FINE, y * FINE);
                let first = solid.owner[top * solid.width + left];
                let is_alike = !matches!(first.seen(), Seen::CutFace(_))
                    && (top..top + FINE).all(|v| {
                        let start = v * solid.width + left;
                        (start..start + FINE).all(|i| {
                            solid.owner[i] == first
                                && ink.line[i] == Line::None
                                && in_front(i).is_none()
                        })
                    });
                let mut c = if is_alike {
                    // most pixels show one thing only, and the mean of equal colors is that color
                    color_at(left, top)
                } else {
                    let mut sums = [0_u32; 3];
                    for v in top..top + FINE {
                        for u in left..left + FINE {
                            let c = color_at(u, v);
                            for (sum, part) in sums.iter_mut().zip([c.red, c.green, c.blue]) {
                                *sum += u32::from(part);
                            }
                        }
                    }
                    const SAMPLES: u32 = (FINE * FINE) as u32;
                    let [red, green, blue] = sums.map(|n| ((n + SAMPLES / 2) / SAMPLES) as u8);
                    rgb(red, green, blue)
                };
                if marks.as_ref().is_some_and(|m| m[y * self.width + x]) {
                    c = mixed(c, PROBLEM, 0.6);
                }
                *pixel = [c.red, c.green, c.blue];
            }
        }
        let inner = solid.turned() + glass.as_ref().map_or(0, Layer::turned);
        Drawn { picture, inner }
    }

    /// The two rulers, if both directions of the picture run along an axis
    fn rulers(&self) -> Option<[Ruler; 2]> {
        let ruler = |along: V3, level: bool| {
            Some(Ruler {
                axis: Axis::along(along)?,
                along,
                level,
            })
        };
        Some([
            ruler(self.camera.right, true)?,
            ruler(self.camera.up, false)?,
        ])
    }
}

/// A ruler below or beside a view
#[derive(Clone, Copy)]
struct Ruler {
    axis: Axis,
    along: V3,
    /// Whether it runs from left to right
    level: bool,
}

impl Layer {
    /// How much light reaches a pixel, from places that stand in front of it on both sides or one
    ///
    /// It tells a pocket from a boss, which look alike from straight above
    fn shade(&self, x: usize, y: usize, scale: f64) -> f64 {
        const FAR_BEHIND: f64 = -1e12;
        /// Steps of a pixel to look at, one on each side of the place
        const WAYS: [[isize; 2]; 4] = [[1, 0], [0, 1], [1, 1], [1, -1]];
        let (u, v) = (x * FINE + FINE / 2, y * FINE + FINE / 2);
        let here = self.depth[v * self.width + u];
        if here == f64::NEG_INFINITY {
            return 1.0;
        }
        let height_at = |du: isize, dv: isize| {
            let place = u.checked_add_signed(du).zip(v.checked_add_signed(dv));
            match place {
                Some((u, v)) if u < self.width && v < self.height => {
                    self.depth[v * self.width + u].max(FAR_BEHIND)
                }
                _ => FAR_BEHIND,
            }
        };
        let mut sum = 0.0;
        for r in [1, 2, 3, 4, 6, 8] {
            let most = 1.5 * r as f64;
            for way in WAYS {
                let [du, dv] = way.map(|d| d * r * FINE as isize);
                let rise = |z: f64| ((z - here) * scale).clamp(-most, most);
                sum += (rise(height_at(du, dv)) + rise(height_at(-du, -dv))).max(0.0) / most;
            }
        }
        1.0 - f64::min(sum / 24.0 * 0.5, 0.35)
    }
}
