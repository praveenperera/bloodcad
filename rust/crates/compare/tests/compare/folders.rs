//! Which files belong together, and what cannot be compared at all

use feruscad_check::Limits;
use feruscad_compare::{Asked, Limit, Problem, Sameness, Verdict, What, compare};

use crate::made::{block, close, compared, failing, folder, stl, wrong};

#[test]
fn files_have_the_same_bytes_or_not() {
    let part = stl(&block([0.0; 3], [1.0; 3]));
    let one = folder(&[
        ("a.stl", part.clone()),
        ("pictures/a.png", b"abc".to_vec()),
        ("x.json", b"{}".to_vec()),
    ]);
    let two = folder(&[
        ("a.stl", part),
        ("pictures/a.png", b"abd".to_vec()),
        ("y.json", b"{}".to_vec()),
    ]);
    let asked = Asked {
        bytes: Sameness::Same,
        ..close()
    };
    let c = compared(one.path(), two.path(), &asked);
    let told: Vec<_> = failing(&c)
        .iter()
        .map(|(_, f)| (f.what, f.key.as_deref().unwrap_or("")))
        .collect();
    assert_eq!(
        told,
        [
            (What::Bytes, "pictures/a.png"),
            (What::There, "x.json"),
            (What::There, "y.json")
        ]
    );
    assert_eq!(wrong(&compared(one.path(), one.path(), &asked)), []);
    // nobody has to see the verdict to learn that they differ
    let c = compared(one.path(), two.path(), &close());
    assert_eq!(wrong(&c), []);
    assert!(
        c.to_string()
            .contains("pictures/a.png, 3 bytes and 3 bytes, not the same"),
        "{c}"
    );
}

#[test]
fn single_files_may_have_other_names() {
    let (a, b) = (
        stl(&block([0.0; 3], [1.0; 3])),
        stl(&block([0.0; 3], [1.0, 1.0, 1.5])),
    );
    let own = folder(&[("a.stl", &a), ("b.stl", &a), ("c.STL", &b)]);
    let at = |name: &str| own.path().join(name);
    assert_eq!(wrong(&compared(&at("a.stl"), &at("b.stl"), &close())), []);
    let c = compared(&at("a.stl"), &at("c.STL"), &close());
    assert_eq!(
        wrong(&c),
        [
            What::SurfaceThere,
            What::SurfaceBack,
            What::Bounds,
            What::Center,
            What::Volume,
            What::Area
        ]
    );
}

#[test]
fn what_cannot_be_compared_says_why() {
    let part = stl(&block([0.0; 3], [1.0; 3]));
    let own = folder(&[("a.stl", part), ("a.txt", b"a".to_vec())]);
    let at = |name: &str| own.path().join(name);
    let ask = |a: &str, b: &str| {
        compare(&at(a), &at(b), &close(), &Limits::USUAL).expect_err("they do not go together")
    };
    assert!(matches!(ask("a.stl", ""), Problem::Kinds));
    assert!(matches!(ask("a.stl", "a.txt"), Problem::Formats));
    assert!(matches!(ask("a.stl", "b.stl"), Problem::Io { .. }));
    let (one, two) = (folder(&[("a.txt", "a")]), folder(&[("a.txt", "a")]));
    let every = Asked {
        bytes: Sameness::Same,
        ..close()
    };
    let c = compared(one.path(), two.path(), &every);
    assert_eq!(c.verdict(), Verdict::NothingToCompare);
    // a side without any part is a difference and not nothing
    let c = compared(
        own.path(),
        one.path(),
        &Asked {
            surface: Limit::Any,
            ..close()
        },
    );
    assert_eq!(wrong(&c), [What::Readable]);
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(at("a.stl"), one.path().join("b.stl"))
            .expect("links are allowed");
        let why = compare(one.path(), two.path(), &close(), &Limits::USUAL);
        assert!(matches!(why, Err(Problem::Link(_))));
    }
}
