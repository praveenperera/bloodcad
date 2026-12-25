//! A funnel whose mouth is a rounded square and whose spout is round

use bloodcad_models::{Funnel, run};
use mimalloc::MiMalloc;

#[global_allocator]
static ALLOCATOR: MiMalloc = MiMalloc;

fn main() -> color_eyre::Result<()> {
    run::<Funnel>()
}
