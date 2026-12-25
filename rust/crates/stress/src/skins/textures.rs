//! Random textures on walls, on whole turned faces and on free surfaces, judged by integrals and by probes

mod free;
mod wall;
mod whole;

use std::f64::consts::TAU;

use feruscad_kernel::trig::{cos, sin};
use feruscad_kernel::{
    DetailError, DetailErrorKind, FreeSkin, HeightMap, HeightMapError, Skin, Solid, Texture,
    TextureOptions, Tolerance, V2, v2,
};

use super::{Host, SkinVerdict, check_file};
use crate::dice::Dice;
use free::FreeTexture;
use wall::WallTexture;
use whole::WholeTexture;

pub use free::FreeWall;

/// What gets a texture
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextureRun {
    /// A piece of a wall
    Patch(Host),
    /// A band around a wall
    Band(Host),
    /// All of a turned face from end to end
    Whole(Turning),
    /// A piece of the wall along a free surface, or a band around it
    Free(FreeWall),
}

/// A turned part whose face is textured from end to end
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turning {
    /// An engraved texture goes on past both ends
    Vase,
    /// The texture ends where the part does, or at a groove
    Flush,
    /// A vase with a hollow of straight pieces
    Bowl,
    /// A vase with a pointed hollow
    Funnel,
    /// A closed shape from tip to tip
    Pod,
    /// A closed curve around the axis
    Ring,
}

impl TextureRun {
    /// All of them
    pub const ALL: [Self; 18] = [
        Self::Patch(Host::Tube),
        Self::Patch(Host::Funnel),
        Self::Patch(Host::Shell),
        Self::Patch(Host::Bulge),
        Self::Band(Host::Tube),
        Self::Band(Host::Funnel),
        Self::Band(Host::Shell),
        Self::Band(Host::Bulge),
        Self::Whole(Turning::Vase),
        Self::Whole(Turning::Flush),
        Self::Whole(Turning::Bowl),
        Self::Whole(Turning::Funnel),
        Self::Whole(Turning::Pod),
        Self::Whole(Turning::Ring),
        Self::Free(FreeWall::Shade),
        Self::Free(FreeWall::Sheet),
        Self::Free(FreeWall::Pipe),
        Self::Free(FreeWall::Pulled),
    ];

    /// The word for it on the command line
    pub fn name(self) -> &'static str {
        match self {
            Self::Patch(Host::Tube) => "tube-patch",
            Self::Patch(Host::Funnel) => "funnel-patch",
            Self::Patch(Host::Shell) => "shell-patch",
            Self::Patch(Host::Bulge) => "bulge-patch",
            Self::Band(Host::Tube) => "tube-band",
            Self::Band(Host::Funnel) => "funnel-band",
            Self::Band(Host::Shell) => "shell-band",
            Self::Band(Host::Bulge) => "bulge-band",
            Self::Whole(Turning::Vase) => "vase",
            Self::Whole(Turning::Flush) => "flush",
            Self::Whole(Turning::Bowl) => "bowl",
            Self::Whole(Turning::Funnel) => "funnel",
            Self::Whole(Turning::Pod) => "pod",
            Self::Whole(Turning::Ring) => "ring",
            Self::Free(FreeWall::Shade) => "free-shade",
            Self::Free(FreeWall::Sheet) => "free-sheet",
            Self::Free(FreeWall::Pipe) => "free-pipe",
            Self::Free(FreeWall::Pulled) => "free-pulled",
        }
    }

    /// Makes the case of a seed and judges it
    pub fn judge(self, seed: u64) -> SkinVerdict {
        let judged = match self {
            Self::Patch(host) => WallTexture::new(host, false, seed).map(WallTexture::judge),
            Self::Band(host) => WallTexture::new(host, true, seed).map(WallTexture::judge),
            Self::Whole(turning) => WholeTexture::new(turning, seed).map(WholeTexture::judge),
            Self::Free(wall) => FreeTexture::new(wall, seed).map(FreeTexture::judge),
        };
        match judged {
            Ok(v) => v,
            Err(Unlaid::NoCase) => SkinVerdict::default(),
            Err(Unlaid::NoSkin(e)) => SkinVerdict {
                faults: vec![format!("no skin: {e}")],
                refused: Some(e),
                is_built: false,
            },
        }
    }

    /// The texture of a seed. On a wall it may also leave the wall, with ends of any kind
    ///
    /// There is nothing where the part does not come out
    pub fn anywhere(self, seed: u64) -> Option<Result<LaidTexture, DetailError>> {
        let laid = match self {
            Self::Patch(host) => WallTexture::anywhere(host, false, seed),
            Self::Band(host) => WallTexture::anywhere(host, true, seed),
            Self::Whole(turning) => WholeTexture::new(turning, seed).map(WholeTexture::into_laid),
            Self::Free(wall) => FreeTexture::anywhere(wall, seed),
        };
        match laid {
            Ok(laid) => Some(Ok(laid)),
            Err(Unlaid::NoCase) => None,
            Err(Unlaid::NoSkin(e)) => Some(Err(e)),
        }
    }
}

/// Why a seed has no texture
enum Unlaid {
    /// The part does not come out, which says nothing about textures
    NoCase,
    /// The place has no skin, which it always should
    NoSkin(DetailError),
}

impl Unlaid {
    /// Drops why a part does not come out
    fn no_case<E>(_: E) -> Self {
        Self::NoCase
    }
}

/// Which way a texture goes from its surface
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Relief {
    /// Out of it
    Raised,
    /// Into it
    Engraved,
}

/// Where a map lies on a part
#[derive(Clone, Debug)]
enum Site {
    /// On a face that the part knows
    Face(Box<Skin>),
    /// On a free surface, which the part does not know
    Free(Box<FreeSkin>),
}

/// A map on its way onto a part
#[derive(Clone, Debug)]
pub struct LaidTexture {
    /// The part
    pub part: Solid,
    map: HeightMap,
    on: Site,
    relief: Relief,
    options: TextureOptions,
    tolerance: Tolerance,
    /// That of the tolerance, in mm
    chord: f64,
}

impl LaidTexture {
    /// The part with the texture
    pub fn made(&self) -> Result<Texture, DetailError> {
        let (map, o, tolerance) = (&self.map, self.options, self.tolerance);
        let part = &self.part;
        match (&self.on, self.relief) {
            (Site::Face(on), Relief::Raised) => part.raised_texture(map, on, o, tolerance),
            (Site::Face(on), Relief::Engraved) => part.engraved_texture(map, on, o, tolerance),
            (Site::Free(on), Relief::Raised) => part.raised_free_texture(map, on, o, tolerance),
            (Site::Free(on), Relief::Engraved) => part.engraved_free_texture(map, on, o, tolerance),
        }
    }

    /// The height over the surface that a texture has where the map has a value
    fn height(&self, t: &Texture, value: f64) -> f64 {
        let (relief, deep) = (self.options.relief, self.options.relief - t.margin);
        match self.relief {
            Relief::Raised => t.margin + value * deep,
            Relief::Engraved => value * deep - relief,
        }
    }
}

/// A smooth map from its left and its lower edge, both 0 to 1. It fits itself on all edges
#[derive(Clone, Copy, Debug)]
struct Waves {
    across: f64,
    up: f64,
    both: f64,
    first: f64,
    second: f64,
}

impl Waves {
    fn new(d: &mut Dice) -> Self {
        Self {
            across: d.between(0.05, 0.25),
            up: d.between(0.05, 0.25),
            both: d.between(0.0, 0.1),
            first: d.between(0.0, TAU),
            second: d.between(0.0, TAU),
        }
    }

    fn at(&self, x: f64, y: f64) -> f64 {
        let (u, v) = (TAU * x + self.first, TAU * y + self.second);
        0.45 + self.across * sin(u) + self.up * cos(v) - self.both * sin(u) * sin(v)
    }

    fn map(&self) -> Result<HeightMap, HeightMapError> {
        const SIDE: u32 = 96;
        let middle = |i: u32| (f64::from(i) + 0.5) / f64::from(SIDE);
        let row = |r: u32| -> Vec<f64> {
            (0..SIDE)
                .map(|c| self.at(middle(c), 1.0 - middle(r)))
                .collect()
        };
        HeightMap::new(&(0..SIDE).map(row).collect::<Vec<_>>())
    }
}

/// How much a texture that runs out moves towards the surface, and through it, close to its edge
fn lift(laid: &LaidTexture, t: &Texture, near: f64) -> f64 {
    let fade = laid.options.fade;
    let runs_out = fade > 0.0;
    if !runs_out {
        return 0.0;
    }
    let run = fade.max(t.cell.x).max(t.cell.y);
    // past the surface there is nothing left of it, which the slack of the integral allows for
    let lift = 2.0 * t.margin * (1.0 - near / run).max(0.0);
    match laid.relief {
        Relief::Raised => -lift,
        Relief::Engraved => lift,
    }
}

/// Looks at the file of a texture, and compares the space that it takes with an integral
fn checked(part: &Solid, t: &Texture, wanted: f64, slack: f64, what: &str) -> SkinVerdict {
    let mut v = SkinVerdict::default();
    let taken = t.solid.volume() - part.volume();
    if (taken - wanted).abs() > slack {
        v.faults.push(format!(
            "{what} takes {taken} mm3 and not {wanted}, with a slack of {slack}"
        ));
    }
    if t.solid.euler() != part.euler() || t.solid.shell_count() != part.shell_count() {
        v.faults.push(format!("{what} has a hole or a scrap"));
    }
    match check_file(&t.solid) {
        Ok(()) => v.is_built = true,
        Err(why) => v.faults.push(format!("{what} {why}")),
    }
    v
}

/// A refused texture. Only a relief that is no higher than the margin is one for a good reason
fn refused(e: DetailError, what: &str) -> SkinVerdict {
    let faults = if e.kind == DetailErrorKind::BadDepth {
        Vec::new()
    } else {
        vec![format!("{what} fails with {e}")]
    };
    SkinVerdict {
        faults,
        refused: Some(e),
        is_built: false,
    }
}

/// Random places of a map, and how close to the surface of the texture they have to be
struct Probes {
    size: V2,
    /// How far off the material may end
    reach: f64,
    /// The share of the map that no probe comes close to, at its lower and its upper end
    edge: f64,
}

impl Probes {
    /// Looks whether the material ends at the right height over random places of the map
    ///
    /// Only the averages over a cell and the facets keep it from being exact, and those are much less
    /// than the ups and downs
    fn look(
        &self,
        t: &Texture,
        on: &Skin,
        d: &mut Dice,
        what: &str,
        height: impl Fn(f64, f64) -> f64,
    ) -> Vec<String> {
        let mut faults = Vec::new();
        for _ in 0..5 {
            let x = d.between(0.02, 0.98);
            let y = d.between(self.edge, 1.0 - self.edge);
            let p = v2((x - 0.5) * self.size.x, (y - 0.5) * self.size.y);
            let h = height(x, y);
            let is_right = t.solid.contains(on.place(p, h - self.reach))
                && !t.solid.contains(on.place(p, h + self.reach));
            if !is_right {
                faults.push(format!(
                    "{what} does not end {h} over ({x}, {y}) of its map"
                ));
            }
        }
        faults
    }
}
