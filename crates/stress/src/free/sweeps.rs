//! Outlines along random paths, whose skins are smooth surfaces

use feruscad_kernel::{
    FreeSurface, FreeformErrorKind, Plane, PlaneName, Profile, SPECK, ShapeError, Solid,
    SurfaceSweepError, SurfaceSweepOptions, SweepChange, SweepError, SweepFrame, SweepOptions,
    SweepSize, SweepStop, SweepTwist, Wire, sweep, sweep_between,
};

use crate::swept::cases::{changing_case, guided_case, sweep_case};

/// How far a swing past the outlines may go that no wish allows, in mm
const USUAL_BULGE: f64 = 0.1;

/// The cosine of the largest turn of a path that looks smooth
const SMOOTH: f64 = 1.0 - 1e-9;

/// At how many places the bends of a path are measured
const BENDS: u32 = 1000;

/// A bend that leaves less room than this between its middle and the outline looks like an edge, in mm
const NO_ROOM: f64 = 0.5;

/// A path of so many mm may need more places than a surface has
const LONG: f64 = 1000.0;

/// An outline along a path, or several that become each other on the way
#[derive(Clone, Debug)]
pub struct SweepPlan {
    /// The outlines. One that stays the same is there twice
    pub stops: Vec<SweepStop>,
    /// The way that they go
    pub path: Wire,
    /// Everything else about it
    pub options: SurfaceSweepOptions,
    /// The volume inside, where an outline that stays the same keeps its middle on the path
    pub volume: Option<f64>,
    /// What was drawn, for a report
    pub label: String,
}

fn options(own: SweepOptions, bulge: f64) -> SurfaceSweepOptions {
    SurfaceSweepOptions {
        frame: own.frame,
        up: own.up,
        twist: own.twist,
        size: own.size,
        bulge,
        tolerance: own.tolerance,
    }
}

impl SweepPlan {
    /// The outline of a seed of the family `sweeps`, and its volume if it is known
    pub fn plain(seed: u64) -> Result<Self, ShapeError> {
        let own = sweep_case(seed)?;
        let volume = Some(own.volume);
        Ok(Self::along(
            own.profile,
            own.path,
            own.options,
            volume,
            own.label,
        ))
    }

    /// An outline that reaches out to paths beside its way
    pub fn guided(seed: u64) -> Result<Self, ShapeError> {
        let own = guided_case(seed)?;
        Ok(Self::along(
            own.profile,
            own.path,
            own.options,
            None,
            own.label,
        ))
    }

    fn along(
        profile: Profile,
        path: Wire,
        own: SweepOptions,
        volume: Option<f64>,
        label: String,
    ) -> Self {
        let stop = |at: f64| SweepStop {
            profile: profile.clone(),
            at,
        };
        Self {
            stops: vec![stop(0.0), stop(1.0)],
            path,
            options: options(own, USUAL_BULGE),
            volume,
            label,
        }
    }

    /// Outlines that change on the way, with every frame and kind of size. Their sides may swing out
    /// a little less in every second seed
    pub fn changing(seed: u64) -> Result<Self, ShapeError> {
        let own = changing_case(seed)?;
        let bulge = if seed.is_multiple_of(2) {
            6.0
        } else {
            USUAL_BULGE
        };
        Ok(Self {
            label: format!("{} outlines, {:?}", own.stops.len(), own.options),
            stops: own.stops,
            path: own.path,
            options: options(own.options, bulge),
            volume: None,
        })
    }

    /// The skin
    pub fn surface(&self) -> Result<FreeSurface, SurfaceSweepError> {
        if self.path.is_closed() {
            // a ring has one outline, which comes back to where it started
            let outline = &self.stops[0].profile.loops()[0];
            return FreeSurface::sweep(outline, &self.path, &self.options);
        }
        FreeSurface::sweep_between(&self.stops, &self.path, &self.options)
    }

    /// How large the outline is at a share of the way, compared with the start, where that is one
    /// number for all of its sides
    pub(super) fn growth(&self, share: f64) -> Option<f64> {
        self.volume?;
        self.even_growth(share)
    }

    /// How large a single-factor size rule is at a share of the way
    fn even_growth(&self, share: f64) -> Option<f64> {
        match self.options.size {
            SweepSize::Same => Some(1.0),
            SweepSize::To(end) => Some(1.0 + (end - 1.0) * share),
            SweepSize::EasedTo(end) => {
                Some(1.0 + (end - 1.0) * share * share * (3.0 - 2.0 * share))
            }
            _ => None,
        }
    }

    /// How far the outline reaches from the path at a share of the way, in mm
    fn reach_at(&self, share: f64, base: f64) -> f64 {
        if let Some(growth) = self.even_growth(share) {
            return growth * base;
        }
        match &self.options.size {
            SweepSize::Stops(stops) | SweepSize::EvenStops(stops) => {
                let scale = stops
                    .windows(2)
                    .find(|w| share <= w[1].at)
                    .map_or(1.0, |w| w[0].x.max(w[0].y).max(w[1].x.max(w[1].y)));
                scale * base
            }
            SweepSize::WidthTo(guide) | SweepSize::ReachTo(guide) => self
                .path
                .at(share)
                .ok()
                .zip(guide.at(share).ok())
                .map_or(base, |(at, to)| base.max((to - at).len())),
            SweepSize::Guides(all) => {
                let Ok(at) = self.path.at(share) else {
                    return base;
                };
                [&all.right, &all.left, &all.top, &all.bottom]
                    .into_iter()
                    .flatten()
                    .filter_map(|g| g.at(share).ok().map(|to| (to - at).len()))
                    .fold(base, f64::max)
            }
            _ => base,
        }
    }

    /// The matching solid sweep, used to verify orientation, size, guides, and changing outlines
    pub(super) fn solid(&self) -> Result<Solid, SweepError> {
        let own = self.options.solid();
        if self.path.is_closed()
            || (self.stops.len() == 2 && self.stops[0].profile == self.stops[1].profile)
        {
            sweep(&self.stops[0].profile, &self.path, &own)
        } else {
            let change = SweepChange::Smooth {
                bulge: self.options.bulge,
            };
            sweep_between(&self.stops, &self.path, change, &own)
        }
    }

    /// Whether an inner path joint can crease the skin via a curvature jump paired with changing
    /// size, outline, twist, or a non-steady frame
    pub(super) fn may_crease_at_joint(&self) -> bool {
        self.path.curves().len() > 1
            && (self.stops.len() > 2
                || self.stops[0].profile != self.stops[1].profile
                || !matches!(self.options.size, SweepSize::Same)
                || !matches!(self.options.twist, SweepTwist::None)
                || !matches!(self.options.frame, SweepFrame::Steady))
    }

    /// Whether an outline has sharp corners
    pub(super) fn has_corners(&self) -> bool {
        Plane::named(PlaneName::Xy, 0.0).is_ok_and(|level| {
            let mut outlines = self.stops.iter().map(|s| &s.profile.loops()[0]);
            outlines.any(|outline| outline.on(level).has_corners())
        })
    }

    /// Whether the outline reaches past the middle of a bend, where its skin folds over, or nearly so
    pub(super) fn bends_too_tightly(&self) -> bool {
        let Ok(level) = Plane::named(PlaneName::Xy, 0.0) else {
            return false;
        };
        let reach = self.stops.iter().filter_map(|stop| {
            let points = stop.profile.loops()[0]
                .on(level)
                .points(self.options.tolerance);
            let far = points.ok()?.into_iter().map(|p| p.len());
            far.max_by(f64::total_cmp)
        });
        let reach = reach.fold(0.0, f64::max);
        // the turn from one place to the next, compared with the way between them
        let step = 1.0 / f64::from(BENDS);
        let radius = |share: f64| {
            let look = |share| Some((self.path.at(share).ok()?, self.path.tangent(share).ok()?));
            let ((from, before), (to, after)) = (look(share)?, look(share + step)?);
            Some((to - from).len() / (after.vector() - before.vector()).len())
        };
        (0..BENDS).any(|i| {
            let share = f64::from(i) * step;
            radius(share).is_some_and(|radius| radius < self.reach_at(share, reach) + NO_ROOM)
        })
    }

    /// Whether some place of the path has no guide beside it: all of the guide lies on one side of the
    /// plane square to the path there, as where a bent path has a copy of itself beside it
    fn outruns_a_guide(&self) -> bool {
        let guides: Vec<&Wire> = match &self.options.size {
            SweepSize::WidthTo(guide) | SweepSize::ReachTo(guide) => vec![guide],
            SweepSize::Guides(all) => [&all.right, &all.left, &all.top, &all.bottom]
                .into_iter()
                .flatten()
                .collect(),
            _ => return false,
        };
        let looks = |count: u32| (0..=count).map(move |i| f64::from(i) / f64::from(count));
        looks(50).any(|share| {
            let (Ok(at), Ok(way)) = (self.path.at(share), self.path.tangent(share)) else {
                return false;
            };
            guides.iter().any(|guide| {
                let ahead = |s| guide.at(s).map(|p| (p - at).dot(way.vector()));
                let ahead: Vec<f64> = looks(400).filter_map(|s| ahead(s).ok()).collect();
                ahead.iter().all(|&far| far > SPECK) || ahead.iter().all(|&far| far < -SPECK)
            })
        })
    }

    /// Whether the outline can turn nearly at once, where the path almost runs the way that has to
    /// stay up, or its bend goes over to the other side
    pub(super) fn can_spin(&self) -> bool {
        let samples = 200u32;
        let mut shares = (0..=samples).map(|i| f64::from(i) / f64::from(samples));
        match &self.options.frame {
            SweepFrame::Steady => false,
            SweepFrame::Upright(up) => shares.any(|s| {
                self.path
                    .tangent(s)
                    .is_ok_and(|t| t.vector().dot(up.vector()).abs() > 0.9)
            }),
            SweepFrame::Toward(target) => shares.any(|s| {
                let (Ok(at), Ok(way), Ok(to)) =
                    (self.path.at(s), self.path.tangent(s), target.at(s))
                else {
                    return true;
                };
                let arm = to - at;
                let far = arm.len();
                far < 0.5 || arm.dot(way.vector()).abs() > 0.9 * far
            }),
            SweepFrame::Bending => {
                let tangents: Vec<_> = shares
                    .filter_map(|s| self.path.tangent(s).ok().map(|t| t.vector()))
                    .collect();
                let bends: Vec<_> = tangents.windows(2).map(|w| w[1] - w[0]).collect();
                if bends.iter().all(|b| b.len() < 1e-4) {
                    return false;
                }
                bends.iter().any(|b| b.len() < 1e-4)
                    || bends
                        .windows(2)
                        .any(|w| w[0].dot(w[1]) < 0.5 * w[0].len() * w[1].len())
            }
        }
    }

    /// Whether the path winds through many turns, where holding 0.002 mm can exceed the spot limit
    fn winds_far(&self) -> bool {
        let samples = 400u32;
        let tangents: Vec<_> = (0..=samples)
            .filter_map(|i| self.path.tangent(f64::from(i) / f64::from(samples)).ok())
            .map(|t| t.vector())
            .collect();
        let turn: f64 = tangents.windows(2).map(|w| (w[1] - w[0]).len()).sum();
        turn > 6.0 * std::f64::consts::TAU
    }

    /// Whether a refusal is one that this path or this frame explains
    pub(super) fn explains(&self, e: SurfaceSweepError) -> bool {
        match e {
            // a frame that jumps, and a sharp corner, have no smooth skin
            SurfaceSweepError::Sweep(SweepError::BadPath) => {
                self.path.has_corners() || self.can_spin() || self.outruns_a_guide()
            }
            SurfaceSweepError::Sweep(SweepError::TurnsBack { .. }) => self.path.has_corners(),
            SurfaceSweepError::Surface(e) if e.kind == FreeformErrorKind::TooFine => {
                self.path.length() > LONG || self.winds_far() || self.can_spin()
            }
            _ => false,
        }
    }
}

/// Whether something turns at once
trait Corners {
    fn has_corners(&self) -> bool;
}

impl Corners for Wire {
    fn has_corners(&self) -> bool {
        let curves = self.curves();
        let closing = self
            .is_closed()
            .then(|| (curves[curves.len() - 1], curves[0]));
        let joints = curves.windows(2).map(|w| (w[0], w[1])).chain(closing);
        joints
            .map(|(a, b)| a.tangent(1.0).vector().dot(b.tangent(0.0).vector()))
            .any(|turn| turn < SMOOTH)
    }
}
