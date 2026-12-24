//! Counterexamples of the models in `proofs/models`, in the real code
//!
//! Each test says what should hold and does not yet. Once it holds, the test fails, and the line
//! with the panic goes

use std::fs;

use tempfile::TempDir;

use super::super::file::File;
use super::super::save::{Leftovers, save, save_on};
use super::FaultCode;
use super::moves::Moves;
use crate::design::Design;
use crate::mm;
use crate::part::Part;
use crate::point::Point3;
use crate::printer::Printer;
use crate::solid::Solid;
use crate::verify::{Exceptions, Verified};

fn blocks(names: &[&str]) -> Verified {
    let part = |name: &&str| {
        let solid = Solid::block(mm(10.0), mm(10.0), mm(10.0), Point3::ORIGIN).unwrap();
        Part::new(name, &solid).unwrap()
    };
    let parts = names.iter().map(part).collect();
    let design = Design::new(&Printer::unmeasured(), parts, vec![], vec![]).unwrap();
    let open = match design.clone().verify(&Exceptions::none()) {
        Ok(verified) => return verified,
        Err(refused) => refused.report.open().map(|a| a.id()).collect::<Vec<_>>(),
    };
    design.verify(&Exceptions::named(open)).unwrap()
}

/// The model `folder` found it as `PlaceStays`
#[test]
#[should_panic(expected = "called `Result::unwrap_err()` on an `Ok` value")]
fn a_part_never_takes_the_place_of_one_that_a_killed_export_wrote_into_the_project() {
    let out = TempDir::new().unwrap();
    blocks(&["one", "two"]).export(out.path()).unwrap();
    // the list of files and then the project file itself have moved
    let disk = Moves::until(2);
    let files = blocks(&["one", "two", "spare"]).files().unwrap();
    save_on(&disk, out.path(), &files, Leftovers::Keep).unwrap_err();
    let project = fs::read(out.path().join("design.3mf")).unwrap();
    assert!(
        project == files[0].bytes(),
        "the project lists the spare part"
    );
    let next = blocks(&["one", "two", "other"]).export(out.path());
    assert_eq!(next.unwrap_err().code, FaultCode::OrderChanged);
}

/// The model `save` found it as `SaysMixed`
#[test]
#[should_panic(expected = "b is new, and all it says is")]
fn a_failed_way_back_names_every_file_that_is_still_new() {
    let out = TempDir::new().unwrap();
    let files =
        |by: &str| ["a", "b", "c"].map(|p| File::new(p, format!("{by} {p}").into_bytes()).unwrap());
    save(out.path(), &files("old"), Leftovers::Keep).unwrap();
    // the list, a and b move, c does not, and a cannot go back
    let disk = Moves::without(&[3, 4]);
    let fault = save_on(&disk, out.path(), &files("new"), Leftovers::Keep).unwrap_err();
    let said = fault.to_string();
    for path in ["a", "b", "c"] {
        let there = out.path().join(path);
        let is_new = fs::read_to_string(&there).unwrap().starts_with("new");
        let is_named = said.contains(&there.display().to_string());
        assert!(
            !is_new || is_named,
            "{path} is new, and all it says is: {said}"
        );
    }
}
