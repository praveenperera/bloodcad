//! `feruscad-view`: pictures of parts as PNG files

mod args;
mod folder;
mod program;

use std::io::{Write, stderr, stdout};
use std::process::ExitCode;

use clap::Parser;
use mimalloc::MiMalloc;

use crate::args::Args;

#[global_allocator]
static ALLOCATOR: MiMalloc = MiMalloc;

fn main() -> ExitCode {
    let args = match Args::try_parse_from(args::with_joined_angles(std::env::args_os())) {
        Ok(args) => args,
        Err(e) => e.exit(),
    };
    // nobody may be there to read, and the picture is what counts
    match program::run(args) {
        Ok(text) => {
            let _ = stdout().write_all(text.as_bytes());
            ExitCode::SUCCESS
        }
        Err(e) => {
            let _ = writeln!(stderr(), "feruscad-view: {e}");
            ExitCode::from(e.exit_code())
        }
    }
}
