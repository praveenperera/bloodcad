//! Whether the weight of a part is over what holds it on the bed

use std::f64::consts::PI;

use feruscad_kernel::{Bounds, HeldPoint, ORIGIN, Solid, V2, V3, trig, v2};
use feruscad_units::Angle;

use super::file::Filed;
use super::foot::{is_on_bed, pieces_of};
use super::{Outcome, overhang_angle};
use crate::part::{Brim, Supports};
use crate::print::MOST_BRIM;
use crate::printer::Printer;
use crate::report::{Answer, Basis, Limits, Subject};
use crate::text::{brief, place_text, plain, settled};

/// How far a piece of a part can lean while it prints before it falls over by its own weight
#[derive(Clone, Copy, Debug)]
pub(super) struct Balance {
    /// The angle at which the center of mass is above the edge of the contact with the bed, in
    /// degrees. Below zero, the center of mass is past that edge already
    pub(super) degrees: f64,
    /// How far the center of mass is inside of that edge, seen from above, in mm
    pub(super) margin: f64,
    /// The center of mass
    pub(super) middle: V3,
    /// How high the piece is, in mm
    height: f64,
    /// How wide it is along x or y, in mm
    width: f64,
    /// Whether that center is nearer to the edge than to the middle of the contact with the bed. A
    /// straight pole is only tall
    pub(super) is_aside: bool,
}

/// The angle that keeps a piece from falling, for one up to `NARROW` wide and for a wider one, in
/// degrees
///
/// Both come from failed prints of students: H. Budinoff and S. McMains, "Will it print: a
/// manufacturability toolbox for 3D printing", 2021, doi 10.1007/s12008-021-00786-w. The authors
/// call them empirical. `CADClamp` scores with the same ones
const STEADY: f64 = 5.0;
const STEADY_WIDE: f64 = 10.0;
const NARROW: f64 = 30.0;

/// A lower piece does not fall over, whatever its angle is, in mm
///
/// Of 950 different pieces, 18 were below those angles. The ones up to 23 mm high were chain links,
/// a spring and thin rods, which print well. All others were 67 mm high or more, and lean over or
/// stand on a thin edge
const LOW: f64 = 25.0;

/// A wider brim takes long to cut off and needs much of the bed, in mm
const WIDEST_BRIM: f64 = 20.0;

impl Balance {
    fn needed(self) -> f64 {
        if self.width > NARROW {
            STEADY_WIDE
        } else {
            STEADY
        }
    }

    fn falls(self) -> bool {
        self.height > LOW && self.is_aside && settled(self.degrees) < self.needed()
    }

    /// How much wider the contact with the bed has to be, in mm
    fn missing(self) -> f64 {
        let (sin, cos) = trig::sin_cos_degrees(self.needed());
        sin / cos * self.middle.z - self.margin
    }

    /// The same in whole mm
    fn lacks(self) -> f64 {
        (self.missing() - 1e-6).ceil()
    }

    /// How far it is from falling, in degrees
    fn spare(self) -> f64 {
        self.degrees - self.needed()
    }
}

/// A surface of the part, with what is inside of it as a mass. For a hollow, that is below zero
#[derive(Clone)]
struct Mass {
    volume: f64,
    moment: V3,
    contact: Vec<V2>,
    bounds: Bounds,
}

/// How each piece stands that touches the bed, on a part that lies on z = 0. The bed holds it where
/// it lies and `brim` mm around that, and by supports at the points `held`
pub(super) fn balances(s: &Solid, brim: f64, held: &[HeldPoint]) -> Vec<Balance> {
    let pieces = pieces_of(s);
    let mut all: Vec<Mass> = pieces
        .iter()
        .map(|own| {
            let first = s.triangle(own[0])[0];
            let mut m = Mass {
                volume: 0.0,
                moment: ORIGIN,
                contact: Vec::new(),
                bounds: Bounds {
                    low: first,
                    high: first,
                },
            };
            for &t in own {
                let face @ [a, b, c] = s.triangle(t);
                // the cone from the origin to the face
                let volume = a.dot(b.cross(c)) / 6.0;
                m.volume += volume;
                m.moment = m.moment + (a + b + c) * (volume / 4.0);
                for p in face {
                    m.bounds = m.bounds.join(Bounds { low: p, high: p });
                }
                if is_on_bed(face) {
                    m.contact.extend(face.map(|p| v2(p.x, p.y)));
                }
            }
            m
        })
        .collect();
    if !held.is_empty() {
        let mut home = vec![0; s.triangle_count()];
        for (i, own) in pieces.iter().enumerate() {
            for &t in own {
                home[feruscad_kernel::Id::row(t)] = i;
            }
        }
        for h in held {
            let piece = home[feruscad_kernel::Id::row(h.triangle)];
            all[piece].contact.push(v2(h.at.x, h.at.y));
        }
    }
    // a hollow belongs to the smallest piece around it
    let hollows: Vec<Mass> = all.iter().filter(|m| m.volume < 0.0).cloned().collect();
    for h in hollows {
        let mut around: Option<usize> = None;
        for (i, m) in all.iter().enumerate() {
            let is_smaller = around.is_none_or(|j| room_of(m.bounds) < room_of(all[j].bounds));
            if m.volume > 0.0 && m.bounds.holds(h.bounds) && is_smaller {
                around = Some(i);
            }
        }
        if let Some(i) = around {
            all[i].volume += h.volume;
            all[i].moment = all[i].moment + h.moment;
        }
    }
    let stands = all
        .into_iter()
        .filter(|m| !m.contact.is_empty() && m.volume > 0.0);
    stands.map(|m| m.balance(brim)).collect()
}

fn room_of(b: Bounds) -> f64 {
    let size = b.size();
    size.x * size.y * size.z
}

impl Mass {
    fn balance(self, brim: f64) -> Balance {
        let middle = self.moment * (1.0 / self.volume);
        let outline = Outline::around(&self.contact);
        let room = outline.room_at(v2(middle.x, middle.y));
        let margin = room + brim;
        let size = self.bounds.size();
        Balance {
            degrees: trig::atan2(margin, middle.z) * 180.0 / PI,
            margin,
            middle,
            height: self.bounds.high.z,
            width: size.x.max(size.y),
            is_aside: room < outline.room_at(outline.middle()) / 2.0,
        }
    }
}

/// A convex outline, counterclockwise
struct Outline(Vec<V2>);

impl Outline {
    /// The one around some points
    fn around(points: &[V2]) -> Self {
        let mut order = points.to_vec();
        order.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
        let mut out: Vec<V2> = Vec::new();
        let mut add_side = |side: &mut dyn Iterator<Item = V2>| {
            let start = out.len();
            for p in side {
                while let [.., a, b] = out[start..]
                    && (b - a).cross(p - a) <= 0.0
                {
                    out.pop();
                }
                out.push(p);
            }
            // the last one starts the other side
            out.pop();
        };
        // the lower side from left to right, then the upper side back
        add_side(&mut order.iter().copied());
        add_side(&mut order.iter().rev().copied());
        Self(out)
    }

    fn edges(&self) -> impl Iterator<Item = (V2, V2)> {
        let next = self.0.iter().cycle().skip(1);
        self.0.iter().copied().zip(next.copied())
    }

    /// The middle of the area inside, or of its corners when it has no area
    fn middle(&self) -> V2 {
        let start = self.0[0];
        let share = 1.0 / self.0.len() as f64;
        let (mut area, mut sum, mut corners) = (0.0, v2(0.0, 0.0), v2(0.0, 0.0));
        for (a, b) in self.edges() {
            let (a, b) = (a - start, b - start);
            let double = a.cross(b);
            area += double;
            sum = sum + (a + b) * (double / 3.0);
            corners = corners + a * share;
        }
        start
            + if area > 0.0 {
                sum * (1.0 / area)
            } else {
                corners
            }
    }

    /// How far a place is inside, and below zero how far it is outside of the line of an edge
    fn room_at(&self, at: V2) -> f64 {
        self.edges()
            .map(|(a, b)| (a, b - a))
            .filter(|(_, along)| along.len() > 0.0)
            .fold(f64::INFINITY, |least, (a, along)| {
                least.min(along.cross(at - a) / along.len())
            })
    }
}

/// The piece whose weight is beside its foot, the one that falls over the soonest first
fn least_steady(all: &[Balance]) -> Option<Balance> {
    all.iter()
        .copied()
        .filter(|b| b.falls())
        .reduce(
            |worst, b| {
                if worst.spare() <= b.spare() { worst } else { b }
            },
        )
}

/// What the piece lacks that needs the widest brim, in whole mm
fn most_missing(all: &[Balance]) -> f64 {
    let falling = all.iter().filter(|b| b.falls());
    falling.fold(0.0, |most, b| most.max(b.lacks()))
}

/// How the weight of a part stands over its foot, with the help that the part asks for
pub(super) enum Weight {
    /// Over the foot, or low enough not to matter
    Over,
    /// Beside it, but the supports hold what reaches out
    Supported,
    /// Beside it
    Beside {
        balance: Balance,
        /// Whether supports everywhere would hold it
        supports: bool,
        /// How much more brim all pieces need, in mm
        missing: f64,
    },
}

impl Filed<'_> {
    /// How wide the brim is for sure, in mm
    fn brim_width(&self) -> f64 {
        match self.piece.options.brim {
            Some(Brim::Width(wide)) => wide.in_mm(),
            Some(Brim::Auto | Brim::Off) | None => 0.0,
        }
    }

    fn asks_supports(&self) -> bool {
        matches!(
            self.piece.options.supports,
            Some(Supports::Everywhere | Supports::FromBed)
        )
    }

    pub(super) fn weight(&self, printer: &Printer) -> Weight {
        let brim = self.brim_width();
        let pieces = balances(&self.lying, brim, &[]);
        let Some(alone) = least_steady(&pieces) else {
            return Weight::Over;
        };
        // supports that stand on the part itself add nothing to what holds it. Both kinds are the
        // same where they stand on the bed
        // nothing holds the step of a relief, which is as high as the first layer
        let hanging = self.piece.before.as_ref().map_or(&self.lying, |b| &b.lying);
        let held = hanging.held_from_bed(overhang_angle(printer));
        let with_them = balances(&self.lying, brim, &held);
        let helped = least_steady(&with_them);
        match (self.asks_supports(), helped) {
            (true, None) => Weight::Supported,
            (true, Some(balance)) => Weight::Beside {
                balance,
                supports: false,
                missing: most_missing(&with_them),
            },
            (false, _) => Weight::Beside {
                balance: alone,
                supports: helped.is_none(),
                missing: most_missing(&pieces),
            },
        }
    }

    /// The warning about a part whose weight is beside its foot
    pub(super) fn beside(&self, b: Balance, supports: bool, lacks: f64) -> Answer {
        let side = if b.margin < 0.0 { "past" } else { "inside" };
        let counted = if self.asks_supports() {
            ", with the supports that it asks for"
        } else {
            ""
        };
        let mut cures = vec![String::from("`print` turns it another way up")];
        if supports {
            cures.push("`supports` everywhere hold up what reaches out".into());
        }
        let wide = self.brim_width() + lacks;
        let brim = format!("a `brim` of {} mm holds it down", plain(wide));
        cures.push(if wide <= WIDEST_BRIM {
            brim
        } else if wide <= MOST_BRIM {
            format!("{brim} too, but such a wide one needs much of the bed")
        } else {
            "no brim is wide enough to hold it down".into()
        });
        cures.push(format!(
            "or let the foot reach {} mm further on that side",
            plain(b.lacks())
        ));
        let automatic = if self.piece.options.brim == Some(Brim::Auto) {
            ". An automatic brim does not count, since the slicer may leave it out"
        } else {
            ""
        };
        let text = format!(
            "is how far it can lean before its own weight tips it over. The weight of the part is beside its foot: the center of mass is at {}, with the part turned the way it prints, and that is {} mm {side} the edge of what holds it{counted}. {}{automatic}",
            place_text(b.middle),
            brief(b.margin.abs()),
            cures.join(", ")
        );
        let degrees = |x: f64| Angle::degrees(x).into();
        Answer {
            measured: Some(degrees(settled(b.degrees))),
            limits: Some(Limits::AtLeast(degrees(b.needed()))),
            place: Some(b.middle.into()),
            ..Outcome::Warned.answer(
                if self.asks_supports() {
                    Basis::Sampled
                } else {
                    Basis::Exhaustive
                },
                Subject::Foot,
                &[&self.piece.name],
                text,
            )
        }
    }
}
