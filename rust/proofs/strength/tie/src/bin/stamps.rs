//! Checks or writes `rust/proofs/strength/stamps.txt` for all modeled strength functions

use std::path::Path;
use std::process::ExitCode;

use feruscad_strength_ties::stamps;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let should_write = match args.as_slice() {
        [] => false,
        [flag] if flag == "--write" => true,
        _ => {
            eprintln!("usage: stamps [--write]");
            return ExitCode::from(2);
        }
    };
    let rust = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    if should_write {
        match stamps::write(&rust) {
            Ok(count) => {
                println!("wrote {count} stamps to {}", stamps::LIST);
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("{err}");
                ExitCode::FAILURE
            }
        }
    } else {
        match stamps::check(&rust) {
            Ok(changed) if changed.is_empty() => {
                println!("0 of {} stamped items have changed", stamps::MODELED.len());
                ExitCode::SUCCESS
            }
            Ok(changed) => {
                for line in &changed {
                    println!("out of date: {line}");
                }
                println!(
                    "{} drift(s) across {} stamped items",
                    changed.len(),
                    stamps::MODELED.len()
                );
                ExitCode::FAILURE
            }
            Err(err) => {
                eprintln!("{err}");
                ExitCode::FAILURE
            }
        }
    }
}
