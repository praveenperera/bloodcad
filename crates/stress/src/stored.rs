//! A part after a file has held its triangles, so that nothing but them tells its surfaces

use feruscad_kernel::{Id, Mesh, ShapeError, Solid, Triangle, V3, v3};

/// How a file holds a number
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Digits {
    /// In 24 bits
    Binary,
    /// With this many decimals
    Decimal(u8),
}

impl Digits {
    fn stored(self, x: f64) -> f64 {
        match self {
            Self::Binary => f64::from(x as f32),
            Self::Decimal(places) => {
                let steps = (0..places).fold(1.0, |k, _| 10.0 * k);
                (x * steps).round() / steps
            }
        }
    }

    /// The same triangles with the numbers of a file. Fails where rounding folds some over others
    pub fn of(self, s: &Solid) -> Result<Solid, ShapeError> {
        let at = |p: &V3| v3(self.stored(p.x), self.stored(p.y), self.stored(p.z));
        let points = s.points().iter().map(at).collect();
        let corners = |t: Triangle| t.sides().map(|h| s.corners()[h].row() as u32);
        Mesh::new(points, s.triangles().map(corners).collect())?.to_solid()
    }
}
