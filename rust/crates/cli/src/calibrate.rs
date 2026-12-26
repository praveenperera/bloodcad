//! The plate that measures a printer

use crate::args::{CalibrateArgs, ExportArgs, LayoutArgs, ModelArgs};
use crate::model::{Session, export_of};
use crate::{Answer, End};

/// The plate as a model like any other, which the tests of the kits build too
pub const PLATE: &str = include_str!("../../../models/calibration.fcad");

/// How messages call the model, which is in the program and not in a folder
pub const FILE: &str = "calibration.fcad";

/// Writes its files, after the same checks as for any export
pub fn calibrate(args: &CalibrateArgs) -> Answer {
    let export = ExportArgs {
        model: ModelArgs {
            file: FILE.into(),
            sizes: args.sizes.clone(),
            values: None,
            variant: None,
            printer: args.printer.clone(),
            bed_margin: None,
            except: Vec::new(),
            out: args.out.clone(),
            seconds: args.seconds,
            json: args.json,
        },
        layout: LayoutArgs::anew(args.anew),
        step: None,
    };
    let session = Session::of_plate(&export.model);
    let answer = session.and_then(|own| export_of(&own, &export));
    let mut answer = answer.unwrap_or_else(|refusal| refusal);
    if answer.end == End::Done && !args.json {
        answer.text.push_str("Print calibration.3mf, and read it as `feruscad guide printers.md#print-the-calibration-plate` says. The numbers go into printer.json beside your models\n");
    }
    answer
}
