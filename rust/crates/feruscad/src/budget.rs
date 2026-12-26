//! Limits for everything that a model does

use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use feruscad_kernel as kernel;

use crate::fault::{Fault, Result};

/// What a run of a model may use
///
/// Every step looks at the budget that it runs in. Once a limit is reached the whole run ends with
/// the code `budget`, also when the model catches the fault
///
/// ```
/// use std::time::Duration;
/// use feruscad::{Budget, Point3, Solid, mm};
///
/// let budget = Budget::new().time(Duration::from_secs(10)).triangles(100);
/// let made = budget.run(|| Solid::sphere(mm(10.0), Point3::ORIGIN).or_else(|_| Solid::sphere(mm(1.0), Point3::ORIGIN)));
/// assert_eq!(made.unwrap_err().code.as_str(), "budget");
/// ```
#[derive(Clone, Debug, Default)]
pub struct Budget(kernel::Budget);

impl Budget {
    /// A budget without limits
    pub fn new() -> Self {
        Self::default()
    }

    /// The same with a limit for the time of the whole run
    #[must_use]
    pub fn time(self, most: Duration) -> Self {
        Self(kernel::Budget {
            time: Some(most),
            ..self.0
        })
    }

    /// The same with a limit for the triangles of any one solid
    #[must_use]
    pub fn triangles(self, most: usize) -> Self {
        Self(kernel::Budget {
            triangles: Some(most),
            ..self.0
        })
    }

    /// The same with a flag that another thread sets to end the run
    #[must_use]
    pub fn stop_with(self, flag: Arc<AtomicBool>) -> Self {
        Self(kernel::Budget {
            stop: Some(flag),
            ..self.0
        })
    }

    /// Wrap work for another thread so it inherits this thread's active budgets.
    pub fn inherit<T>(work: impl FnOnce() -> T) -> impl FnOnce() -> T {
        kernel::Budget::inherit(work)
    }

    /// Does the work within the limits
    pub fn run<T>(&self, work: impl FnOnce() -> Result<T>) -> Result<T> {
        self.0
            .run(work)
            .unwrap_or_else(|limit| Err(Fault::of_shape("run", limit.into())))
    }
}
