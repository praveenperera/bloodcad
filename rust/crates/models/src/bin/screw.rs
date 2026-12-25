//! A screw with a hexagon head, and its nut

use bloodcad_models::{Screw, run};
use mimalloc::MiMalloc;

#[global_allocator]
static ALLOCATOR: MiMalloc = MiMalloc;

fn main() -> color_eyre::Result<()> {
    run::<Screw>()
}
