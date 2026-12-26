//! Whether each case of this folder has a reference that belongs to it, so that somebody can judge an answer to it

use std::path::Path;

use strength_judge::Trouble;
use strength_judge::reference::has_inner_edges;
use strength_judge::rounded::Stored;
use strength_judge::surface::Surface;

fn missing(folder: &Path, name: &str) -> Result<Option<&'static str>, Trouble> {
    let own = Stored::read_with_twin(folder, name)?;
    let Some(expected) = &own.expected else {
        return Ok(Some("has no reference for its part and text"));
    };
    let is_open =
        expected.beside_inner.is_none() && has_inner_edges(&Surface::read(&own.stl)?, &own.case)?;
    Ok(is_open.then_some("has a reference that says nothing about its inner edges"))
}

#[test]
fn each_case_has_a_whole_reference() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let (mut count, mut wrong) = (0, vec![]);
    for folder in ["cases", "published", "bench", "wall"].map(|own| here.join(own)) {
        for file in folder.read_dir().unwrap() {
            let file = file.unwrap().path();
            let name = file.file_stem().unwrap().to_str().unwrap();
            // a text of a case names its part, and tables of other things lie beside them
            let is_case = file.extension().is_some_and(|own| own == "txt")
                && std::fs::read_to_string(&file).unwrap().starts_with("part ");
            if !is_case {
                continue;
            }
            count += 1;
            if let Some(why) = missing(&folder, name).unwrap() {
                wrong.push(format!("{name} {why}"));
            }
        }
    }
    assert!(count > 100, "only {count} cases");
    assert!(wrong.is_empty(), "{wrong:#?}");
}
