//! A plate that shows the gaps and allowances of a printer

use feruscad_models::{Calibration, run};
use mimalloc::MiMalloc;

#[global_allocator]
static ALLOCATOR: MiMalloc = MiMalloc;

fn main() -> color_eyre::Result<()> {
    run::<Calibration>()
}
