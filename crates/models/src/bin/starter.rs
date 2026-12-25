//! A box with a lid that drops in

use feruscad_models::{Starter, run};
use mimalloc::MiMalloc;

#[global_allocator]
static ALLOCATOR: MiMalloc = MiMalloc;

fn main() -> color_eyre::Result<()> {
    run::<Starter>()
}
