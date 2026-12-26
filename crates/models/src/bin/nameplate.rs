//! A plate with a name on it

use feruscad_models::{Nameplate, run};
use mimalloc::MiMalloc;

#[global_allocator]
static ALLOCATOR: MiMalloc = MiMalloc;

fn main() -> color_eyre::Result<()> {
    run::<Nameplate>()
}
