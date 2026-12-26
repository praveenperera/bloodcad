//! Pure profile end states and single-pass verdict rules for held-disc width tracks

use feruscad_kernel::V2;

use super::{HALF_LAYER, ONE_LEVEL, ROUNDED, SKIN};

/// A tip opens by at least this many mm of width per mm of height (8 degrees)
pub(super) const OPENS: f64 = 0.14;

/// Two layers: the maximum height of an excused low sharp bump on a solid surface
pub(super) const RIM: f64 = 2.0 * SKIN;

/// Thin height below this is a seam sliver and is ignored when both ends are settled, in mm
pub(super) const SLIVER: f64 = 5e-3;

/// Maximum reach of an excused rib out of a wide wall, in mm
pub(super) const RIB: f64 = 1.0;

/// Maximum starting width (as a fraction of `least_width`) for an excused one-layer V-neck
pub(super) const V_NECK_MAX_WIDTH: f64 = 0.2;

/// Minimum opening rate (mm/mm) for an excused one-layer V-neck
pub(super) const V_NECK_MIN_RATE: f64 = 2.0;

/// Boundary ownership of a held disc: sorted coplanar face sheet IDs of its holding contacts
pub(super) type ContactKey = [u32; 2];

/// One verified, settled inscribed disc in a level cut at height `s`
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Disc {
    pub(super) s: f64,
    pub(super) c: V2,
    pub(super) w: f64,
    /// Unit direction along the stroke (perpendicular to the contact-across axis)
    pub(super) along: V2,
    /// Boundary ownership of the opposing contacts holding this disc
    pub(super) contacts: ContactKey,
    /// Whether 3+ contacts surround the center (a true local-maximum incenter)
    pub(super) enclosed: bool,
}

/// How a held-disc track ends going up or down
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum End {
    /// Width smoothly reaches the limit
    Arrives,
    /// Width closes to zero with only air ahead (sharp top, bottom, or saddle split)
    Vanishes,
    /// Both sides remain present while the stroke opens sideways into wider space
    Opens,
    /// Stops in air at a blunt width (in mm)
    Cap(f64),
    /// Meets wider solid material, the print bed, or the first-layer floor boundary
    Lands,
    /// A budget, step, reach cap, or unresolved transition stopped tracking before settling
    Unknown,
}

impl End {
    /// Whether this end terminates in air or opens sideways rather than landing on solid or
    /// reaching full width
    pub(super) fn is_air(self) -> bool {
        matches!(self, Self::Vanishes | Self::Opens | Self::Cap(_))
    }

    /// Whether this end closes sharply to zero or opens sideways
    pub(super) fn is_sharp_air(self) -> bool {
        matches!(self, Self::Vanishes | Self::Opens)
    }
}

/// The verdict of one held-disc profile
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Verdict {
    /// Not a thin wall (already wide, or a seam sliver below `SLIVER`)
    Wide,
    /// Excused as a steady tip, a low sharp bump, or a one-layer V-neck
    Tip,
    /// Excused as a short rib whose reach out of a wide wall is at most `RIB`
    Rib(f64),
    /// A genuine thin wall (with `rib` set when it is a rib exceeding `RIB`)
    Wall {
        rib: Option<f64>,
        s: f64,
        w: f64,
        c: V2,
    },
    /// Undecided because a cap or unresolved transition occurred; caller reports `NotClear` unless
    /// a wall was already found
    Unknown,
}

/// A track from a settled starting disc, ordered from bottom to top
pub(super) struct Profile<'a> {
    pub(super) discs: &'a [Disc],
    pub(super) down: End,
    pub(super) up: End,
    pub(super) start: Disc,
    pub(super) on_bed: bool,
}

impl Profile<'_> {
    /// Measures reach only for a taper that could be a rib
    pub(super) fn classify(
        &self,
        least: f64,
        measure_rib: impl FnOnce(&[Disc]) -> Option<f64>,
    ) -> Verdict {
        if self.down == End::Unknown || self.up == End::Unknown {
            return Verdict::Unknown;
        }
        let [first, .., last] = self.discs else {
            return if self.discs.is_empty() {
                Verdict::Unknown
            } else {
                Verdict::Wide
            };
        };
        let span = last.s - first.s;
        if span < SLIVER {
            return Verdict::Wide;
        }

        if self.is_tip_or_bump_or_vneck(span, least) {
            return Verdict::Tip;
        }

        let mut rib = None;
        if let Some((rev, vanishes)) = self.rib_direction()
            && opens_steadily(&self.curve(rev), least, vanishes)
            && let Some(reach) = measure_rib(self.discs)
        {
            if reach <= RIB + 1e-3 {
                return Verdict::Rib(reach);
            }
            rib = Some(reach);
        }

        let told = self.pick_wall_disc(least);
        Verdict::Wall {
            rib,
            s: told.s,
            w: told.w,
            c: told.c,
        }
    }

    fn curve(&self, rev: bool) -> Vec<(f64, f64)> {
        let mut v: Vec<(f64, f64)> = self.discs.iter().map(|d| (d.s, d.w)).collect();
        if rev {
            v.reverse();
        }
        let z0 = v[0].0;
        v.iter().map(|&(s, w)| ((s - z0).abs(), w)).collect()
    }

    fn rib_direction(&self) -> Option<(bool, bool)> {
        match (self.up, self.down) {
            (End::Lands, End::Arrives | End::Opens) => Some((true, false)),
            (End::Arrives | End::Opens, End::Lands) => Some((false, false)),
            (u @ (End::Vanishes | End::Cap(_)), End::Arrives | End::Opens) => {
                Some((true, u == End::Vanishes))
            }
            (End::Arrives | End::Opens, d @ (End::Vanishes | End::Cap(_))) => {
                Some((false, d == End::Vanishes))
            }
            (End::Opens, End::Arrives) => Some((true, false)),
            (End::Arrives, End::Opens) => Some((false, false)),
            _ => None,
        }
    }

    fn is_tip_or_bump_or_vneck(&self, span: f64, least: f64) -> bool {
        // an air end must open steadily into the body
        let is_tip = match (self.up, self.down) {
            (u, End::Arrives) if u.is_air() => {
                opens_steadily(&self.curve(true), least, u == End::Vanishes)
            }
            (End::Arrives, d) if d.is_air() => {
                opens_steadily(&self.curve(false), least, d == End::Vanishes)
            }
            (End::Vanishes, End::Opens) => opens_steadily(&self.curve(true), least, true),
            (End::Opens, End::Vanishes) => opens_steadily(&self.curve(false), least, true),
            (End::Opens, End::Opens) => {
                opens_steadily(&self.curve(true), least, false)
                    || opens_steadily(&self.curve(false), least, false)
            }
            _ => false,
        };
        if is_tip {
            return true;
        }

        // only a sharp end can disappear within two layers on solid or one layer in air
        let bump_dir = match (self.up, self.down) {
            (End::Vanishes, End::Lands) => Some((true, RIM)),
            (End::Lands, End::Vanishes) => Some((false, RIM)),
            (End::Vanishes, End::Cap(_)) => Some((true, SKIN)),
            (End::Cap(_), End::Vanishes) => Some((false, SKIN)),
            _ => None,
        };
        if let Some((rev, max_h)) = bump_dir {
            let c = self.curve(rev);
            if is_low_sharp_bump(&c, max_h) && (max_h == RIM || opens_steadily(&c, least, true)) {
                return true;
            }
        }

        // a steep V-shaped transition can fit inside one layer
        let vneck_dir = match (self.up, self.down) {
            (End::Lands, End::Arrives) => Some(true),
            (End::Arrives, End::Lands) => Some(false),
            _ => None,
        };
        if span <= SKIN && vneck_dir.is_some_and(|rev| is_v_neck(&self.curve(rev), span, least)) {
            return true;
        }
        let steep_open_land = matches!(
            (self.up, self.down),
            (End::Opens, End::Lands) | (End::Lands, End::Opens)
        );
        if span <= SKIN && steep_open_land {
            let is_steep = |c: &[(f64, f64)]| {
                c.len() >= 2
                    && c[c.len() - 1].1 - c[0].1 >= V_NECK_MIN_RATE * span
                    && c.windows(2).all(|w| w[1].1 >= w[0].1 - 1e-3)
            };
            if is_steep(&self.curve(false)) || is_steep(&self.curve(true)) {
                return true;
            }
        }
        false
    }

    /// Chooses the representative disc to report for a confirmed wall
    fn pick_wall_disc(&self, least: f64) -> Disc {
        let low = self.discs[0].s;
        let high = self.discs[self.discs.len() - 1].s;
        let thin_limit = least - ROUNDED;

        // one layer inside any air end, and at or above the first-layer middle when resting on bed
        let bed_floor = if self.on_bed && self.down == End::Lands && high > HALF_LAYER {
            HALF_LAYER - ONE_LEVEL
        } else {
            f64::NEG_INFINITY
        };
        let clear = |d: &Disc| {
            let above_low = !self.down.is_air() || (d.s - low) >= SKIN - ONE_LEVEL;
            let below_high = !self.up.is_air() || (high - d.s) >= SKIN - ONE_LEVEL;
            above_low && below_high && d.s >= bed_floor
        };

        // skip any strictly-opening tip prefix adjacent to an air end so a parallel wall with a
        // pointed top reports the wall width rather than a point on the bevel
        let tip_lo = if self.down.is_sharp_air() {
            opening_prefix_end(self.discs, false)
        } else {
            f64::NEG_INFINITY
        };
        let tip_hi = if self.up.is_sharp_air() {
            opening_prefix_end(self.discs, true)
        } else {
            f64::INFINITY
        };
        let outside_tip = |d: &Disc| d.s >= tip_lo - 1e-6 && d.s <= tip_hi + 1e-6;

        let pick_min_mid = |cands: &[Disc]| -> Option<Disc> {
            let min_w = cands.iter().map(|d| d.w).fold(f64::INFINITY, f64::min);
            if !min_w.is_finite() {
                return None;
            }
            let span_min: Vec<Disc> = self
                .discs
                .iter()
                .copied()
                .filter(|d| (d.w - min_w).abs() <= 1e-4)
                .collect();
            let near_min: Vec<Disc> = cands
                .iter()
                .copied()
                .filter(|d| d.w <= min_w + 1e-4)
                .collect();
            let s_mid = if span_min.len() >= 2 {
                0.5 * (span_min[0].s + span_min[span_min.len() - 1].s)
            } else {
                0.5 * (near_min[0].s + near_min[near_min.len() - 1].s)
            };
            near_min.into_iter().min_by(|a, b| {
                (a.s - s_mid)
                    .abs()
                    .total_cmp(&(b.s - s_mid).abs())
                    .then(a.w.total_cmp(&b.w))
            })
        };

        let clear_not_tip: Vec<Disc> = self
            .discs
            .iter()
            .copied()
            .filter(|d| clear(d) && outside_tip(d) && d.w < thin_limit)
            .collect();
        if let Some(d) = pick_min_mid(&clear_not_tip) {
            return d;
        }

        let clear_all: Vec<Disc> = self
            .discs
            .iter()
            .copied()
            .filter(|d| clear(d) && d.w < thin_limit)
            .collect();
        if let Some(d) = pick_min_mid(&clear_all) {
            return d;
        }

        // an isolated tiny piece (e.g. a 0.3 mm sphere/grain) shorter than two layers with air on
        // both ends is reported at its widest (equator) cross-section
        if self.down.is_air()
            && self.up.is_air()
            && let Some(equator) = self
                .discs
                .iter()
                .copied()
                .filter(|d| d.w < thin_limit)
                .max_by(|a, b| a.w.total_cmp(&b.w))
        {
            return equator;
        }

        // a short wall (< 1 layer) landing on solid on one end and air on the other: report the
        // non-air end (or the thin disc farthest from air)
        if self.down == End::Lands && self.up.is_air() {
            let on_foot: Vec<Disc> = self
                .discs
                .iter()
                .copied()
                .filter(|d| d.s >= bed_floor && d.w < thin_limit)
                .collect();
            if let Some(d) = on_foot.first().copied() {
                return d;
            }
        } else if self.up == End::Lands
            && self.down.is_air()
            && let Some(d) = self.discs.iter().rev().copied().find(|d| d.w < thin_limit)
        {
            return d;
        }

        self.start
    }
}

/// Linearly interpolates `w(s)` along a monotonically increasing `(s, w)` curve
fn interp(curve: &[(f64, f64)], s: f64) -> f64 {
    let i = curve.partition_point(|p| p.0 < s).clamp(1, curve.len() - 1);
    let (a, b) = (curve[i - 1], curve[i]);
    if b.0 == a.0 {
        b.1
    } else {
        a.1 + (b.1 - a.1) * ((s - a.0) / (b.0 - a.0)).clamp(0.0, 1.0)
    }
}

/// Whether `curve` (starting at `s = 0` from the narrow end) opens steadily at `>= OPENS` over
/// every `SKIN` (0.2 mm) window without a flat bar kink
pub(super) fn opens_steadily(curve: &[(f64, f64)], least: f64, is_vanishing_end: bool) -> bool {
    if curve.len() < 2 {
        return false;
    }
    let start = curve[0].1;
    let (total, last) = curve[curve.len() - 1];
    if total <= 0.0 {
        return false;
    }
    // detect a slow/flat bar (`before < OPENS`) that suddenly flares into a wider base
    for &(s, w) in &curve[1..curve.len() - 1] {
        if s <= SLIVER || w <= 2e-3 {
            continue;
        }
        let before = (w - start) / s;
        let after = (last - w) / (total - s).max(1e-9);
        if before < OPENS && after > 2.2 && after > 3.0 * before.max(0.0) && last - w > 0.1 * least
        {
            return is_vanishing_end && is_low_sharp_bump_at(curve, s, w, RIM);
        }
    }
    let enough = last.min(least) * 0.995;
    let n = (total / 0.01).ceil() as usize;
    let steady = (0..n).all(|i| {
        let s = 0.01 * i as f64;
        let to = interp(curve, (s + SKIN).min(total));
        to >= enough || to - interp(curve, s) >= OPENS * SKIN - 2e-4
    });
    steady && last - start >= OPENS * total - 1e-6
}

/// A sharp bump is `< max_h` tall and mid-height `<= 0.55 * foot` (only called for `End::Vanishes`)
fn is_low_sharp_bump(curve: &[(f64, f64)], max_h: f64) -> bool {
    if curve.len() < 2 {
        return false;
    }
    let (total, foot) = curve[curve.len() - 1];
    // if the final tracked disc before vanishing still had positive width `w0 > 0` because the
    // ridge closed steeply inside `SLIVER`, account for the tiny extrapolation to `w = 0` so
    // `mid-height` measures from the true zero-width apex rather than a truncated sample
    let w0 = curve[0].1;
    if w0 > 1e-4 && curve.len() >= 2 {
        let rate = (curve[1].1 - w0) / (curve[1].0 - curve[0].0).max(1e-12);
        if rate > 0.0 {
            let ext = (w0 / rate).min(SLIVER);
            let shifted: Vec<(f64, f64)> = std::iter::once((0.0, 0.0))
                .chain(curve.iter().map(|&(s, w)| (s + ext, w)))
                .collect();
            return is_low_sharp_bump_at(&shifted, total + ext, foot, max_h);
        }
    }
    is_low_sharp_bump_at(curve, total, foot, max_h)
}

fn is_low_sharp_bump_at(curve: &[(f64, f64)], total: f64, foot: f64, max_h: f64) -> bool {
    total < max_h && foot > 0.0 && interp(curve, 0.5 * total) <= 0.55 * foot
}

/// A V-neck is `<= 0.2 mm` tall, starting `<= 0.2 * least`, opening `>= 2 mm/mm`, monotonic
fn is_v_neck(curve: &[(f64, f64)], span: f64, least: f64) -> bool {
    if curve.len() < 2 || span <= 0.0 || span > SKIN {
        return false;
    }
    let low = curve[0].1;
    let high = curve[curve.len() - 1].1;
    low <= V_NECK_MAX_WIDTH * least
        && high - low >= V_NECK_MIN_RATE * span
        && curve.windows(2).all(|w| w[1].1 >= w[0].1 - 1e-3)
}

/// Walks inward from a sharp air end while consecutive segments open by at least `OPENS`,
/// returning the height where the actively-opening tip meets the body of the wall
fn opening_prefix_end(discs: &[Disc], from_top: bool) -> f64 {
    if discs.len() < 2 {
        return if from_top {
            f64::INFINITY
        } else {
            f64::NEG_INFINITY
        };
    }
    if from_top {
        let mut at = discs.len() - 1;
        while at > 0 {
            let ds = discs[at].s - discs[at - 1].s;
            let dw = discs[at - 1].w - discs[at].w;
            if ds <= 1e-9 || dw >= OPENS * ds {
                at -= 1;
            } else {
                if at < discs.len() - 1 && dw > 1e-4 {
                    at -= 1;
                }
                break;
            }
        }
        discs[at].s
    } else {
        let mut at = 0;
        while at + 1 < discs.len() {
            let ds = discs[at + 1].s - discs[at].s;
            let dw = discs[at + 1].w - discs[at].w;
            if ds <= 1e-9 || dw >= OPENS * ds {
                at += 1;
            } else {
                if at > 0 && dw > 1e-4 {
                    at += 1;
                }
                break;
            }
        }
        discs[at].s
    }
}

#[cfg(test)]
mod tests {
    use feruscad_kernel::v2;

    use super::*;

    fn disc(s: f64, w: f64) -> Disc {
        Disc {
            s,
            c: v2(0.0, 0.0),
            w,
            along: v2(1.0, 0.0),
            contacts: [0, 1],
            enclosed: false,
        }
    }

    fn classify(pts: &[(f64, f64)], down: End, up: End, least: f64, rib: Option<f64>) -> Verdict {
        let discs: Vec<Disc> = pts.iter().map(|&(s, w)| disc(s, w)).collect();
        let start = discs[0];
        Profile {
            discs: &discs,
            down,
            up,
            start,
            on_bed: false,
        }
        .classify(least, |_| rib)
    }

    #[test]
    fn rule_1_unknown_end_always_yields_unknown() {
        assert_eq!(
            classify(
                &[(0.0, 0.0), (0.3, 0.5)],
                End::Vanishes,
                End::Unknown,
                0.5,
                None
            ),
            Verdict::Unknown
        );
        assert_eq!(
            classify(
                &[(0.0, 0.0), (0.002, 0.002)],
                End::Unknown,
                End::Arrives,
                0.5,
                None
            ),
            Verdict::Unknown
        );
    }

    #[test]
    fn rule_2_seam_sliver_ignored_when_both_ends_settled() {
        assert_eq!(
            classify(
                &[(4.0, 0.2), (4.004, 0.2)],
                End::Lands,
                End::Lands,
                0.5,
                None
            ),
            Verdict::Wide
        );
        assert!(matches!(
            classify(
                &[(4.0, 0.2), (4.01, 0.2)],
                End::Lands,
                End::Lands,
                0.5,
                None
            ),
            Verdict::Wall { .. }
        ));
    }

    #[test]
    fn rule_3_tip_excuses_steady_taper_and_rejects_pointed_parallel_wall() {
        assert_eq!(
            classify(
                &[(0.0, 0.0), (0.1, 0.1), (0.2, 0.2), (0.5, 0.5)],
                End::Vanishes,
                End::Arrives,
                0.5,
                None
            ),
            Verdict::Tip
        );
        assert_eq!(
            classify(
                &[(0.0, 0.05), (0.2, 0.25), (0.45, 0.5)],
                End::Opens,
                End::Arrives,
                0.5,
                None
            ),
            Verdict::Tip
        );
        assert_eq!(
            classify(
                &[
                    (4.5, 2.0),
                    (5.0, 1.0),
                    (10.0, 1.0),
                    (18.0, 1.0),
                    (18.25, 0.5),
                    (18.5, 0.0),
                ],
                End::Arrives,
                End::Vanishes,
                2.0,
                None
            ),
            Verdict::Wall {
                rib: None,
                s: 10.0,
                w: 1.0,
                c: v2(0.0, 0.0),
            }
        );
    }

    #[test]
    fn rule_4_low_sharp_bump_rejects_any_flat_cap_and_crowned_bar() {
        // genuine 0.2 mm triangular sharp bump closing to zero on plate passes
        assert_eq!(
            classify(
                &[(4.0, 0.4), (4.1, 0.2), (4.2, 0.0)],
                End::Lands,
                End::Vanishes,
                0.5,
                None
            ),
            Verdict::Tip
        );

        // even a tiny 0.038 mm flat cap (< 10% of 0.4 mm foot) is a blunt cap and fails
        assert!(matches!(
            classify(
                &[(4.0, 0.4), (4.15, 0.219), (4.3, 0.038)],
                End::Lands,
                End::Cap(0.038),
                0.5,
                None
            ),
            Verdict::Wall { .. }
        ));

        // 0.3 mm bar with a 0.02 mm pointed crown has mid-height width == foot > 0.55 * foot
        assert!(matches!(
            classify(
                &[(4.0, 0.35), (4.15, 0.35), (4.28, 0.35), (4.3, 0.0)],
                End::Lands,
                End::Vanishes,
                0.5,
                None
            ),
            Verdict::Wall { .. }
        ));
    }

    #[test]
    fn rule_5_v_neck_uses_0_2_least_threshold() {
        assert_eq!(
            classify(
                &[(4.0, 0.05), (4.075, 0.275), (4.15, 0.5)],
                End::Lands,
                End::Arrives,
                0.5,
                None
            ),
            Verdict::Tip
        );
        assert!(matches!(
            classify(
                &[(4.0, 0.25), (4.05, 0.625), (4.1, 1.0)],
                End::Lands,
                End::Arrives,
                1.0,
                None
            ),
            Verdict::Wall { .. }
        ));
    }

    #[test]
    fn rule_6_rib_flips_at_1_mm() {
        assert_eq!(
            classify(
                &[(5.0, 0.1), (5.5, 0.3), (6.0, 0.5)],
                End::Lands,
                End::Arrives,
                0.5,
                Some(0.98)
            ),
            Verdict::Rib(0.98)
        );
        assert!(matches!(
            classify(
                &[(5.0, 0.1), (5.5, 0.3), (6.0, 0.5)],
                End::Lands,
                End::Arrives,
                0.5,
                Some(1.05)
            ),
            Verdict::Wall {
                rib: Some(r),
                ..
            } if (r - 1.05).abs() < 1e-9
        ));
    }
}
