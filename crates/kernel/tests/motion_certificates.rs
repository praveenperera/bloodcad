//! Full-range clearance and adversarial certificates through the kernel API.

use feruscad_kernel::motion_certificate::{
    Certificate, NotClear, Options, Outcome, Unsupported, verify,
};
use feruscad_kernel::{Affine, Axis, BoxPosition, Direction, Motion, PartMove, Solid, block, v3};

const SLIDE: PartMove = PartMove::Slide {
    along: Direction::X,
    ratio: 1.0,
};

fn cube(x: f64, y: f64, z: f64, size: f64) -> Solid {
    block(v3(size, size, size), BoxPosition::Center(v3(x, y, z))).unwrap()
}

fn proof(motion: &Motion, gap: f64) -> Certificate {
    match motion.certify_clearance(gap, Options::default()) {
        Outcome::Holds(certificate) => certificate,
        other => panic!("{other:?}"),
    }
}

fn orbit() -> Motion {
    let hinge = Axis {
        through: v3(2.0, 1.0, 0.0),
        direction: Direction::Z,
    };
    let turn = PartMove::Turn {
        around: hinge,
        ratio: -1.0,
    };
    Motion::new(155.0, -215.0)
        .unwrap()
        .with_part("arm", cube(9.0, 1.0, 0.0, 2.0), &[turn])
        .unwrap()
        .with_part("cover", cube(2.0, 1.0, 4.0, 2.0), &[])
        .unwrap()
}

#[test]
fn a_thin_obstacle_between_coarse_samples_is_found() {
    let moving = cube(0.0, 0.0, 0.0, 0.02);
    let obstacle = cube(3.125, 0.0, 0.0, 0.02);
    for t in 0..=8 {
        let pose = Affine::shift(v3(f64::from(t), 0.0, 0.0));
        assert!(
            moving
                .moved(pose)
                .unwrap()
                .gap_to(&obstacle)
                .unwrap()
                .unwrap()
                > 0.001
        );
    }
    let motion = Motion::new(0.0, 8.0)
        .unwrap()
        .with_part("slider", moving, &[SLIDE])
        .unwrap()
        .with_part("obstacle", obstacle, &[])
        .unwrap();
    let result = motion.certify_clearance(0.001, Options::default());
    assert!(
        matches!(result, Outcome::NotClear(NotClear::Sample { at, gap: Some(0.0), .. })
        if (3.105..3.145).contains(&at)),
        "{result:?}"
    );
}

#[test]
fn a_tangential_slide_certifies_in_one_span() {
    let motion = Motion::new(-100.0, 100.0)
        .unwrap()
        .with_part("slider", cube(0.0, 0.0, 0.0, 2.0), &[SLIDE])
        .unwrap()
        .with_part("obstacle", cube(3.0, 4.0, 0.0, 2.0), &[])
        .unwrap();
    let certificate = proof(&motion, 1.9);
    assert!(verify(&certificate));
    assert_eq!(certificate.pairs[0].spans.len(), 1);
}

#[test]
fn a_reverse_turn_covers_its_closed_range() {
    let certificate = proof(&orbit(), 1.0);
    assert!(verify(&certificate));
    let pair = &certificate.pairs[0];
    assert!(pair.radii[0] > 8.0 && pair.radii[0] < 8.1);
    assert_eq!(pair.radii[1], 0.0);
    assert!(pair.spans.len() > 1);
    assert_eq!(pair.spans.first().unwrap().range[0], -215.0);
    assert_eq!(pair.spans.last().unwrap().range[1], 155.0);
}

#[test]
fn a_turn_can_use_an_oblique_axis() {
    let turn = PartMove::Turn {
        around: Axis {
            through: v3(0.0, 0.0, 0.0),
            direction: Direction::new(v3(2.0, 3.0, 4.0)).unwrap(),
        },
        ratio: 2.5,
    };
    let motion = Motion::new(13.0, 55.0)
        .unwrap()
        .with_part("arm", cube(1.0, 2.0, 0.0, 2.0), &[turn])
        .unwrap()
        .with_part("wall", cube(0.0, 0.0, 10.0, 2.0), &[])
        .unwrap();
    assert!(verify(&proof(&motion, 3.0)));
}

#[test]
fn the_verifier_rejects_tampering() {
    let original = proof(&orbit(), 1.0);
    let changes: [fn(&mut Certificate); 12] = [
        |c| c.pairs.clear(),
        |c| c.pairs[0].parts.swap(0, 1),
        |c| {
            c.pairs[0].spans.remove(1);
        },
        |c| {
            c.pairs[0].spans[1].range[0] += 0.001;
        },
        |c| {
            c.pairs[0].spans[1].range[0] -= 0.001;
        },
        |c| {
            let normal = &mut c.pairs[0].spans[0].normal;
            *normal = normal.map(|x| -x);
        },
        |c| {
            c.pairs[0].spans[0].separation -= 0.001;
        },
        |c| {
            c.pairs[0].spans[0].loss *= 0.99;
        },
        |c| {
            c.pairs[0].radii[0] *= 0.99;
        },
        |c| {
            c.pairs[0].spans[0].normal[0] = f64::NAN;
        },
        |c| {
            c.pairs[0].spans[0].range[0] = f64::NAN;
        },
        |c| {
            c.claim.parts[0].vertices[0][0] = f64::INFINITY;
        },
    ];
    for (i, change) in changes.into_iter().enumerate() {
        let mut modified = original.clone();
        change(&mut modified);
        assert_ne!(modified, original);
        assert!(!verify(&modified), "change {i} passed");
    }
}

#[test]
fn compound_contact_and_exhausted_search_are_explicit() {
    let compound = Motion::new(0.0, 20.0)
        .unwrap()
        .with_part("slider", cube(0.0, 0.0, 0.0, 2.0), &[SLIDE, SLIDE])
        .unwrap()
        .with_part("obstacle", cube(0.0, 4.0, 0.0, 2.0), &[])
        .unwrap();
    assert_eq!(
        compound.certify_clearance(1.0, Options::default()),
        Outcome::Unsupported(Unsupported::Track)
    );

    let touching = orbit().with_touching("arm", "cover", 0.02).unwrap();
    assert_eq!(
        touching.certify_clearance(1.0, Options::default()),
        Outcome::Unsupported(Unsupported::Contact)
    );

    for options in [
        Options {
            max_intervals: 1,
            ..Options::default()
        },
        Options {
            max_depth: 0,
            ..Options::default()
        },
    ] {
        assert_eq!(
            orbit().certify_clearance(1.0, options),
            Outcome::NotClear(NotClear::Exhausted)
        );
    }
}

#[test]
fn every_pair_is_required_including_stationary_pairs() {
    let motion = orbit()
        .with_part("base", cube(2.0, 1.0, -4.0, 2.0), &[])
        .unwrap();
    let mut certificate = proof(&motion, 1.0);
    assert!(verify(&certificate));
    assert_eq!(certificate.pairs.len(), 3);
    assert_eq!(certificate.pairs.pop().unwrap().parts, [1, 2]);
    assert!(!verify(&certificate));
}
