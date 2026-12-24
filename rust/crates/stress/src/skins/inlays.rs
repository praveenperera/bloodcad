//! Inlays in random round walls. Body and inlay have to fill the wall together

use bloodcad_kernel::trig::{cos, hypot, sin, sin_cos};
use bloodcad_kernel::{
    Affine2, CornerJoin, DetailError, DetailErrorKind, Direction, Drawing, Inlay, InlayLip,
    MOST_STRETCH, Meeting, Plane, Solid, Tolerance, V3, v2,
};

use super::{Host, SkinVerdict, Wall, check_file, is_too_close};
use crate::dice::Dice;
use crate::drawings::{Flat, gap};

/// A drawing for an inlay in a wall
#[derive(Clone, Debug)]
pub struct InlayCase {
    /// The wall
    pub wall: Wall,
    /// The drawing, around the place
    pub shape: Drawing,
    depth: f64,
    lip: Option<InlayLip>,
    /// Whether it falls onto the wall along a direction
    is_projected: bool,
}

/// Where a wall stands
struct Frame {
    /// A point on its axis, level with the place
    center: V3,
    /// The axis
    up: V3,
}

impl Wall {
    /// `normal` points out of the material at the place
    fn frame(&self, normal: V3) -> Frame {
        let up = self.up.vector();
        let (s, c) = match self.host {
            Host::Tube | Host::Shell => (0.0, 1.0),
            Host::Funnel | Host::Bulge => sin_cos(self.lean),
        };
        let out = (normal * self.side - up * s) * (1.0 / c);
        Frame {
            center: self.at - out * self.radius,
            up,
        }
    }

    /// How far a point lies under the ideal face, from its distance to the axis
    fn depth_at(&self, f: &Frame, p: V3) -> f64 {
        let arm = p - f.center;
        let z = arm.dot(f.up);
        let r = (arm - f.up * z).len();
        let over = match self.host {
            Host::Tube => r - self.radius,
            Host::Funnel => (r - self.radius) * cos(self.lean) + z * sin(self.lean),
            Host::Shell => hypot(r, z) - self.radius,
            Host::Bulge => {
                let ring = self.radius - self.tube * cos(self.lean);
                hypot(r - ring, z + self.tube * sin(self.lean)) - self.tube
            }
        };
        -self.side * over
    }

    /// The radius of a cone with its face outside at its narrow end
    fn narrow_end(&self) -> f64 {
        let (s, c) = sin_cos(self.lean);
        let high = (self.reach * c + self.thickness * s + 0.5).min(0.95 * self.radius * c / s);
        self.radius - high * s / c
    }
}

impl InlayCase {
    /// The wall and the inlay of a seed. None for a drawing that fails
    pub fn new(seed: u64) -> Option<Self> {
        let mut d = Dice::new(seed);
        let family = Flat::ALL[d.row(Flat::ALL.len())];
        let host = Host::ALL[d.row(Host::ALL.len())];
        let drawn = family.shape(&mut d).ok()?;
        let wall = Wall::new(host, &mut d).ok()?;
        let b = drawn.bounds();
        let c = b.center();
        let size = hypot(b.width(), b.height()) / 2.0;
        // the lip needs room too
        let scale = d.between(0.2, 0.75) * wall.reach / size;
        let place = Affine2::shift(-c.x, -c.y)
            .then(Affine2::turn(d.between(0.0, 360.0)))
            .then(Affine2::scale(scale, scale));
        let shape = drawn.moved(place).ok()?;
        let depth = d.between(0.2, 0.8) * wall.thickness;
        let lip = InlayLip {
            width: d.between(0.02, 0.2) * wall.reach,
            below: d.between(0.2, 0.8) * depth,
        };
        let is_held = d.pick(3) > 0;
        // a projection comes from outside, so it cannot reach the inside of a hollow
        let out = if host == Host::Bulge {
            cos(wall.lean)
        } else {
            1.0
        };
        let is_projected = wall.side * out > 0.0 && d.one_in(2);
        Some(Self {
            wall,
            shape,
            depth,
            lip: is_held.then_some(lip),
            is_projected,
        })
    }

    /// Out of the material at the place
    fn normal(&self) -> Result<V3, DetailError> {
        let on = self.wall.part.skin_at(self.wall.at, self.wall.up)?;
        let middle = v2(0.0, 0.0);
        Ok(on.place(middle, 1.0) - on.place(middle, 0.0))
    }

    /// The plane that a projected drawing lies on
    fn plane(&self) -> Result<Plane, DetailError> {
        let normal = self.normal()?;
        let side = Direction::new(self.wall.up.vector().cross(normal))?;
        let origin = self.wall.at + normal * 5.0;
        Ok(Plane::new(origin, side, Direction::new(normal)?)?)
    }

    /// Both pieces
    pub fn made(&self) -> Result<Inlay, DetailError> {
        let (part, fine) = (&self.wall.part, Tolerance::STANDARD);
        if self.is_projected {
            let plane = self.plane()?;
            part.inlaid_along(&self.shape, plane, self.depth, self.lip, MOST_STRETCH, fine)
        } else {
            let on = part.skin_at(self.wall.at, self.wall.up)?;
            part.inlaid(&self.shape, &on, self.depth, self.lip, fine)
        }
    }

    /// The drawing of the floor, and how far under the surface it begins
    fn foot(&self) -> Option<(Drawing, f64)> {
        match self.lip {
            Some(lip) => {
                let wide = self.shape.offset(lip.width, CornerJoin::Round).ok()?;
                Some((wide, lip.below))
            }
            None => Some((self.shape.clone(), 0.0)),
        }
    }

    /// Whether a refusal is right
    fn is_rightly(&self, refused: DetailErrorKind) -> bool {
        let wall = &self.wall;
        match refused {
            DetailErrorKind::Loose => self.lip.is_some(),
            DetailErrorKind::TooSteep => self.is_projected,
            // facets run up to the narrow end of a cone, where the floor would pass the axis
            DetailErrorKind::TooDeep => {
                self.is_projected
                    && wall.host == Host::Funnel
                    && wall.narrow_end() < self.depth * cos(wall.lean)
            }
            // the lip closes small holes, and a projection leans
            DetailErrorKind::AreasMeet => {
                is_too_close(&self.shape, 1.0)
                    || self.foot().is_none_or(|(wide, _)| is_too_close(&wide, 1.0))
            }
            _ => false,
        }
    }

    /// What is wrong with the outline of a projected inlay, which keeps that of its drawings, and
    /// with its volume. It is nowhere thinner along the projection than its depth
    fn check_straight(&self, inlay: &Solid, wide: &Drawing, below: f64) -> Result<(), String> {
        let plane = self.plane().map_err(|e| e.to_string())?;
        let b = wide.bounds();
        let (low, high) = (b.low(), b.high());
        let corners = inlay.points().iter().map(|&p| plane.to_local(p));
        let (found_low, found_high) = corners.fold((high, low), |(low, high), q| {
            (
                v2(low.x.min(q.x), low.y.min(q.y)),
                v2(high.x.max(q.x), high.y.max(q.y)),
            )
        });
        let [from, to] = [found_low - low, found_high - high];
        let off = [from.x, from.y, to.x, to.y]
            .into_iter()
            .fold(0.0_f64, |off, x| off.max(x.abs()));
        // curves become chords
        if off > 0.02 {
            return Err(format!("has an outline that is {off} off"));
        }
        let least = self.shape.area() * below + wide.area() * (self.depth - below);
        let slack = 0.022 * wide.area() + 0.012 * self.depth * 2.0 * wide.edge_length();
        let volume = inlay.volume();
        if volume < least - slack {
            return Err(format!("has {volume} mm3, less than {least}"));
        }
        Ok(())
    }

    /// What is wrong with the volume of an inlay that goes in square to the face
    fn check_taken(&self, inlay: &Solid, wide: &Drawing, below: f64) -> Result<(), String> {
        let space = |d: &Drawing, height: f64| {
            self.wall
                .space(d, height)
                .map_err(|e| format!("cannot be measured: {e}"))
        };
        let wanted = space(&self.shape, -below)? + space(wide, -self.depth)? - space(wide, -below)?;
        let taken = inlay.volume();
        let slack = 0.022 * self.shape.area()
            + 0.012 * self.depth * 2.0 * self.shape.edge_length()
            + 0.02 * wanted;
        if (taken - wanted).abs() > slack {
            return Err(format!("has {taken} mm3 and not {wanted}"));
        }
        Ok(())
    }

    /// All that is wrong with both pieces
    fn faults(&self, made: &Inlay) -> Vec<String> {
        let (Some((wide, below)), Ok(normal)) = (self.foot(), self.normal()) else {
            return vec!["has no foot".into()];
        };
        let Inlay { body, inlay } = made;
        let mut faults = Vec::new();
        let shaped = if self.is_projected {
            self.check_straight(inlay, &wide, below)
        } else {
            self.check_taken(inlay, &wide, below)
        };
        faults.extend(shaped.err());
        let (whole, wanted) = (body.volume() + inlay.volume(), self.wall.part.volume());
        if (whole - wanted).abs() > 1e-6 * wanted {
            faults.push(format!("fills {whole} mm3 of {wanted}"));
        }
        if let Ok(Meeting::Overlaps { volume }) = body.meeting(inlay)
            && volume > 1e-6
        {
            faults.push(format!("shares {volume} mm3"));
        }
        // each corner lies on the face, on the floor or on the top of the lip, or else on a side
        let frame = self.wall.frame(normal);
        let on = self.wall.part.skin_at(self.wall.at, self.wall.up).ok();
        let off_side = |p: V3, deep: f64| {
            let drawn = if deep < below { &self.shape } else { &wide };
            let is_between = !self.is_projected && deep > 0.0 && deep < self.depth;
            match &on {
                Some(on) if is_between => gap(drawn.loops(), on.point(p)),
                _ => f64::INFINITY,
            }
        };
        let slack = 0.021 + 0.01 * self.depth;
        let worst = inlay.points().iter().fold(0.0_f64, |worst, &p| {
            let deep = self.wall.depth_at(&frame, p);
            let levels = [0.0, below, self.depth];
            let off = levels.map(|l| (deep - l).abs());
            let off = off[0].min(off[1]).min(off[2]);
            worst.max(if off > slack {
                off.min(off_side(p, deep))
            } else {
                off
            })
        });
        if worst > slack {
            faults.push(format!(
                "has a corner {worst} off its level and off its sides"
            ));
        }
        for (name, piece) in [("body", body), ("inlay", inlay)] {
            faults.extend(check_file(piece).err().map(|why| format!("{name} {why}")));
        }
        faults
    }
}

/// Lays a random inlay into a random wall, and judges both pieces
pub(super) fn inlay_judge(seed: u64) -> SkinVerdict {
    let mut v = SkinVerdict::default();
    let Some(case) = InlayCase::new(seed) else {
        return v;
    };
    let what = format!(
        "to {}, {:?}, projected {}, on a radius of {}, side {}, lean {}",
        case.depth, case.lip, case.is_projected, case.wall.radius, case.wall.side, case.wall.lean
    );
    match case.made() {
        Ok(made) => {
            let faults = case.faults(&made);
            v.is_built = faults.is_empty();
            v.faults
                .extend(faults.into_iter().map(|why| format!("{what} {why}")));
        }
        Err(e) => {
            v.refused = Some(e);
            if !case.is_rightly(e.kind) {
                v.faults.push(format!("{what} fails: {e}"));
            }
        }
    }
    v
}
