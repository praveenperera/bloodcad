//! Files in every format that the engine reads, whole and damaged
//!
//! The writers here share nothing with the readers. A whole file comes with its volume or area as
//! numbers that were known before it was written

mod damage;
mod drawn;
mod judge;
mod meshes;
mod outline;
mod pictures;
mod scenes;
mod step;

use crate::dice::Dice;

pub use judge::{FileVerdict, file_judge};
pub use step::WrittenBody;

use damage::Damage;

/// A format, and how files in it are made
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Written {
    /// Binary STL
    Stl,
    /// STL as text, in the ways that programs write it
    StlText,
    /// OBJ with polygons and all kinds of point numbers
    Obj,
    /// DXF with every kind of entity that the reader knows
    Dxf,
    /// SVG with every shape, path command and transform
    Svg,
    /// GLB with nested places, materials and all kinds of numbers
    Glb,
    /// 3MF with nested components, colors, units and the names of a slicer
    ThreeMf,
    /// PNG in gray and in color
    Picture,
    /// STEP with exact surfaces, splines, assemblies, units and colors
    Step,
}

/// What a whole file holds
#[derive(Clone, Debug, PartialEq)]
pub enum Contents {
    /// Placed meshes
    Parts {
        /// How many
        count: usize,
        /// In mm3 over all of them
        volume: f64,
    },
    /// Outlines around an area in mm2
    Area(f64),
    /// Numbers from 0 to 1
    Heights {
        /// How many a row has
        columns: usize,
        /// Of all of them
        sum: f64,
    },
    /// Bodies with their exact surfaces
    Bodies(Vec<WrittenBody>),
}

/// A file with what it holds, or nothing for a damaged one
#[derive(Clone, Debug)]
pub struct Sample {
    /// The bytes of the file
    pub bytes: Vec<u8>,
    /// What a reader has to find
    pub contents: Option<Contents>,
}

impl Written {
    /// All of them
    pub const ALL: [Self; 9] = [
        Self::Stl,
        Self::StlText,
        Self::Obj,
        Self::Dxf,
        Self::Svg,
        Self::Glb,
        Self::ThreeMf,
        Self::Picture,
        Self::Step,
    ];

    /// The word for it in the command
    pub fn name(self) -> &'static str {
        match self {
            Self::Stl => "stl",
            Self::StlText => "stl-text",
            Self::Obj => "obj",
            Self::Dxf => "dxf",
            Self::Svg => "svg",
            Self::Glb => "glb",
            Self::ThreeMf => "3mf",
            Self::Picture => "png",
            Self::Step => "step",
        }
    }

    /// The file of a seed. One in four is whole, and the others are damaged in one to three places
    pub fn sample(self, seed: u64) -> Sample {
        let mut dice = Dice::new(seed ^ 0xF11E);
        let is_whole = seed.is_multiple_of(4);
        let mut damage = if is_whole {
            Damage::none()
        } else {
            Damage::new(dice.roll())
        };
        let (bytes, contents) = match self {
            Self::Stl => meshes::stl(&mut dice, &mut damage),
            Self::StlText => meshes::stl_text(&mut dice, &mut damage),
            Self::Obj => meshes::obj(&mut dice, &mut damage),
            Self::Dxf => drawn::dxf(&mut dice, &mut damage),
            Self::Svg => drawn::svg(&mut dice, &mut damage),
            Self::Glb => scenes::glb(&mut dice, &mut damage),
            Self::ThreeMf => scenes::threemf(&mut dice, &mut damage),
            Self::Picture => pictures::png(&mut dice, &mut damage),
            Self::Step => step::step(&mut dice, &mut damage),
        };
        Sample {
            bytes,
            contents: is_whole.then_some(contents),
        }
    }
}
