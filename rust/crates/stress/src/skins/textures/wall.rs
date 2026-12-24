//! Pieces and bands of texture on the walls that drawings go on

use std::f64::consts::TAU;

use bloodcad_kernel::trig::{cos, sin, sin_cos};
use bloodcad_kernel::{
    Affine2, DetailError, Direction, Skin, Texture, TextureEnd, TextureOptions, TextureSpan,
    Tolerance, V2, v2,
};

use super::super::{Host, SkinVerdict, Wall};
use super::{LaidTexture, Probes, Relief, Unlaid, Waves, checked, refused};
use crate::dice::Dice;

/// A texture on a wall
pub(super) struct WallTexture {
    wall: Wall,
    laid: LaidTexture,
    waves: Waves,
    /// From the map to the up direction of the wall
    turned: Affine2,
    size: V2,
    copies: usize,
    is_band: bool,
    dice: Dice,
    what: String,
}

impl WallTexture {
    /// A texture that stays on the wall
    pub(super) fn new(host: Host, is_band: bool, seed: u64) -> Result<Self, Unlaid> {
        let mut d = Dice::new(seed);
        let wall = Wall::new(host, &mut d).map_err(Unlaid::no_case)?;
        let waves = Waves::new(&mut d);
        let map = waves.map().map_err(Unlaid::no_case)?;
        let relief = d.between(0.2, 0.8) * wall.thickness;
        let way = if d.one_in(2) {
            Relief::Raised
        } else {
            Relief::Engraved
        };
        let angle = if is_band {
            if d.one_in(2) { 0.0 } else { 180.0 }
        } else {
            d.between(0.0, 360.0)
        };
        // all of the map lies within reach of the place
        let shape = d.between(0.3, 1.27);
        let size = if is_band {
            v2(TAU * wall.radius, d.between(0.5, 1.9) * wall.reach)
        } else {
            v2(1.9 * wall.reach * cos(shape), 1.9 * wall.reach * sin(shape))
        };
        let copies = 1 + d.row(5);
        let cell = d.between(0.02, 0.06) * wall.reach;
        let chord = d.between(0.005, 0.05);
        let tolerance = Tolerance::new(chord, 8.0).map_err(Unlaid::no_case)?;
        let fade = if d.one_in(2) {
            0.0
        } else {
            d.between(0.05, 0.4) * size.x.min(size.y)
        };
        let span = if is_band {
            TextureSpan::Around(copies)
        } else {
            TextureSpan::Width(size.x)
        };
        let options = TextureOptions {
            relief,
            cell,
            fade,
            most_triangles: 1_000_000,
            ..TextureOptions::new(span, size.y)
        };
        let what = format!(
            "{way:?} {options:?}, turned by {angle}, chord {chord}, on a radius of {}, tube {}, side {}, lean {}, wall {}",
            wall.radius, wall.tube, wall.side, wall.lean, wall.thickness
        );
        // the map stands on the surface at an angle to the up direction of the wall
        let turned = Affine2::turn(angle);
        let on = turned_skin(&wall, turned).map_err(Unlaid::NoSkin)?;
        Ok(Self {
            laid: LaidTexture {
                part: wall.part.clone(),
                map,
                on,
                relief: way,
                options,
                tolerance,
                chord,
            },
            wall,
            waves,
            turned,
            size,
            copies,
            is_band,
            dice: d,
            what,
        })
    }

    /// A texture that may also reach past the wall, with ends of any kind
    pub(super) fn anywhere(host: Host, is_band: bool, seed: u64) -> Result<LaidTexture, Unlaid> {
        let Self {
            mut laid,
            dice: mut d,
            ..
        } = Self::new(host, is_band, seed)?;
        laid.options.height *= d.between(0.8, 1.6);
        let mut end = || {
            if d.one_in(3) {
                TextureEnd::Open
            } else {
                TextureEnd::Inside
            }
        };
        laid.options.low = end();
        laid.options.high = end();
        Ok(laid)
    }

    /// How far a place of the map is from the nearest edge where it ends
    fn edge_gap(&self, x: f64, y: f64) -> f64 {
        let across = if self.is_band {
            f64::INFINITY
        } else {
            x.min(1.0 - x) * self.size.x
        };
        (y.min(1.0 - y) * self.size.y).min(across)
    }

    /// The height over the surface that the texture has at a place of its map
    fn height(&self, t: &Texture, x: f64, y: f64) -> f64 {
        let near = self.edge_gap(x, y);
        let fade = self.laid.options.fade;
        let runs_out = fade > 0.0;
        let share = if runs_out {
            (near / fade).min(1.0)
        } else {
            1.0
        };
        let x = if self.is_band {
            self.copies as f64 * x
        } else {
            x
        };
        let value = self.waves.at(x, y);
        let value = match self.laid.relief {
            Relief::Raised => value * share,
            Relief::Engraved => 1.0 - (1.0 - value) * share,
        };
        self.laid.height(t, value) + self.lift(t, near)
    }

    /// How much a texture that runs out moves towards the surface, and through it, close to its edge
    fn lift(&self, t: &Texture, near: f64) -> f64 {
        let fade = self.laid.options.fade;
        let runs_out = fade > 0.0;
        if !runs_out {
            return 0.0;
        }
        let run = fade.max(t.cell.x).max(t.cell.y);
        // past the surface there is nothing left of it, which the slack of the integral allows for
        let lift = 2.0 * t.margin * (1.0 - near / run).max(0.0);
        match self.laid.relief {
            Relief::Raised => -lift,
            Relief::Engraved => lift,
        }
    }

    /// What stands over 1 mm² of the map up to a height, at a place of the wall
    fn over(&self, at: V2, height: f64) -> f64 {
        let Wall {
            host,
            radius,
            lean,
            side,
            ..
        } = self.wall;
        match host {
            Host::Bulge => self.wall.column(at.y, height),
            Host::Tube => height + side * height * height / (2.0 * radius),
            Host::Funnel => {
                let (s, c) = sin_cos(lean);
                // a patch lies on the unrolled cone, and a band runs around the axis
                if self.is_band {
                    (height * (radius - at.y * s) + side * c * height * height / 2.0) / radius
                } else {
                    let far = (at - v2(0.0, radius / s)).len();
                    height + side * height * height * c / (2.0 * far * s)
                }
            }
            Host::Shell => {
                let other = radius + side * height;
                let grown = side * (other * other * other - radius * radius * radius)
                    / (3.0 * radius * radius);
                let far = at.len() / radius;
                let share = if self.is_band {
                    cos(at.y / radius)
                } else if far > 1e-9 {
                    sin(far) / far
                } else {
                    1.0
                };
                grown * share
            }
        }
    }

    /// Compares what the texture takes with an integral over its map
    pub(super) fn judge(mut self) -> SkinVerdict {
        const PLACES: u32 = 150;
        let what = &self.what;
        let t = match self.laid.made() {
            Ok(t) => t,
            Err(e) => return refused(e, what),
        };
        let share = |i: u32| (f64::from(i) + 0.5) / f64::from(PLACES);
        let mut sum = 0.0;
        for i in 0..PLACES {
            for j in 0..PLACES {
                let (x, y) = (share(i), share(j));
                let p = v2((x - 0.5) * self.size.x, (y - 0.5) * self.size.y);
                sum += self.over(self.turned.vector(p), self.height(&t, x, y));
            }
        }
        let area = self.size.x * self.size.y;
        let relief = self.laid.options.relief;
        let chord = self.laid.chord;
        let slack = area
            * (2.0 * chord + 0.012 + 0.02 * relief)
            * (1.0 + relief / self.wall.radius.min(self.wall.tube));
        let wanted = sum * area / f64::from(PLACES * PLACES);
        let mut v = checked(&self.wall.part, &t, wanted, slack, what);
        // the skin of a cone or of a ball lays other pictures than a band gets
        if !self.is_band || matches!(self.wall.host, Host::Tube | Host::Bulge) {
            let probes = Probes {
                size: self.size,
                reach: 0.08 * relief + 2.0 * chord,
                edge: 0.02,
            };
            let mut d = self.dice.clone();
            let height = |x: f64, y: f64| self.height(&t, x, y);
            let faults = probes.look(&t, &self.laid.on, &mut d, what, height);
            v.faults.extend(faults);
            self.dice = d;
        }
        v
    }
}

/// The skin at the place of a wall, with its up direction turned
fn turned_skin(wall: &Wall, turned: Affine2) -> Result<Skin, DetailError> {
    let flat = wall.part.skin_at(wall.at, wall.up)?;
    let tip = flat.place(turned.vector(v2(0.0, 0.01)), 0.0);
    let up = Direction::new(tip - flat.place(v2(0.0, 0.0), 0.0))?;
    Ok(wall.part.skin_at(wall.at, up)?)
}
