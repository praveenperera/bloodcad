//! The bloodcad command: from a model and its sizes to files for a slicer, or to what has to change

mod args;
mod ends;
mod file;
mod list;
mod look;
mod model;
mod printer;
mod show;
mod values;

use std::io::{self, Write as _};
use std::process::ExitCode;

use clap::Parser as _;
use mimalloc::MiMalloc;

use crate::args::{Args, Command};

#[global_allocator]
static GLOBAL: MiMalloc = MiMalloc;

/// What a command says, and whether it did what it was asked for
pub(crate) struct Answer {
    /// For the standard output
    text: String,
    end: End,
}

/// How a command ends. The number is the exit code
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum End {
    /// It is done
    Done = 0,
    /// The model, its sizes or its design are refused
    Refused = 1,
    /// A file cannot be read or written, or a name is unknown
    Failed = 2,
}

fn main() -> ExitCode {
    let answer = match Args::parse().command {
        Command::Check(job) => model::check(&job),
        Command::Export(job) => model::export(&job),
        Command::List(job) => list::list(&job),
        Command::Fmt { files, check, json } => look::fmt(&files, check, json),
        Command::Explain { code, json } => look::explain(code.as_deref(), json),
        Command::Listing { file, body, json } => look::listing(&file, body.as_deref(), json),
        Command::Calls { word, json } => look::calls(word.as_deref(), json),
    };
    let mut out = io::stdout().lock();
    // a reader that closes early, such as `head`, has what it wants
    match out
        .write_all(answer.text.as_bytes())
        .and_then(|()| out.flush())
    {
        Err(error) if error.kind() != io::ErrorKind::BrokenPipe => {
            ExitCode::from(End::Failed as u8)
        }
        _ => ExitCode::from(answer.end as u8),
    }
}
