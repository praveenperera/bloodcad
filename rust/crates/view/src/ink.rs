//! Lines over a view: outlines, sharp edges and torn borders

use bloodcad_kernel::V3;

use crate::crowd::TILE;
use crate::layer::Layer;

/// Samples per pixel in each direction
pub(crate) const FINE: usize = 3;

/// What kind of line covers a sample. A later one paints over an earlier one
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub(crate) enum Line {
    None,
    /// An edge behind the surface of a see-through part
    Faint,
    /// A sharp edge
    Crease,
    /// The border of what is seen
    Outline,
    /// An edge without a triangle on each side
    Torn,
}

impl Line {
    /// Half the width in whole samples, and the square of the exact one
    fn half_width(self) -> (i64, i64) {
        match self {
            Self::None | Self::Faint => (1, 1),
            Self::Crease => (1, 2),
            Self::Outline => (2, 5),
            Self::Torn => (4, 20),
        }
    }
}

/// Lines over a layer, one per sample
pub(crate) struct Ink {
    pub width: usize,
    pub height: usize,
    pub line: Vec<Line>,
    /// Which squares of [`TILE`] pixels have any, in rows of `tiles_across`
    pub tiles: Vec<bool>,
    pub tiles_across: usize,
}

const SIDE: usize = TILE * FINE;

impl Ink {
    pub fn new(width: usize, height: usize) -> Self {
        let tiles_across = width.div_ceil(SIDE);
        Self {
            width,
            height,
            line: vec![Line::None; width * height],
            tiles: vec![false; tiles_across * height.div_ceil(SIDE)],
            tiles_across,
        }
    }

    fn stamp(&mut self, x: i64, y: i64, line: Line) {
        let (reach, limit) = line.half_width();
        let (width, height) = (self.width as i64, self.height as i64);
        for v in -reach..=reach {
            for u in -reach..=reach {
                let (px, py) = (x + u, y + v);
                let is_on =
                    u * u + v * v <= limit && (0..width).contains(&px) && (0..height).contains(&py);
                if !is_on {
                    continue;
                }
                let (px, py) = (px as usize, py as usize);
                let there = &mut self.line[py * self.width + px];
                if *there < line {
                    *there = line;
                    self.tiles[py / SIDE * self.tiles_across + px / SIDE] = true;
                }
            }
        }
    }

    /// Draws a line where none of the layers hides it
    pub fn trace(&mut self, over: &[&Layer], [a, b]: [V3; 2], line: Line, slack: f64) {
        let long = (b.x - a.x).abs().max((b.y - a.y).abs());
        let steps = long.ceil().max(1.0);
        for i in 0..=steps as usize {
            let p = a + (b - a) * (i as f64 / steps);
            let (x, y) = (p.x.floor() as i64, p.y.floor() as i64);
            if over.iter().all(|l| l.shows(x, y, p.z + slack)) {
                self.stamp(x, y, line);
            }
        }
    }
}

/// The part of a line that is on a layer of the given size, with room for its width
pub(crate) fn on_layer([a, b]: [V3; 2], width: usize, height: usize) -> Option<[V3; 2]> {
    let (mut from, mut to): (f64, f64) = (0.0, 1.0);
    let d = b - a;
    for (start, step, size) in [(a.x, d.x, width), (a.y, d.y, height)] {
        let (low, high) = (-8.0 - start, size as f64 + 8.0 - start);
        if step == 0.0 {
            if low > 0.0 || high < 0.0 {
                return None;
            }
            continue;
        }
        from = from.max((low / step).min(high / step));
        to = to.min((low / step).max(high / step));
    }
    (from <= to).then(|| [a + d * from, a + d * to])
}
