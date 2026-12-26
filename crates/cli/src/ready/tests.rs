use std::time::Duration;

use feruscad::{Design, Exceptions, Part, PrintedPiece, Printer, Solid, Supports, mm};

use super::orca::PlateTold;
use super::{Checked, FilesTold, Hanging, Look, Looked, Pass, Slicing, in_the_air};

fn checked(slicing: Slicing) -> Checked {
    Checked {
        project: "clip.3mf".into(),
        files: Looked::Done(FilesTold::default()),
        slicing,
        changed: Vec::new(),
        is_starter: false,
    }
}

fn look() -> Look {
    Look {
        walls: 2,
        plates: vec![PlateTold {
            grams: 22.36,
            layers: 125,
            time: Duration::from_secs(9592),
            support: 0.0,
        }],
        problems: Vec::new(),
        hanging: Vec::new(),
        notes: Vec::new(),
    }
}

fn hanging(is_settled: bool) -> Hanging {
    Hanging {
        part: "arm".into(),
        what: "large overhangs".into(),
        is_settled,
    }
}

#[test]
fn only_a_file_that_was_sliced_without_a_problem_is_ready() {
    assert_eq!(checked(Slicing::Done(look())).pass(), Some(Pass::Ready));
    assert_eq!(checked(Slicing::LeftOut).pass(), Some(Pass::NotSliced));
    let starter = Checked {
        is_starter: true,
        ..checked(Slicing::Done(look()))
    };
    assert_eq!(starter.pass(), Some(Pass::Starter));

    let gone = "Docker is not here".to_string();
    for own in [
        checked(Slicing::NotDone(gone.clone())),
        checked(Slicing::Refused(gone.clone())),
        checked(Slicing::Done(Look {
            problems: vec![gone.clone()],
            ..look()
        })),
        checked(Slicing::Done(Look {
            hanging: vec![hanging(true), hanging(false)],
            ..look()
        })),
        Checked {
            changed: vec!["clip.fcad".into()],
            ..checked(Slicing::Done(look()))
        },
        Checked {
            files: Looked::Done(FilesTold {
                notes: Vec::new(),
                faults: vec![gone.clone()],
            }),
            ..checked(Slicing::LeftOut)
        },
        Checked {
            files: Looked::NotDone(gone.clone()),
            ..checked(Slicing::LeftOut)
        },
    ] {
        let mut text = String::new();
        own.text(&mut text);
        assert_eq!(own.pass(), None, "{text}");
        assert!(text.contains("FAIL "), "{text}");
        assert!(!text.contains("READY"), "{text}");
    }
    let settled = checked(Slicing::Done(Look {
        hanging: vec![hanging(true)],
        ..look()
    }));
    assert_eq!(settled.pass(), Some(Pass::Ready));
}

#[test]
fn a_look_that_nobody_took_is_no_fault_of_the_design() {
    let why = || "the disk is full".to_string();
    let unread = |slicing| Checked {
        files: Looked::NotDone(why()),
        ..checked(slicing)
    };
    for (own, is_refused) in [
        (checked(Slicing::NotDone(why())), false),
        (unread(Slicing::LeftOut), false),
        (unread(Slicing::NotDone(why())), false),
        (checked(Slicing::Refused(why())), true),
        (
            checked(Slicing::Done(Look {
                problems: vec![why()],
                ..look()
            })),
            true,
        ),
        (checked(Slicing::Done(look())), false),
    ] {
        let mut text = String::new();
        own.text(&mut text);
        assert_eq!(own.is_refused(), is_refused, "{text}");
    }
}

#[test]
fn only_a_piece_that_settles_its_supports_may_hang_in_the_air() {
    let pieces_of = |specs: &[(&str, bool)]| -> Vec<PrintedPiece> {
        let parts = specs
            .iter()
            .enumerate()
            .map(|(i, &(name, settles))| {
                let solid = Solid::block(
                    mm(10.0),
                    mm(10.0),
                    mm(10.0),
                    (mm(i as f64 * 20.0), mm(0.0), mm(5.0)),
                )
                .expect("a block");
                let part = Part::new(name, &solid).expect("a part");
                if settles {
                    part.with_supports(Supports::Everywhere).unwrap()
                } else {
                    part
                }
            })
            .collect();
        let verified = Design::new(&Printer::unmeasured(), parts, Vec::new(), Vec::new())
            .expect("a design")
            .verify(&Exceptions::none())
            .expect("verified");
        let pieces = verified.pieces().to_vec();
        for (piece, &(_, settles)) in pieces.iter().zip(specs) {
            assert_eq!(piece.settles_supports, settles, "{}", piece.name);
        }
        pieces
    };
    let warning = |name: &str| {
        vec![format!(
            "It seems object {name} has floating regions. Please re-orient the object or enable support generation."
        )]
    };
    for (name, pieces, pass) in [
        ("arm", pieces_of(&[("arm", true)]), Some(Pass::Ready)),
        ("arm", pieces_of(&[("arm", false), ("leg", true)]), None),
        // a warning about something that nobody knows is no yes
        ("head", pieces_of(&[("arm", true)]), None),
    ] {
        let mut own = look();
        own.warn(&warning(name), &pieces);
        assert_eq!(own.hanging.len(), 1);
        assert_eq!(checked(Slicing::Done(own)).pass(), pass, "{name}");
    }
}

#[test]
fn a_plate_tells_its_grams_and_its_time() {
    let mut text = String::new();
    checked(Slicing::Done(look())).text(&mut text);
    assert!(
        text.contains(
            "plate 1: 22.4 g of PLA in 125 layers, 2 h 40 min at slow made-up speeds, with 2 walls and 15% infill\n"
        ),
        "{text}"
    );
}

#[test]
fn a_warning_about_supports_names_its_part() {
    let text = "It seems object top has holes has floating regions. Please re-orient the object or enable support generation.";
    assert_eq!(
        in_the_air(text),
        Some(("top has holes", "floating regions"))
    );
    assert_eq!(in_the_air("It seems object top is large."), None);
}
