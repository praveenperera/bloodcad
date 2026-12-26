//! Grooves for a hand, and pictures of heights on a face

use feruscad::{
    Direction, FreeSkin, FreeSurface, Grip, GripEnd, GripPattern, Gripped, HeightMap, Length,
    OpenEnds, Point3, Skin, Solid, Texture, TextureSpan, Textured, WholeSkin,
};

use super::{Describe, corner, counted, flat_corner};
use crate::host::{Lists, Registry};

/// A count from a model that the step turns into a number of its own
#[derive(Clone, Copy, Debug)]
pub enum Reach {
    Width(Length),
    Around(i64),
}

/// A grip with all that a nozzle has to know about it
#[derive(Clone, Debug)]
pub struct CutGrip(pub Gripped);

/// A texture with all that a nozzle has to know about it
#[derive(Clone, Debug)]
pub struct LaidTexture(pub Textured);

impl Describe for CutGrip {
    fn describe(&self) -> String {
        format!("CutGrip({} grooves)", self.0.grooves)
    }
}

impl Describe for LaidTexture {
    fn describe(&self) -> String {
        format!("LaidTexture({} triangles)", self.0.triangles)
    }
}

impl Describe for GripPattern {
    fn describe(&self) -> String {
        match self {
            Self::Straight => "Straight".into(),
            Self::Diagonal(angle) => format!("Diagonal({angle})"),
            Self::Diamond(angle) => format!("Diamond({angle})"),
        }
    }
}

impl Describe for GripEnd {
    fn describe(&self) -> String {
        match self {
            Self::RunOut(length) => format!("RunOut({length})"),
            Self::Open => "Open".into(),
        }
    }
}

impl Describe for HeightMap {
    fn describe(&self) -> String {
        format!("HeightMap({} by {})", self.columns(), self.rows())
    }
}

impl Describe for Reach {
    fn describe(&self) -> String {
        match self {
            Self::Width(width) => format!("Width({width})"),
            Self::Around(copies) => format!("Around({copies})"),
        }
    }
}

impl Describe for FreeSkin {
    fn describe(&self) -> String {
        format!(
            "FreeSkin(at: {}, size: {})",
            corner(self.spot()),
            flat_corner(self.size())
        )
    }
}

/// How a texture lies on its face, as the last arguments of a call that makes one
struct Look {
    span: Reach,
    height: Length,
    relief: Option<Length>,
    cell: Option<Length>,
    fade: Option<Length>,
    most_triangles: Option<i64>,
}

impl Look {
    fn texture(self) -> feruscad::Result<Texture> {
        let span = match self.span {
            Reach::Width(width) => TextureSpan::Width(width),
            Reach::Around(copies) => TextureSpan::Around(counted("copies", copies)?),
        };
        let usual = Texture::new(span, self.height);
        let most_triangles = match self.most_triangles {
            Some(most) => counted("triangles", most)?,
            None => usual.most_triangles,
        };
        Ok(Texture {
            relief: self.relief.unwrap_or(usual.relief),
            cell: self.cell.unwrap_or(usual.cell),
            fade: self.fade.unwrap_or(usual.fade),
            most_triangles,
            ..usual
        })
    }
}

/// Rows of numbers for a map
fn rows(rows: Lists<f64>) -> Vec<Vec<f64>> {
    rows.0.into_iter().map(|row| row.0).collect()
}

pub(super) fn register(all: &mut Registry) {
    grips(all);
    maps(all);
    textures(all);
    free_textures(all);
}

fn grips(all: &mut Registry) {
    all.case::<GripPattern, _, _>(
        "Straight",
        "along the axis, like the edge of a coin",
        [],
        || GripPattern::Straight,
    );
    all.case::<GripPattern, _, _>(
        "Diagonal",
        "leaning to the right by 5 to 85 degrees, or to the left for a negative angle",
        ["angle"],
        GripPattern::Diagonal,
    );
    all.case::<GripPattern, _, _>(
        "Diamond",
        "leaning both ways, with a pyramid between the grooves",
        ["angle"],
        GripPattern::Diamond,
    );
    all.case::<GripEnd, _, _>(
        "RunOut",
        "the grooves get shallower over this length, until nothing is left of them",
        ["length"],
        GripEnd::RunOut,
    );
    all.case::<GripEnd, _, _>(
        "Open",
        "the grooves run on at full depth, for a band that passes the end of the part",
        [],
        || GripEnd::Open,
    );
    all.function(
        "gripped",
        "cuts V-shaped grooves into a band around a turned face, so that a hand can hold it. `length` is the band along the axis with the place in its middle. Without other wishes it is a diamond of 30 degrees, 0.6 mm deep every 2 mm, that runs out over 1 mm at each end",
        ["solid", "on", "!length", "!pattern", "!pitch", "!depth", "!low", "!high"],
        |solid: Solid, on: Skin, length: Length, pattern: Option<GripPattern>, pitch: Option<Length>, depth: Option<Length>, low: Option<GripEnd>, high: Option<GripEnd>| {
            let usual = Grip::new(length);
            let grip = Grip {
                pattern: pattern.unwrap_or(usual.pattern),
                pitch: pitch.unwrap_or(usual.pitch),
                depth: depth.unwrap_or(usual.depth),
                low: low.unwrap_or(usual.low),
                high: high.unwrap_or(usual.high),
                ..usual
            };
            solid.gripped(&on, grip)
        },
    );
    all.open::<Gripped>();
}

fn maps(all: &mut Registry) {
    all.function(
        "height_map",
        "a picture of heights for a texture: rows of numbers from 0 to 1, from top to bottom",
        ["rows"],
        |all: Lists<f64>| HeightMap::new(&rows(all)),
    );
    all.function(
        "stretched_height_map",
        "the same for any numbers. The least becomes 0 and the largest 1",
        ["rows"],
        |all: Lists<f64>| HeightMap::stretched(&rows(all)),
    );
    all.function(
        "columns",
        "how many numbers a row has",
        ["map"],
        |own: HeightMap| own.columns(),
    );
    all.function("rows", "how many rows it has", ["map"], |own: HeightMap| {
        own.rows()
    });
}

fn textures(all: &mut Registry) {
    all.function("whole_skin_at", "a skin over all of a turned face and the faces that go on smoothly beyond its ends, such as the side of a vase, a ball or a ring, with its length", ["solid", "!at", "!up"], |solid: Solid, at: Point3, up: Direction| solid.whole_skin_at(at, up));
    all.open::<WholeSkin>();
    all.case::<Reach, _, _>(
        "Width",
        "so wide, with the place in the middle",
        ["width"],
        Reach::Width,
    );
    all.case::<Reach, _, _>("Around", "all the way around, with so many copies side by side. The left edge of the map has to fit its right edge", ["copies"], Reach::Around);
    all.case::<OpenEnds, _, _>("None", "both ends lie on the face", [], || OpenEnds::None);
    all.case::<OpenEnds, _, _>(
        "Low",
        "the end that `up` points away from passes the end of the part",
        [],
        || OpenEnds::Low,
    );
    all.case::<OpenEnds, _, _>(
        "High",
        "the end that `up` points to passes the end of the part",
        [],
        || OpenEnds::High,
    );
    all.case::<OpenEnds, _, _>(
        "Both",
        "both ends pass the ends of the part, so that no rim is left",
        [],
        || OpenEnds::Both,
    );
    all.function(
        "raised_texture",
        "a height map that stands out from a face. `height` is its size along the surface, and `relief` how far a 1 stands out, or 0.6 mm. `fade` lets it run out without a step",
        ["solid", "map", "on", "!span", "!height", "!relief", "!cell", "!fade", "!most_triangles"],
        |solid: Solid, map: HeightMap, on: Skin, span: Reach, height: Length, relief: Option<Length>, cell: Option<Length>, fade: Option<Length>, most_triangles: Option<i64>| {
            let look = Look { span, height, relief, cell, fade, most_triangles };
            solid.raised_texture(&map, &on, look.texture()?)
        },
    );
    all.function(
        "engraved_texture",
        "a height map that goes into a face. A 0 lies deepest, and a 1 just below the surface. `relief` is how deep a 0 lies, or 0.6 mm",
        [
            "solid",
            "map",
            "on",
            "!span",
            "!height",
            "!relief",
            "!cell",
            "!fade",
            "!most_triangles",
            "!open",
        ],
        |solid: Solid,
         map: HeightMap,
         on: Skin,
         span: Reach,
         height: Length,
         relief: Option<Length>,
         cell: Option<Length>,
         fade: Option<Length>,
         most_triangles: Option<i64>,
         open: Option<OpenEnds>| {
            let look = Look {
                span,
                height,
                relief,
                cell,
                fade,
                most_triangles,
            };
            solid.engraved_texture(&map, &on, look.texture()?, open.unwrap_or_default())
        },
    );
    all.open::<Textured>();
}

fn free_textures(all: &mut Registry) {
    all.function(
        "skin_at",
        "a place on a free surface for a texture, this far along the rows and up the columns, both from 0 to 1. `height` is how far the face of the solid lies in front of the surface: 0mm for `filled`, `down_to` and the front of a wall with `.Back`, whose back lies at the wall below zero",
        ["surface", "along", "up", "!height"],
        |own: FreeSurface, along: f64, up: f64, height: Length| own.skin_at(along, up, height),
    );
    all.function(
        "whole_skin",
        "the place in the middle of a free surface, for a texture over all of it. Its `size` tells how large that is. Stay 0.03 mm smaller where the surface ends in a curved edge",
        ["surface", "!height"],
        |own: FreeSurface, height: Length| own.whole_skin(height),
    );
    all.function(
        "size",
        "the lengths along the row and the column through the place, from end to end or once around",
        ["skin"],
        |own: FreeSkin| own.size(),
    );
    all.function(
        "spot",
        "the place on the face",
        ["skin"],
        |own: FreeSkin| own.spot(),
    );
    all.function(
        "raised_free_texture",
        "a height map that stands out from a face that a free surface gave the solid. `relief` is how far a 1 stands out, or 0.6 mm. The solid has to be where the surface made it",
        ["solid", "map", "on", "!span", "!height", "!relief", "!cell", "!fade", "!most_triangles"],
        |solid: Solid, map: HeightMap, on: FreeSkin, span: Reach, height: Length, relief: Option<Length>, cell: Option<Length>, fade: Option<Length>, most_triangles: Option<i64>| {
            let look = Look { span, height, relief, cell, fade, most_triangles };
            solid.raised_free_texture(&map, &on, look.texture()?)
        },
    );
    all.function(
        "engraved_free_texture",
        "a height map that goes into a face that a free surface gave the solid. A 0 lies deepest, and a 1 just below the surface. `relief` is how deep a 0 lies, or 0.6 mm",
        ["solid", "map", "on", "!span", "!height", "!relief", "!cell", "!fade", "!most_triangles", "!open"],
        |solid: Solid, map: HeightMap, on: FreeSkin, span: Reach, height: Length, relief: Option<Length>, cell: Option<Length>, fade: Option<Length>, most_triangles: Option<i64>, open: Option<OpenEnds>| {
            let look = Look { span, height, relief, cell, fade, most_triangles };
            solid.engraved_free_texture(&map, &on, look.texture()?, open.unwrap_or_default())
        },
    );
    all.function(
        "skew",
        "the most by which the corner of a cell misses a right angle. It is 0deg except on a free surface, whose rows and columns may cross at a slant",
        ["textured"],
        |own: Textured| own.skew,
    );
}
