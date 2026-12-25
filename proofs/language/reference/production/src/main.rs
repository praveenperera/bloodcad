//! Reads programs from the standard input, one behind the other, and answers each at once

mod ask;

use std::io::{BufWriter, Write, stdin, stdout};

use feruscad_language_reference::answer::{Answer, Case};

#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() -> std::io::Result<()> {
    if std::env::args().nth(1).as_deref() == Some("calls") {
        return list_calls();
    }
    let mut input = stdin().lock();
    let mut output = BufWriter::new(stdout().lock());
    while let Some(case) = Case::read(&mut input)? {
        // a crash is an answer too, and the worst one
        let answer = std::panic::catch_unwind(|| ask::ask(&case)).unwrap_or_else(|_| {
            let problem = feruscad_language_reference::answer::Problem {
                error: true,
                code: "panic".into(),
                start: 0,
                end: 0,
                size: None,
                message: "the interpreter crashed".into(),
            };
            Answer {
                problems: vec![problem],
                ..Answer::default()
            }
        });
        output.write_all(answer.write().as_bytes())?;
        output.flush()?;
    }
    Ok(())
}

/// The heads of all calls, as `feruscad calls` lists them
fn list_calls() -> std::io::Result<()> {
    let mut output = BufWriter::new(stdout().lock());
    // the codes of faults are only told to those who ask for them. They stand first, as the calls of the language end the list
    let codes = feruscad_lang::calls(Some("FaultCode")).into_iter();
    let codes = codes.filter(|own| own.signature.starts_with("FaultCode."));
    for call in codes.chain(feruscad_lang::calls(None)) {
        writeln!(output, "{}", call.signature)?;
    }
    Ok(())
}
