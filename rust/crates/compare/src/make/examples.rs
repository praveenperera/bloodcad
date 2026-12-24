//! The small examples, which write one or two files where they are run

use std::collections::BTreeMap;
use std::fs::{copy, create_dir_all, read_dir, remove_file};
use std::path::Path;

use super::{Made, MakeError, Maker, Planned, Result};
use crate::frozen::FrozenError;

const EXAMPLES: [&str; 3] = ["bracket", "knob", "label"];

pub(super) fn make(maker: &Maker, folder: &Path) -> Result<Made> {
    let mut cases = Vec::new();
    for example in EXAMPLES {
        let before = files(&maker.blood)?;
        if let Some(old) = before.first() {
            // the examples write into the root of the checkout, so an old file could be taken for a new one
            return Err(MakeError::NotEmpty(maker.blood.join(old)));
        }
        let program = maker.built(example)?;
        maker.run(&program, &[], &maker.blood)?;
        let own = folder.join(example);
        create_dir_all(&own).map_err(FrozenError::io(&own))?;
        let made = files(&maker.blood)?;
        if made.is_empty() {
            return Err(MakeError::Strange(
                example.to_owned(),
                "it wrote no file".to_owned(),
            ));
        }
        for name in made {
            let from = maker.blood.join(&name);
            copy(&from, own.join(&name)).map_err(FrozenError::io(&from))?;
            remove_file(&from).map_err(FrozenError::io(&from))?;
        }
        cases.push(Planned::new(
            example.to_owned(),
            format!("build/{example}"),
        )?);
    }
    Ok(Made {
        cases,
        inputs: BTreeMap::new(),
        has_node: false,
    })
}

/// The STL files in the root of the checkout, which git ignores there
fn files(root: &Path) -> Result<Vec<String>> {
    let mut out = Vec::new();
    for entry in read_dir(root).map_err(FrozenError::io(root))? {
        let name = entry.map_err(FrozenError::io(root))?.file_name();
        let name = name.to_string_lossy();
        if name.ends_with(".stl") {
            out.push(name.into_owned());
        }
    }
    out.sort();
    Ok(out)
}
