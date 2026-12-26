//! The rows of a guided loft, and values that change smoothly between its guides

use super::marks::SLIVER;
use super::outline::Track;
use crate::curve::by_place;
use crate::path::{Ends, slopes_over};
use crate::trig::sin_cos_degrees;
use crate::vector::{ORIGIN, V3};

/// How many rows the way from one outline to the next has at first
const FIRST_ROWS: f64 = 8.0;

/// A row: the outline before it, and the share of the way to the next outline
#[derive(Clone, Copy, Debug)]
pub(super) struct Row {
    pub(super) span: usize,
    pub(super) way: f64,
}

/// The rows of a guided loft but the last one
#[derive(Clone, Debug)]
pub(super) struct Rows {
    pub(super) at: Vec<Row>,
}

impl Rows {
    /// The first rows: at every joint of a guide, and between those where they are far apart
    pub(super) fn first<'a>(
        guides: impl Iterator<Item = &'a Track> + Clone,
        stops: &[f64],
    ) -> Self {
        let mut at = Vec::new();
        for (span, w) in stops.windows(2).enumerate() {
            let mut fixed = vec![0.0, 1.0];
            for g in guides.clone() {
                for &j in &g.line.joints {
                    let t = (g.u_of(j) - w[0]) / (w[1] - w[0]);
                    let near = fixed
                        .iter()
                        .fold(f64::INFINITY, |near: f64, f| near.min((f - t).abs()));
                    if t > 0.0 && t < 1.0 && near > SLIVER {
                        fixed.push(t);
                    }
                }
            }
            fixed.sort_by(by_place);
            for f in fixed.windows(2) {
                let size = f[1] - f[0];
                let n = (FIRST_ROWS * size - 1e-9).ceil();
                at.extend((0..n as usize).map(|k| Row {
                    span,
                    way: f[0] + size * k as f64 / n,
                }));
            }
        }
        Self { at }
    }

    /// How far the step after a row goes, as a share of the way to the next outline
    pub(super) fn size(&self, i: usize) -> f64 {
        let Row { span, way } = self.at[i];
        let stop = match self.at.get(i + 1) {
            Some(next) if next.span == span => next.way,
            _ => 1.0,
        };
        stop - way
    }

    /// The row on which an outline lies
    pub(super) fn row_of(&self, outline: usize) -> usize {
        self.at
            .iter()
            .position(|r| r.span == outline)
            .unwrap_or(self.at.len())
    }

    /// The same rows with one more in the middle of each marked step
    pub(super) fn split(&self, is_coarse: &[bool]) -> Self {
        let mut at = Vec::new();
        for (i, (&row, &is_coarse)) in self.at.iter().zip(is_coarse).enumerate() {
            at.push(row);
            if is_coarse {
                at.push(Row {
                    span: row.span,
                    way: row.way + 0.5 * self.size(i),
                });
            }
        }
        Self { at }
    }
}

/// For each place how much the values at `places` have a say: 1 there, and falling to 0 halfway to
/// the next one or at the end of an open line
pub(super) fn say(places: &[f64], at: &[f64], is_closed: bool) -> Vec<f64> {
    let (first, last) = (places[0], places[places.len() - 1]);
    at.iter()
        .map(|&u| {
            let x = if is_closed && u < first { u + 1.0 } else { u };
            let mut i = 0;
            while i + 1 < places.len() && places[i + 1] <= x {
                i += 1;
            }
            let here = places[i];
            let before = if x >= here { here } else { -first };
            let after = if x < here {
                here
            } else if let Some(&next) = places.get(i + 1) {
                next
            } else if is_closed {
                first + 1.0
            } else {
                2.0 - last
            };
            // the last place of an open line has nothing after it
            let turn = if x == here {
                0.0
            } else {
                180.0 * (x - before) / (after - before)
            };
            let (_, c) = sin_cos_degrees(turn);
            c * c
        })
        .collect()
}

/// Values between places that have their own, smooth all along
///
/// One value holds everywhere. Beyond the first and the last place of an open line it goes on
/// straight
pub(super) fn between(places: &[f64], values: &[V3], at: &[f64], is_closed: bool) -> Vec<V3> {
    if let [only] = values {
        return vec![*only; at.len()];
    }
    let (mut stops, mut all) = (places.to_vec(), values.to_vec());
    if is_closed {
        stops.push(places[0] + 1.0);
        all.push(values[0]);
    }
    let step: Vec<f64> = stops.windows(2).map(|w| w[1] - w[0]).collect();
    let slopes = match (is_closed, places.len()) {
        (true, 2) => vec![ORIGIN; 3],
        (true, _) => slopes_over(&step, &all, Ends::Closed),
        (false, _) => slopes_over(&step, &all, Ends::Open),
    };
    let end = step.len();
    at.iter()
        .map(|&u| {
            let x = if is_closed && u < stops[0] {
                u + 1.0
            } else {
                u
            };
            if x <= stops[0] {
                return all[0] + slopes[0] * (x - stops[0]);
            }
            if x >= stops[end] {
                return all[end] + slopes[end] * (x - stops[end]);
            }
            let mut i = 0;
            while stops[i + 1] < x {
                i += 1;
            }
            let t = (x - stops[i]) / step[i];
            let (t2, t3) = (t * t, t * t * t);
            all[i] * (2.0 * t3 - 3.0 * t2 + 1.0)
                + all[i + 1] * (3.0 * t2 - 2.0 * t3)
                + slopes[i] * (step[i] * (t3 - 2.0 * t2 + t))
                + slopes[i + 1] * (step[i] * (t3 - t2))
        })
        .collect()
}
