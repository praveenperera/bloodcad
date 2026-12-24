//! How wide a place is where two faces lie on each other

use crate::bounds::Bounds;
use crate::facet::{Facet, part_above};
use crate::vector::{ORIGIN, V3};

/// Places where a surface lies on itself count from this width on, in mm
///
/// Any wedge has a strip along its edge where its sides are closer than a file can tell. At one
/// degree that strip is 0.001 mm wide, and no one misses it
pub(crate) const PLACE: f64 = 0.01;

/// One or more places where a surface lies on itself
#[derive(Clone, Copy, Debug)]
pub(crate) struct Patch {
    widest: f64,
    area: f64,
    room: Bounds,
}

impl Patch {
    pub(crate) const NONE: Self = Self {
        widest: 0.0,
        area: 0.0,
        room: Bounds::NONE,
    };

    /// The size of a flat, convex outline
    pub(crate) fn of(outline: &[V3]) -> Self {
        let mut doubled = ORIGIN;
        let mut long = 0f64;
        for (i, &p) in outline.iter().enumerate() {
            doubled =
                doubled + (p - outline[0]).cross(outline[(i + 1) % outline.len()] - outline[0]);
            long = outline
                .iter()
                .fold(long, |long, &q| long.max((q - p).len()));
        }
        let area = 0.5 * doubled.len();
        Self {
            widest: if long > 0.0 { area / long } else { 0.0 },
            area,
            room: Bounds::of(outline),
        }
    }

    pub(crate) fn join(self, b: Self) -> Self {
        Self {
            widest: self.widest.max(b.widest),
            area: self.area + b.area,
            room: self.room.join(b.room),
        }
    }

    /// How wide the places are
    ///
    /// Many narrow triangles can make a wide place, and many short ones a long strip along an edge.
    /// The area divided by the length of all together tells these apart
    pub(crate) fn width(self) -> f64 {
        if self.area > 0.0 {
            self.widest.max(self.area / self.room.size().len())
        } else {
            0.0
        }
    }
}

/// A flat piece of a place, whose corners go around counterclockwise as seen from the tip of the
/// normal
#[derive(Clone, Debug)]
pub(crate) struct FlatPiece {
    pub(crate) outline: Vec<V3>,
    pub(crate) normal: V3,
    pub(crate) room: Bounds,
}

impl FlatPiece {
    /// Whether two pieces lie beside each other or have a part in common
    ///
    /// Their boxes do not tell, since those of narrow strips overlap once the part is turned
    fn is_beside(&self, b: &Self, near: f64) -> bool {
        self.room.grown(near).touches(b.room)
            && !self.has_beyond(b, near)
            && !b.has_beyond(self, near)
    }

    /// Whether all of the other piece lies beyond one side of this one
    fn has_beyond(&self, b: &Self, near: f64) -> bool {
        self.outline.iter().enumerate().any(|(i, &from)| {
            let side = self.outline[(i + 1) % self.outline.len()] - from;
            // rounding leaves such a side no direction
            if side.len() <= near {
                return false;
            }
            let out = side.cross(self.normal).unit();
            b.outline.iter().all(|&p| (p - from).dot(out) > near)
        })
    }
}

impl Facet {
    /// Where the front of this one is within `limit` of the front of `b`
    pub(crate) fn piece_on(&self, b: &Self, limit: f64) -> Option<FlatPiece> {
        let over = self.part_over(b);
        let below = part_above(&over, |x| limit - b.over(x));
        let outline = part_above(&below, |x| limit + b.over(x));
        if outline.len() < 3 {
            return None;
        }
        let room = Bounds::of(&outline);
        (room.size().len() != 0.0).then_some(FlatPiece {
            outline,
            normal: self.normal,
            room,
        })
    }

    pub(crate) fn patch_on(&self, b: &Self, limit: f64) -> Option<Patch> {
        self.piece_on(b, limit).map(|s| Patch::of(&s.outline))
    }
}

/// A place with all its pieces
#[derive(Clone, Debug)]
struct Pieced {
    all: Patch,
    pieces: Vec<FlatPiece>,
}

impl Pieced {
    fn reaches(&self, piece: &FlatPiece, near: f64) -> bool {
        // the next piece mostly lies beside one of the last
        self.all.room.grown(near).touches(piece.room)
            && self.pieces.iter().rev().any(|p| p.is_beside(piece, near))
    }
}

/// Places that do not touch each other, since two narrow ones side by side do not make a wide one
#[derive(Clone, Debug, Default)]
pub(crate) struct Places {
    groups: Vec<Pieced>,
}

impl Places {
    /// Adds a piece, and returns how wide the place is that it belongs to. Pieces within `near` are
    /// one place
    pub(crate) fn add(&mut self, piece: FlatPiece, near: f64) -> f64 {
        let mut one = Pieced {
            all: Patch::of(&piece.outline),
            pieces: vec![piece.clone()],
        };
        let mut i = 0;
        while i < self.groups.len() {
            if !self.groups[i].reaches(&piece, near) {
                i += 1;
                continue;
            }
            let mut met = self.groups.swap_remove(i);
            met.all = met.all.join(one.all);
            met.pieces.append(&mut one.pieces);
            one = met;
        }
        let width = one.all.width();
        self.groups.push(one);
        width
    }
}
