//! Drawings, grips and textures on round parts

use bloodcad_kernel::{
    Affine2, DetailError, DetailErrorKind, Direction, Drawing, MOST_STRETCH, Plane, SkinErrorKind,
    Solid, Tolerance, v2,
};

use super::{Hash, digest_drawing, digest_of};
use crate::skins::{GripCase, Host, SkinCase, SkinWork, TextureRun, Unbuilt, Wall};

/// An error with the bits of its place, by the names of the first engine
pub(super) fn reason(e: &DetailError) -> String {
    use DetailErrorKind as Kind;
    match e.kind {
        Kind::Shape(kind) => format!("ShapeError.{kind:?}"),
        Kind::Skin(SkinErrorKind::OffSurface | SkinErrorKind::OnEdge) => {
            "DetailError.NoFace".into()
        }
        Kind::Skin(kind) => format!("DetailError.{kind:?}"),
        Kind::BadDepth
        | Kind::BadPitch
        | Kind::BadBand
        | Kind::BadLean
        | Kind::BadTexture
        | Kind::CannotClose
        | Kind::TooFine => {
            format!("DetailError.{:?}", e.kind)
        }
        kind => {
            let mut h = Hash::new();
            if let Some(p) = e.spot() {
                for x in [p.x, p.y, p.z] {
                    h.add((x + 0.0).to_bits());
                }
            }
            format!("{kind:?}@{}", h.0)
        }
    }
}

/// The part with half of the drawing on the plane at the place, or on the skin over the whole face
struct Halves<'a> {
    wall: &'a Wall,
    half: Drawing,
    depth: f64,
}

impl Halves<'_> {
    fn plane(&self) -> Result<Plane, DetailError> {
        let on = self.wall.part.skin_at(self.wall.at, self.wall.up)?;
        let middle = v2(0.0, 0.0);
        let out = on.place(middle, 1.0) - on.place(middle, 0.0);
        let x = Direction::new(self.wall.up.vector().cross(out))?;
        Ok(Plane::new(self.wall.at, x, Direction::new(out)?)?)
    }

    fn raised_along(&self) -> Result<Solid, DetailError> {
        let (areas, plane) = (self.half.profiles(), self.plane()?);
        let part = &self.wall.part;
        let fine = Tolerance::STANDARD;
        Ok(part
            .raised_along(areas, plane, self.depth, MOST_STRETCH, fine)?
            .solid)
    }

    fn engraved_along(&self) -> Result<Solid, DetailError> {
        let (areas, plane) = (self.half.profiles(), self.plane()?);
        let part = &self.wall.part;
        let fine = Tolerance::STANDARD;
        Ok(part
            .engraved_along(areas, plane, self.depth, MOST_STRETCH, fine)?
            .solid)
    }

    fn on_whole_face(&self) -> Result<Solid, DetailError> {
        let part = &self.wall.part;
        let whole = part.whole_skin_at(self.wall.at, self.wall.up)?;
        part.raised(
            self.half.profiles(),
            &whole.skin,
            self.depth,
            Tolerance::STANDARD,
        )
    }
}

/// The wall and the drawing of a seed, and all that can be made of them
pub fn digest_skin(host: Host, seed: u64) -> String {
    let SkinCase {
        wall, shape, depth, ..
    } = match SkinCase::new(host, seed) {
        Ok(case) => case,
        Err(Unbuilt::Undrawn) => return "undrawn".into(),
        Err(Unbuilt::NoWall(e)) => return format!("unbuilt ShapeError.{:?}", e.kind),
        Err(Unbuilt::Unmoved) => return "unmoved".into(),
    };
    let start = format!("{} {}", digest_of(&wall.part), digest_drawing(&shape));
    let Ok(half) = shape.moved(Affine2::scale(0.5, 0.5)) else {
        return format!("{start} {}", ["unhalved"; 6].join(" "));
    };
    let halves = Halves {
        wall: &wall,
        half,
        depth,
    };
    let made = [
        wall.with(&shape, SkinWork::Raise(depth)),
        wall.with(&shape, SkinWork::Engrave(depth)),
        wall.with(&shape, SkinWork::Pierce),
        halves.raised_along(),
        halves.engraved_along(),
        halves.on_whole_face(),
    ]
    .map(|made| match made {
        Ok(s) => digest_of(&s),
        Err(e) => reason(&e),
    });
    format!("{start} {}", made.join(" "))
}

/// The wall of a seed, the grip in it and all numbers that come with it
pub fn digest_grip(host: Host, seed: u64) -> String {
    let Some(case) = GripCase::anywhere(host, seed) else {
        return "unbuilt".into();
    };
    let made = match case.cut() {
        Ok(g) => {
            let mut h = Hash::new();
            h.add(g.grooves as u64);
            for x in [
                g.pitch,
                g.narrowest_pitch,
                g.widest_pitch,
                g.depth,
                g.crest,
                g.degrees,
                g.overhang,
            ] {
                h.add((x + 0.0).to_bits());
            }
            format!("{} {}", digest_of(&g.solid), h.0)
        }
        Err(e) => format!("{} -", reason(&e)),
    };
    format!("{} {made}", digest_of(&case.wall.part))
}

/// The part of a seed, the texture on it and all numbers that come with it
pub fn digest_texture(run: TextureRun, seed: u64) -> String {
    let laid = match run.anywhere(seed) {
        Some(Ok(laid)) => laid,
        Some(Err(e)) => return format!("unlaid {}", reason(&e)),
        None => return "unbuilt".into(),
    };
    let made = match laid.made() {
        Ok(t) => {
            let mut h = Hash::new();
            h.add(t.triangles as u64);
            let (least, largest) = (t.least_cell(), t.largest_cell());
            for x in [
                t.cell.x, t.cell.y, least.x, least.y, largest.x, largest.y, t.margin, t.overhang,
            ] {
                h.add((x + 0.0).to_bits());
            }
            format!("{} {}", digest_of(&t.solid), h.0)
        }
        Err(e) => format!("{} -", reason(&e)),
    };
    format!("{} {made}", digest_of(&laid.part))
}
