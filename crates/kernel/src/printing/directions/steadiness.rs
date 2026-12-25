//! How far a part is from falling over

use crate::affine::Affine;
use crate::ids::{PointId, Table};
use crate::printing::bed::outer_points;
use crate::printing::{ON_BED, from_above};
use crate::solid::Solid;
use crate::trig::atan2;
use crate::vector::{V2, V3};

/// A body that has to stand by itself
pub(super) struct Standing {
    center: V3,
    points: Table<PointId, V3>,
}

/// How far a body is from falling over
#[derive(Clone, Copy)]
pub(super) struct Steadiness {
    /// How far inside of the outline of its contact it balances, in mm. Negative outside
    pub(super) margin: f64,
    /// How far it can lean, in degrees. Negative when it falls at once
    pub(super) lean: f64,
}

impl Steadiness {
    /// Of something that nothing holds
    const NONE: Self = Self {
        margin: f64::NEG_INFINITY,
        lean: -90.0,
    };

    /// Whether it leans by at least so many degrees before it falls
    pub(super) fn stands(self, least_lean: f64) -> bool {
        self.margin > 0.0 && self.lean >= least_lean
    }

    /// That of the body which falls over first, among those that touch the bed
    pub(super) fn of_all(bodies: &[Standing], lay: Affine) -> Self {
        bodies
            .iter()
            .filter_map(|body| body.steadiness(lay))
            .reduce(|first, next| if next.lean < first.lean { next } else { first })
            // a part that touches the bed nowhere is not known to stand
            .unwrap_or(Self::NONE)
    }
}

impl Standing {
    pub(super) fn of(body: Solid) -> Self {
        Self {
            center: body.volume_props().center,
            points: body.points().clone(),
        }
    }

    /// `None` when it does not touch the bed
    fn steadiness(&self, lay: Affine) -> Option<Steadiness> {
        let on_bed: Vec<V2> = self
            .points
            .iter()
            .map(|&p| lay.point(p))
            .filter(|p| p.z.abs() <= ON_BED)
            .map(from_above)
            .collect();
        if on_bed.is_empty() {
            return None;
        }
        let balance = lay.point(self.center);
        let margin = margin_inside(&outer_points(on_bed), from_above(balance));
        Some(Steadiness {
            margin,
            lean: atan2(margin, balance.z).to_degrees(),
        })
    }
}

/// How far a point lies inside of a convex outline. Negative outside
fn margin_inside(rim: &[V2], p: V2) -> f64 {
    let mut away = f64::INFINITY;
    let mut is_within = rim.len() >= 3;
    for (i, &a) in rim.iter().enumerate() {
        let along = rim[(i + 1) % rim.len()] - a;
        let share = if along.len() > 0.0 {
            ((p - a).dot(along) / along.dot(along)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        away = away.min((p - (a + along * share)).len());
        is_within &= along.cross(p - a) >= 0.0;
    }
    if is_within { away } else { -away }
}
