//! The feruscad command: from a model and its sizes to files for a slicer, or to what has to change

mod args;
mod blame;
mod calibrate;
mod certificate;
mod crash;
mod demo;
mod ends;
mod features;
mod file;
mod growth;
mod guide;
mod init;
mod list;
mod look;
mod measure;
mod model;
mod model_tests;
mod motion;
mod new;
mod notices;
mod optimize;
mod picture;
mod presets;
mod printer;
mod ready;
mod show;
mod values;

use std::io::{self, Write as _};
use std::process::ExitCode;

use clap::Parser as _;
use clap::error::ErrorKind;
use feruscad_lang::diagnostic::Code;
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
    /// The program itself failed, which says nothing about the model
    Crashed = 3,
}

fn main() -> ExitCode {
    let parsed = Args::try_parse();
    let conflict = parsed.as_ref().ok().and_then(|own| own.command.conflict());
    let answer = match conflict.map_or(parsed, Err) {
        Ok(Args { command }) => {
            let (files, json) = (command.files(), command.is_json());
            crash::guarded(&files, json, || answer(command))
        }
        // nothing was parsed, so whether the caller wants JSON is only in the words themselves
        Err(error) if is_mistake(&error) && std::env::args_os().any(|own| own == "--json") => {
            misused(&error)
        }
        Err(error) => error.exit(),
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

/// Whether the caller wrote something wrong, and did not ask for the help or the version
fn is_mistake(error: &clap::Error) -> bool {
    !matches!(
        error.kind(),
        ErrorKind::DisplayHelp | ErrorKind::DisplayVersion
    )
}

/// The refusal of a command line, for a program
fn misused(error: &clap::Error) -> Answer {
    let text = error.render().to_string();
    // the first lines have the mistake, and an empty one parts them from the usage
    let lines = text.lines().take_while(|own| !own.trim().is_empty());
    let lines: Vec<&str> = lines.map(str::trim).collect();
    let message = lines.join(" ");
    let message = message.strip_prefix("error: ").unwrap_or(&message);
    let hint = "`feruscad --help` lists the commands, and with the name of a command before `--help` its options";
    show::failure(Code::BadCommand, message, hint, true)
}

fn answer(command: Command) -> Answer {
    match command {
        Command::Check(job) => model::check(&job),
        Command::Test(job) => model_tests::test(&job),
        Command::Export(job) => model::export(&job),
        Command::Look(job) => picture::look(&job),
        Command::List(job) => list::list(&job),
        Command::Ready(job) => ready::ready(&job),
        Command::Optimize(job) => optimize::optimize(&job),
        Command::Measure(job) => measure::measure(&job),
        Command::Guide(job) => guide::guide(&job),
        Command::Init(job) => init::init(&job),
        Command::Demo(job) => demo::demo(&job),
        Command::New(job) => new::new(&job),
        Command::Calibrate(job) => calibrate::calibrate(&job),
        Command::Notices { json } => notices::notices(json),
        Command::Fmt { files, check, json } => look::fmt(&files, check, json),
        Command::Explain { code, json } => look::explain(code.as_deref(), json),
        Command::Listing { file, body, json } => look::listing(&file, body.as_deref(), json),
        Command::Calls { word, json } => look::calls(word.as_deref(), json),
    }
}
