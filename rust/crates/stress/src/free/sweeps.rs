//! Outlines along random paths, whose skins are smooth surfaces

use bloodcad_kernel::{
    FreeSurface, Plane, PlaneName, Profile, ShapeError, SurfaceSweepError, SurfaceSweepOptions,
    SweepError, SweepFrame, SweepOptions, SweepSize, SweepStop, Wire,
};

use crate::swept::cases::{changing_case, guided_case, sweep_case};

/// How far a swing past the outlines may go that no wish allows, in mm
const USUAL_BULGE: f64 = 0.1;

/// The cosine of the largest turn of a path that looks smooth
const SMOOTH: f64 = 1.0 - 1e-9;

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
        let bulge = if seed % 2 == 0 { 6.0 } else { USUAL_BULGE };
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
        match self.options.size {
            SweepSize::Same => Some(1.0),
            SweepSize::To(end) => Some(1.0 + (end - 1.0) * share),
            SweepSize::EasedTo(end) => {
                Some(1.0 + (end - 1.0) * share * share * (3.0 - 2.0 * share))
            }
            _ => None,
        }
    }

    /// Whether an outline has sharp corners
    pub(super) fn has_corners(&self) -> bool {
        Plane::named(PlaneName::Xy, 0.0).is_ok_and(|level| {
            let mut outlines = self.stops.iter().map(|s| &s.profile.loops()[0]);
            outlines.any(|outline| outline.on(level).has_corners())
        })
    }

    /// Whether a refusal is one that this path or this frame explains
    pub(super) fn explains(&self, e: SweepError) -> bool {
        match e {
            // a frame other than the steady one can jump, and a sharp corner has no smooth skin
            SweepError::BadPath => {
                self.path.has_corners() || self.options.frame != SweepFrame::Steady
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
