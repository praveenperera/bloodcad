//! What every program of a model does

use std::path::PathBuf;

use bloodcad::{Design, Exceptions, Fault, Printer, Result};
use color_eyre::eyre::{OptionExt, WrapErr};

use crate::inputs::Inputs;

/// A part with sizes
pub trait Model: Sized {
    /// The name of its files
    const NAME: &str;

    /// Takes the sizes of the model
    fn read(inputs: &mut Inputs) -> Result<Self>;

    /// Makes the parts, for a printer
    fn build(&self, printer: &Printer) -> Result<Design>;

    /// Reads the sizes and builds the design, which then knows them
    fn design(mut inputs: Inputs, printer: &Printer) -> Result<Design> {
        let model = Self::read(&mut inputs)?;
        let sizes = inputs.finish()?;
        Ok(model
            .build(printer)?
            .with_name(Self::NAME)?
            .with_inputs(sizes))
    }
}

/// Builds and checks a model, and writes its files. The first argument is the folder for them, and
/// the others are sizes such as `width=80mm`
pub fn run<M: Model>() -> color_eyre::Result<()> {
    color_eyre::install()?;
    let mut args = std::env::args().skip(1);
    let folder: PathBuf = args
        .next()
        .ok_or_eyre("the first argument is the folder for the files")?
        .into();
    let design = M::design(Inputs::parse(args)?, &Printer::unmeasured())?;
    let verified = design.verify(&Exceptions::none()).map_err(Fault::from)?;
    let export = verified
        .export(&folder)
        .wrap_err_with(|| format!("the files in {}", folder.display()))?;
    for file in &export.files {
        println!("{}", file.display());
    }
    for note in &export.notes {
        eprintln!("look at {}/{note}", folder.display());
    }
    Ok(())
}
