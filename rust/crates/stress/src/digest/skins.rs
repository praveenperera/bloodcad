//! Drawings, grips and textures on round parts

use bloodcad_kernel::trig::hypot;
use bloodcad_kernel::{
    Affine2, DetailError, DetailErrorKind, Direction, Drawing, Inlay, MOST_STRETCH, Nozzle, Plane,
    PrintedFace, SkinErrorKind, Solid, SpaceCurve, Tolerance, Wire, v2,
};

use super::{Hash, digest_drawing, digest_of};
use crate::dice::Dice;
use crate::drawings::Flat;
use crate::skins::{
    GripCase, Host, InlayCase, SkinCase, SkinWork, TextureRun, Unbuilt, Wall, WireCase,
};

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
        | Kind::BadNozzle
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

fn digest_curves(made: Result<Wire, DetailError>) -> String {
    match made {
        Ok(w) => {
            let mut h = Hash::new();
            for c in w.curves() {
                let ends = match *c {
                    SpaceCurve::Bezier { from, a, b, to } => [from, a, b, to],
                    c => [c.from_point(), c.at(0.3), c.at(0.6), c.to_point()],
                };
                for x in ends.into_iter().flat_map(|p| [p.x, p.y, p.z]) {
                    h.add((x + 0.0).to_bits());
                }
            }
            format!("{}:{}", w.curves().len(), h.0)
        }
        Err(e) => reason(&e),
    }
}

/// The outlines of the drawing of a seed and a long path as wires on its wall
pub fn digest_wire(host: Host, seed: u64) -> String {
    let case = match WireCase::new(host, seed) {
        Ok(case) => case,
        Err(_) => return "unbuilt".into(),
    };
    let on = match case.on() {
        Ok(on) => on,
        Err(e) => return reason(&e),
    };
    let loops: Vec<String> = case
        .loops
        .iter()
        .map(|l| digest_curves(l.on_skin(&on)))
        .collect();
    format!(
        "{} {}",
        digest_curves(case.path.on_skin(&on)),
        loops.join(" ")
    )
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
            let print = Nozzle::STANDARD.grip(g.narrowest());
            h.add((print.depth_left + 0.0).to_bits());
            h.add(u64::from(print.holds));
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
            for (line, face) in [(0.45, PrintedFace::Upright), (1.5, PrintedFace::Up)] {
                let nozzle = match Nozzle::new(line, 0.4 * line) {
                    Ok(nozzle) => nozzle,
                    Err(e) => return reason(&e),
                };
                let print = nozzle.texture(&t.shape, face);
                h.add((print.detail_left + 0.0).to_bits());
                h.add(u64::from(print.depth_shows));
                h.add(u64::from(print.holds));
            }
            format!("{} {}", digest_of(&t.solid), h.0)
        }
        Err(e) => format!("{} -", reason(&e)),
    };
    format!("{} {made}", digest_of(&laid.part))
}

/// The wall and the drawing of a seed, and both pieces of the inlay
pub fn digest_inlay(seed: u64) -> String {
    let Some(case) = InlayCase::new(seed) else {
        return "unbuilt".into();
    };
    let made = match case.made() {
        Ok(Inlay { body, inlay }) => format!("{} {}", digest_of(&body), digest_of(&inlay)),
        Err(e) => format!("{} -", reason(&e)),
    };
    format!(
        "{} {} {made}",
        digest_of(&case.wall.part),
        digest_drawing(&case.shape)
    )
}

/// What a random line leaves of a random drawing
pub fn digest_nozzle(family: Flat, seed: u64) -> String {
    let mut d = Dice::new(seed);
    let Ok(drawn) = family.shape(&mut d) else {
        return "unbuilt".into();
    };
    let b = drawn.bounds();
    let scale = d.between(0.5, 10.0) / hypot(b.width(), b.height());
    let Ok(shape) = drawn.moved(Affine2::scale(scale, scale)) else {
        return "unbuilt".into();
    };
    let line = d.between(0.1, 1.0);
    let read =
        Nozzle::new(line, line * d.between(0.2, 0.9)).and_then(|nozzle| nozzle.legibility(&shape));
    let made = match read {
        Ok(l) => {
            let mut h = Hash::new();
            h.add(u64::from(l.strokes_hold));
            h.add(u64::from(l.gaps_hold));
            let w = l.widths;
            let thin = w.thinnest_stroke;
            let gaps = [w.narrowest_gap, w.smallest_opening].into_iter().flatten();
            let numbers = [thin.width, thin.at.x, thin.at.y, w.widest_stroke.width]
                .into_iter()
                .chain(gaps.flat_map(|g| [g.width, g.at.x, g.at.y]));
            for x in numbers {
                h.add((x + 0.0).to_bits());
            }
            format!("{} {} {}", l.strokes_hold, l.gaps_hold, h.0)
        }
        Err(e) => format!("{} - -", reason(&e)),
    };
    format!("{} {made}", digest_drawing(&shape))
}
