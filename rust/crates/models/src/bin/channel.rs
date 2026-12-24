//! A curved cable channel in pieces that a bed can hold

use bloodcad_models::{Channel, run};
use mimalloc::MiMalloc;

#[global_allocator]
static ALLOCATOR: MiMalloc = MiMalloc;

fn main() -> color_eyre::Result<()> {
    run::<Channel>()
}
