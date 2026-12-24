//! The curves of a glyph in font units

use crate::affine::Affine2;
use crate::bounds::Bounds2;
use crate::curve::Curve;
use crate::vector::V2;

/// Most points of one glyph
pub(super) const MOST_GLYPH_POINTS: usize = 20_000;

/// One stroke of a glyph from where the last one ended
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Stroke {
    Line {
        to: V2,
    },
    /// Pulled towards one point, as in TrueType
    Quadratic {
        pull: V2,
        to: V2,
    },
    /// Pulled towards two points, as in CFF
    Cubic {
        first: V2,
        second: V2,
        to: V2,
    },
}

/// A closed line around or within a glyph. A last stroke that ends elsewhere is closed by a line
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Contour {
    pub(crate) start: V2,
    pub(crate) strokes: Vec<Stroke>,
}

impl Stroke {
    pub(crate) fn end(self) -> V2 {
        match self {
            Self::Line { to } | Self::Quadratic { to, .. } | Self::Cubic { to, .. } => to,
        }
    }

    pub(crate) fn moved(self, m: Affine2) -> Self {
        match self {
            Self::Line { to } => Self::Line { to: m.point(to) },
            Self::Quadratic { pull, to } => Self::Quadratic {
                pull: m.point(pull),
                to: m.point(to),
            },
            Self::Cubic { first, second, to } => Self::Cubic {
                first: m.point(first),
                second: m.point(second),
                to: m.point(to),
            },
        }
    }

    /// The stroke as a curve that begins at `from`
    pub(crate) fn curve(self, from: V2) -> Curve {
        match self {
            Self::Line { to } => Curve::Line { from, to },
            // the same curve as a cubic one
            Self::Quadratic { pull, to } => Curve::Bezier {
                from,
                a: (from + pull * 2.0) * (1.0 / 3.0),
                b: (to + pull * 2.0) * (1.0 / 3.0),
                to,
            },
            Self::Cubic { first, second, to } => Curve::Bezier {
                from,
                a: first,
                b: second,
                to,
            },
        }
    }
}

impl Contour {
    pub(crate) fn moved(&self, m: Affine2) -> Self {
        Self {
            start: m.point(self.start),
            strokes: self.strokes.iter().map(|s| s.moved(m)).collect(),
        }
    }

    /// The curves without the line that closes the contour
    pub(crate) fn curves(&self) -> impl Iterator<Item = Curve> {
        self.strokes.iter().scan(self.start, |from, s| {
            let curve = s.curve(*from);
            *from = s.end();
            Some(curve)
        })
    }
}

/// The box around the curves of a glyph, or nothing for a blank
pub(crate) fn bounds_of(contours: &[Contour]) -> Option<Bounds2> {
    contours
        .iter()
        .flat_map(Contour::curves)
        .map(Curve::bounds)
        .reduce(Bounds2::join)
}
