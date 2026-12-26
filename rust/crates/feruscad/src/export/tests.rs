use crate::report::Basis;
use std::fs;
use std::path::{Path, PathBuf};

use feruscad_kernel::v2;

use super::{checked_delta, report};
use crate::fault::FaultCode;
use crate::plates::{Laid, Spot, Turn};
use crate::print::{File, Leftovers, Lock};
use crate::report::{Subject, Verdict};
use crate::{Design, Exceptions, Part, Point3, Printer, Solid, Verified, mm};

fn two_cubes(exceptions: &Exceptions) -> Verified {
    let cube = Solid::block(mm(10.0), mm(10.0), mm(10.0), Point3::ORIGIN).unwrap();
    let away = Point3::new(mm(50.0), mm(0.0), mm(0.0));
    let parts = vec![
        Part::new("a", &cube).unwrap(),
        Part::new("b", &cube).unwrap().with_place(away).unwrap(),
    ];
    let design = Design::new(&Printer::unmeasured(), parts, vec![], vec![]).unwrap();
    design.verify(exceptions).unwrap()
}

/// Both cubes on one plate, with their middles so far from each other
fn row(x: f64) -> [Laid; 2] {
    [(0, 0.0), (1, x)].map(|(piece, x)| Laid {
        piece,
        spot: Spot {
            plate: 1,
            turn: Turn::None,
            to: v2(x, 0.0),
        },
    })
}

#[test]
fn a_layout_for_a_folder_with_files_is_checked_before_anything_is_written() {
    let verified = two_cubes(&Exceptions::none());
    let judged = |x: f64| verified.report_on([row(x).as_slice()].into_iter());

    let count = verified.report().answers.len();
    let good = judged(12.0).unwrap();
    assert_eq!(good.answers.len(), count);
    let gap = |r: &crate::Report| {
        let mut gaps = r.answers.iter().filter(|a| a.subject == Subject::PlateGap);
        let gap = gaps.next().unwrap().measured.unwrap().value;
        assert!(gaps.next().is_none());
        gap
    };
    // the report is about the plates that are written, and not about those of the first export
    assert_eq!((gap(verified.report()), gap(&good)), (5.0, 2.0));

    for (x, name) in [(9.0, "plate-gap:a+b"), (200.0, "bed:b")] {
        let refused = judged(x).unwrap_err();
        assert_eq!(refused.code, FaultCode::NotVerified);
        assert!(refused.reason.contains(name), "{refused}");
        assert!(refused.hints[0].contains("export anew"));
    }

    // what somebody goes on without counts there too
    let excepted = two_cubes(&Exceptions::named(["bed:b"]));
    let report = excepted.report_on([row(200.0).as_slice()].into_iter());
    let report = report.unwrap();
    let beds = report.answers.iter().filter(|a| a.subject == Subject::Bed);
    let verdicts: Vec<Verdict> = beds.map(|a| a.verdict).collect();
    assert_eq!(
        verdicts,
        [
            Verdict::Holds(Basis::Bounded),
            Verdict::Fails(Basis::Bounded)
        ]
    );
}

#[test]
fn an_export_that_is_ready_has_written_nothing() {
    let verified = two_cubes(&Exceptions::none());
    let folder = tempfile::tempdir().unwrap();
    let [first, second] = ["first", "second"].map(|name| folder.path().join(name));
    let project = second.join("design.3mf");
    let written = verified.export(&second).unwrap();
    assert!(written.files.contains(&project), "{:?}", written.files);

    // one folder takes the files and the other has work of somebody, so neither gets any
    fs::write(&project, "mine").unwrap();
    let ready = verified.ready_export(&first, Leftovers::Keep).unwrap();
    let refused = verified
        .ready_export(&second, Leftovers::Keep)
        .err()
        .unwrap();
    assert_eq!(refused.code, FaultCode::NotOurs);
    assert_eq!(fs::read_dir(&first).unwrap().count(), 0);

    // nobody else can write there until it is done
    let busy = verified.export(&first).unwrap_err();
    assert_eq!(busy.code, FaultCode::Busy);
    let names = |files: &[PathBuf], folder: &Path| -> Vec<PathBuf> {
        let inner = files.iter().map(|own| own.strip_prefix(folder).unwrap());
        inner.map(Path::to_path_buf).collect()
    };
    let export = ready.write().unwrap();
    assert_eq!(names(&export.files, &first), names(&written.files, &second));
    assert!(export.files.iter().all(|own| own.is_file()));
}

#[test]
fn a_foreign_or_tampered_report_is_refused_before_comparison() {
    let files = [File::new(report::PATH, b"original report".to_vec()).unwrap()];
    for was_exported in [false, true] {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        if was_exported {
            Lock::of(folder)
                .unwrap()
                .save(&files, Leftovers::Keep)
                .unwrap();
        }
        let path = folder.join(report::PATH);
        fs::write(&path, b"{ broken").unwrap();

        let lock = Lock::of(folder).unwrap();
        let mut notes = Vec::new();
        let refused = checked_delta(&lock, &files, Leftovers::Keep, &mut notes, || {
            panic!("comparison reached a report that the folder check would refuse")
        })
        .unwrap_err();

        assert_eq!(refused.code, FaultCode::NotOurs);
        assert_eq!(refused.subject, path.display().to_string());
        assert_eq!(fs::read(path).unwrap(), b"{ broken");
    }
}
