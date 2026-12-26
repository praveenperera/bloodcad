//! Standard hardware has the sizes of its tables, and a design with it holds only when all fits

use feruscad::{
    BallBearing, Design, Direction, DriveTool, Exceptions, Fastener, FastenerInstall, FastenerKind,
    FastenerRules, HeatSetInsert, HexNut, HoleFit, HoleOptions, Length, Medium, MetricSize, Move,
    NemaFrame, NemaMotor, Part, Point3, Printer, Report, Requirement, Solid, SpringInstall,
    StandardSpring, Subject, ThreadOptions, ThreadSize, Verdict, Washer, degrees, mm,
    thread_flank_clearance,
};
use feruscad_kernel::Interference;

const KINDS: [FastenerKind; 4] = [
    FastenerKind::SocketHeadCap,
    FastenerKind::ButtonHead,
    FastenerKind::Countersunk,
    FastenerKind::HexBolt,
];

fn at(x: f64, y: f64, z: f64) -> Point3 {
    Point3::new(mm(x), mm(y), mm(z))
}

/// A plate from one height to another, around the z axis
fn slab(width: f64, low: f64, high: f64) -> Solid {
    let center = at(0.0, 0.0, f64::midpoint(low, high));
    Solid::block(mm(width), mm(width), mm(high - low), center).unwrap()
}

/// An upright hole from one height to another
fn bored(solid: &Solid, diameter: f64, low: f64, high: f64) -> Solid {
    let tool = Solid::cylinder(mm(diameter / 2.0), mm(high - low), at(0.0, 0.0, low)).unwrap();
    solid.cut(&tool).unwrap()
}

fn part(name: &str, solid: &Solid) -> Part {
    Part::new(name, solid).unwrap()
}

fn report(parts: &[Part], rules: Vec<Requirement>) -> Report {
    let design = Design::new(&Printer::unmeasured(), parts.to_vec(), vec![], rules).unwrap();
    match design.verify(&Exceptions::none()) {
        Ok(verified) => verified.report().clone(),
        Err(refused) => refused.report.clone(),
    }
}

/// The verdict and the text of the only answer whose ID ends so
fn told(report: &Report, subject: Subject, end: &str) -> (Verdict, String) {
    let found: Vec<_> = report
        .answers
        .iter()
        .filter(|own| own.subject == subject && own.id().ends_with(end))
        .collect();
    assert_eq!(found.len(), 1, "{end} in {report}");
    (found[0].verdict, found[0].to_string())
}

/// Every answer about hardware holds
fn assert_holds(report: &Report) {
    let about = [Subject::Fastener, Subject::ToolAccess, Subject::Spring];
    let own: Vec<_> = report
        .answers
        .iter()
        .filter(|own| about.contains(&own.subject))
        .collect();
    assert!(!own.is_empty());
    for answer in own {
        assert_eq!(answer.verdict, Verdict::Holds, "{answer}");
    }
}

/// Only these questions about hardware fail
fn assert_fails(report: &Report, wanted: &[&str]) {
    let failing: Vec<String> = report
        .answers
        .iter()
        .filter(|own| own.verdict != Verdict::Holds)
        .map(|own| {
            assert_eq!(own.verdict, Verdict::Fails, "{own}");
            let id = own.id();
            match own.subject {
                Subject::Fastener => id.rsplit('/').next().unwrap().into(),
                other => other.as_str().into(),
            }
        })
        .collect();
    assert_eq!(failing, wanted, "{report}");
}

/// A lid on a base with the hole of a screw through both, whose thread is in the base
struct Joint {
    screw: Fastener,
    options: HoleOptions,
    lid: Solid,
    base: Solid,
    medium: Medium,
    rules: FastenerRules,
}

impl Joint {
    /// A lid of 6 mm on a base of 20 mm, both 20 mm wide
    fn new(kind: FastenerKind, size: MetricSize, length: f64) -> Self {
        Self {
            screw: Fastener::new(kind, size, mm(length)).unwrap(),
            options: HoleOptions::default(),
            lid: slab(20.0, 0.0, 6.0),
            base: slab(20.0, -20.0, 0.0),
            medium: Medium::Plastic,
            rules: FastenerRules::default(),
        }
    }

    fn seat(&self) -> Point3 {
        self.screw
            .seat_below(at(0.0, 0.0, 6.0), -Direction::Z, &self.options)
    }

    /// Both parts with their holes, and the screw in them
    fn made(&self) -> (Vec<Part>, FastenerInstall) {
        let seat = self.seat();
        let options = HoleOptions {
            grip: Some(seat.z),
            ..self.options
        };
        let hole = self.screw.hole(&options).unwrap().moved(seat).unwrap();
        self.with_holes(
            &self.lid.cut(&hole).unwrap(),
            &self.base.cut(&hole).unwrap(),
        )
    }

    fn with_holes(&self, lid: &Solid, base: &Solid) -> (Vec<Part>, FastenerInstall) {
        let parts = vec![part("lid", lid), part("base", base)];
        let install = FastenerInstall::new(
            self.screw,
            self.seat(),
            -Direction::Z,
            &parts[0],
            &parts[1],
            self.medium,
        )
        .unwrap()
        .with_rules(self.rules)
        .unwrap();
        (parts, install)
    }

    fn report(&self) -> Report {
        let (parts, install) = self.made();
        report(&parts, vec![install.into()])
    }
}

#[test]
fn heads_have_the_sizes_of_their_standards() {
    use FastenerKind::{ButtonHead, Countersunk, HexBolt, SocketHeadCap};
    use MetricSize::{M2, M2_5, M3, M4, M5, M8, M10};
    for (kind, size, diameter, height, across) in [
        (SocketHeadCap, M2, 3.8, 2.0, 1.5),
        (SocketHeadCap, M2_5, 4.5, 2.5, 2.0),
        (SocketHeadCap, M3, 5.5, 3.0, 2.5),
        (SocketHeadCap, M4, 7.0, 4.0, 3.0),
        (SocketHeadCap, M10, 16.0, 10.0, 8.0),
        (ButtonHead, M3, 5.7, 1.65, 2.0),
        (ButtonHead, M8, 14.0, 4.4, 5.0),
        (Countersunk, M3, 6.72, 1.86, 2.0),
        (Countersunk, M5, 11.2, 3.1, 3.0),
        (HexBolt, M3, 6.350_852_961, 2.0, 5.5),
        (HexBolt, M10, 18.475_208_614, 6.4, 16.0),
    ] {
        let head = Fastener::new(kind, size, mm(20.0)).unwrap().head();
        assert!((head.diameter - mm(diameter)).abs() < mm(1e-6), "{head:?}");
        assert_eq!(head.height, mm(height));
        assert_eq!(head.across_flats, mm(across));
        assert_eq!(head.across_corners.is_some(), kind == HexBolt);
        assert_eq!(head.socket_depth.is_none(), kind == HexBolt);
    }
    // a cone of 90 degrees goes from the head to the shank
    for size in MetricSize::ALL {
        let head = Fastener::new(Countersunk, size, mm(20.0)).unwrap().head();
        let cone = (head.diameter - size.diameter()) * 0.5;
        assert!((cone - head.height).abs() < mm(0.006), "{size}");
    }
    let small = Fastener::new(ButtonHead, M2, mm(10.0)).unwrap_err();
    assert!(small.to_string().contains("starts at M3"), "{small}");
    assert!(Fastener::new(SocketHeadCap, M3, mm(0.0)).is_err());
    assert!(Fastener::new(Countersunk, M3, mm(1.9)).is_err());
    assert_eq!(MetricSize::of(mm(2.5)).unwrap(), M2_5);
    assert!(MetricSize::of(mm(7.0)).is_err());
}

#[test]
fn screws_are_solids_of_their_size_that_fit_into_their_own_holes() {
    for kind in KINDS {
        for size in [MetricSize::M3, MetricSize::M5, MetricSize::M10] {
            let screw = Fastener::new(kind, size, mm(20.0)).unwrap();
            let solid = screw.solid().unwrap();
            let (low, high) = (solid.bounds().low().z, solid.bounds().high().z);
            let top = match kind {
                FastenerKind::Countersunk => mm(0.0),
                _ => screw.head().height,
            };
            assert!((low - mm(-20.0)).abs() < mm(1e-9), "{screw}");
            // the socket takes the highest place of a dome
            let less = match kind {
                FastenerKind::ButtonHead => top * 0.15,
                _ => mm(1e-9),
            };
            assert!((high - top).abs() < less, "{screw}: {high}");
            assert!((solid.bounds().size().x - screw.head().diameter).abs() < mm(0.03));
            assert_eq!(solid.kernel().shell_count(), 1);
            // a head and a shank, less the socket
            let hole = screw.hole(&HoleOptions::default()).unwrap();
            let outside = solid.kernel().cut(hole.kernel());
            let left = outside.map_or(0.0, |own| own.volume());
            assert!(left < 0.2, "{screw}: {left}");
            assert!(hole.volume() > solid.volume());
        }
    }
}

#[test]
fn tools_get_a_straight_room_above_the_head() {
    let screw = Fastener::new(FastenerKind::SocketHeadCap, MetricSize::M4, mm(16.0)).unwrap();
    let room = screw.tool_room(DriveTool::HexKey, mm(30.0)).unwrap();
    assert!((room.bounds().high().z - mm(34.0)).abs() < mm(1e-9));
    assert!((room.bounds().low().z - mm(4.05)).abs() < mm(1e-9));
    // the corners of a key of 3 mm
    assert!((room.bounds().size().x - mm(3.4641)).abs() < mm(0.02));
    assert!(screw.tool_room(DriveTool::Socket, mm(30.0)).is_err());

    let bolt = Fastener::new(FastenerKind::HexBolt, MetricSize::M6, mm(20.0)).unwrap();
    let room = bolt.tool_room(bolt.tool(), mm(30.0)).unwrap();
    assert!((room.bounds().size().x - mm(14.7)).abs() < mm(0.02));
    // it goes around the head
    assert!(room.bounds().low().z < mm(0.1));
    assert!(bolt.tool_room(DriveTool::HexKey, mm(30.0)).is_err());
    assert!(bolt.tool_room(DriveTool::Round(mm(0.0)), mm(30.0)).is_err());
}

#[test]
fn nuts_washers_and_inserts_have_the_sizes_of_their_tables() {
    let nut = HexNut(MetricSize::M3);
    assert_eq!((nut.across_flats(), nut.height()), (mm(5.5), mm(2.4)));
    assert_eq!(nut.across_corners(), mm(6.01));
    assert_eq!(HexNut(MetricSize::M8).height(), mm(6.8));
    let size = nut.solid().unwrap().bounds().size();
    assert!((size.y - mm(5.5)).abs() < mm(1e-9) && (size.z - mm(2.4)).abs() < mm(1e-9));

    let washer = Washer(MetricSize::M5);
    let known = (washer.hole(), washer.diameter(), washer.thickness());
    assert_eq!(known, (mm(5.3), mm(10.0), mm(1.0)));
    assert!((washer.solid().unwrap().bounds().size().z - mm(1.0)).abs() < mm(1e-9));

    let insert = HeatSetInsert::new(MetricSize::M3).unwrap();
    assert_eq!(insert.diameter(), mm(4.6));
    assert_eq!(insert.length(), mm(5.7));
    assert_eq!(insert.hole_diameter(), mm(4.0));
    assert!((insert.boss_diameter() - mm(7.8)).abs() < mm(1e-9));
    assert!((insert.solid().unwrap().bounds().low().z - mm(-5.7)).abs() < mm(1e-9));
    assert!((insert.hole(mm(1.0)).unwrap().bounds().low().z - mm(-6.7)).abs() < mm(1e-9));
    assert!(HeatSetInsert::new(MetricSize::M10).is_err());
}

#[test]
fn motors_and_bearings_have_the_sizes_of_their_tables() {
    for (frame, width, spacing, screw, pilot, shaft) in [
        (NemaFrame::Nema14, 35.2, 26.0, MetricSize::M3, 22.0, 5.0),
        (NemaFrame::Nema17, 42.3, 31.0, MetricSize::M3, 22.0, 5.0),
        (NemaFrame::Nema23, 57.0, 47.14, MetricSize::M5, 38.1, 6.35),
    ] {
        let motor = NemaMotor::new(frame);
        assert_eq!(motor.width(), mm(width));
        assert_eq!(motor.screw_spacing(), mm(spacing));
        assert_eq!(motor.screw(), screw);
        assert_eq!(motor.pilot_diameter(), mm(pilot));
        assert_eq!(motor.shaft_diameter(), mm(shaft));
        let solid = motor.solid().unwrap();
        assert!((solid.bounds().size().x - mm(width)).abs() < mm(1e-9));
        assert!((solid.bounds().high().z - motor.shaft_length).abs() < mm(1e-9));
        // a plate with the holes goes over the pilot, and the screws have their way
        let plate = slab(width, 0.0, 5.0);
        let holes = motor.mount(mm(5.0), HoleFit::Medium, mm(0.2)).unwrap();
        let plate = plate.cut(&holes).unwrap();
        let shared = plate.kernel().interference(solid.kernel(), 0.0).unwrap();
        assert!(matches!(shared, Interference::Touching(_)), "{shared:?}");
        let corner = motor.screw_places()[0];
        assert!((corner.x - mm(spacing / 2.0)).abs() < mm(1e-9));
        let near = feruscad_kernel::v3(corner.x.in_mm(), corner.y.in_mm(), 2.5);
        assert!(!plate.kernel().contains(near));
    }

    for (number, bore, outer, width) in [
        ("608", 8.0, 22.0, 7.0),
        ("623", 3.0, 10.0, 4.0),
        ("624", 4.0, 13.0, 5.0),
        ("625", 5.0, 16.0, 5.0),
        ("626", 6.0, 19.0, 6.0),
        ("6000", 10.0, 26.0, 8.0),
        ("6004", 20.0, 42.0, 12.0),
        ("6800", 10.0, 19.0, 5.0),
        ("6805", 25.0, 37.0, 7.0),
    ] {
        let bearing = BallBearing::numbered(number).unwrap();
        assert_eq!((bearing.bore(), bearing.outer()), (mm(bore), mm(outer)));
        assert_eq!(bearing.width(), mm(width));
        let size = bearing.solid().unwrap().bounds().size();
        assert!((size.x - mm(outer)).abs() < mm(0.02));
        assert!((size.z - mm(width)).abs() < mm(1e-9));
    }
    assert_eq!(BallBearing::ALL.len(), 16);
    assert!(BallBearing::numbered("6299").is_err());
}

#[test]
fn a_clean_joint_of_each_kind_of_screw_holds() {
    for size in [MetricSize::M3, MetricSize::M4] {
        for kind in KINDS {
            let mut joint = Joint::new(kind, size, 16.0);
            if kind == FastenerKind::HexBolt {
                // the counterbore for a socket is wide
                joint.lid = slab(30.0, 0.0, 6.0);
            }
            joint.options.is_recessed = kind != FastenerKind::HexBolt;
            let found = joint.report();
            assert_holds(&found);
            assert!(
                told(&found, Subject::ToolAccess, "/-z")
                    .1
                    .contains("is free")
            );
        }
    }
    // the thread is as long as the screw goes into the base
    let found = Joint::new(FastenerKind::Countersunk, MetricSize::M4, 16.0).report();
    let (_, text) = told(&found, Subject::Fastener, "/thread");
    assert!(
        text.contains("/thread: 10mm (should be at least 6mm)"),
        "{text}"
    );
}

#[test]
fn a_joint_holds_wherever_it_points() {
    let (parts, install) = Joint::new(FastenerKind::Countersunk, MetricSize::M4, 16.0).made();
    let turn = Move::turn(degrees(37.0), Direction::toward(at(1.0, 2.0, 0.5)).unwrap())
        .then(at(40.0, -7.0, 3.0));
    let moved: Vec<Part> = parts
        .iter()
        .map(|own| {
            part(
                own.name().as_str(),
                &own.bodies()[0].solid().moved(turn).unwrap(),
            )
        })
        .collect();
    let turned = |p: Point3| {
        let dot = Solid::block(mm(1.0), mm(1.0), mm(1.0), p).unwrap();
        dot.moved(turn).unwrap().centroid()
    };
    let (seat, tip) = (turned(at(0.0, 0.0, 6.0)), turned(at(0.0, 0.0, 5.0)));
    let into = Direction::toward(tip - seat).unwrap();
    let screw = install.fastener();
    let install =
        FastenerInstall::new(screw, seat, into, &moved[0], &moved[1], Medium::Plastic).unwrap();
    // the parts stand on an edge now, so only the screw counts
    assert_holds(&report(&moved, vec![install.into()]));
}

#[test]
fn a_shallow_countersink_lets_the_head_stand_out() {
    let joint = Joint::new(FastenerKind::Countersunk, MetricSize::M4, 16.0);
    let hole = joint.screw.hole(&HoleOptions::default()).unwrap();
    // the tool stands 1 mm too high
    let lid = joint
        .lid
        .cut(&hole.moved(at(0.0, 0.0, 7.0)).unwrap())
        .unwrap();
    let (_, install) = joint.made();
    let base = joint.made().0[1].bodies()[0].solid().clone();
    let (parts, own) = joint.with_holes(&lid, &base);
    assert_eq!(own, install);
    let found = report(&parts, vec![own.clone().into()]);
    assert_fails(&found, &["head"]);
    let (_, text) = told(&found, Subject::Fastener, "/head");
    assert!(text.contains("is how far the head stands out"), "{text}");
    assert!(
        text.contains("and 6.9") && text.contains("of the countersink in lid"),
        "{text}"
    );
    let measured = found
        .answers
        .iter()
        .find(|own| own.id().ends_with("/head"))
        .and_then(|own| own.measured)
        .unwrap();
    let out: Length = measured.typed().unwrap();
    assert!((out - mm(1.0)).abs() < mm(0.03), "{out}");

    let rules = FastenerRules {
        may_stand_out: true,
        ..FastenerRules::default()
    };
    let own = own.with_rules(rules).unwrap();
    assert_holds(&report(&parts, vec![own.into()]));
}

#[test]
fn a_countersink_of_another_angle_does_not_carry_the_head() {
    let joint = Joint::new(FastenerKind::Countersunk, MetricSize::M4, 16.0);
    let (parts, _) = joint.made();
    // as wide as the head at the face, and 60 degrees steep
    let cone = Solid::cone(mm(0.0), mm(4.48), mm(7.76), at(0.0, 0.0, -1.76)).unwrap();
    let lid = bored(&joint.lid.cut(&cone).unwrap(), 4.5, -1.0, 7.0);
    let (parts, install) = joint.with_holes(&lid, parts[1].bodies()[0].solid());
    let found = report(&parts, vec![install.into()]);
    let (verdict, text) = told(&found, Subject::Fastener, "/head");
    assert_eq!(verdict, Verdict::Fails, "{text}");
    assert!(text.contains("90 degrees"), "{text}");
}

#[test]
fn a_counterbore_is_wide_and_deep_enough() {
    let joint = Joint::new(FastenerKind::SocketHeadCap, MetricSize::M3, 16.0);
    let base = joint.made().0[1].bodies()[0].solid().clone();
    let through = bored(&joint.lid, 3.4, -1.0, 7.0);
    let head = |lid: &Solid| {
        let (parts, install) = joint.with_holes(lid, &base);
        let found = report(&parts, vec![install.into()]);
        told(&found, Subject::Fastener, "/head")
    };
    let (verdict, text) = head(&bored(&through, 6.5, 3.0, 7.0));
    assert_eq!(verdict, Verdict::Holds, "{text}");
    let (verdict, text) = head(&bored(&through, 5.2, 3.0, 7.0));
    assert_eq!(verdict, Verdict::Fails, "{text}");
    assert!(text.contains("Make the counterbore wider"), "{text}");

    // 2 mm deep, so the head of 3 mm stands out by 1 mm
    let shallow = slab(20.0, 0.0, 5.0);
    let shallow = bored(&bored(&shallow, 3.4, -1.0, 6.0), 6.5, 3.0, 6.0);
    let (verdict, text) = head(&shallow);
    assert_eq!(verdict, Verdict::Fails, "{text}");
    assert!(
        text.contains("/head: 2mm (should be at least 3mm)"),
        "{text}"
    );

    // a hole as wide as the head carries nothing
    let (verdict, text) = head(&bored(&joint.lid, 6.0, -1.0, 7.0));
    assert_eq!(verdict, Verdict::Fails, "{text}");
    assert!(text.contains("to rest on"), "{text}");
}

#[test]
fn a_head_on_a_flat_face_needs_no_counterbore() {
    let mut joint = Joint::new(FastenerKind::ButtonHead, MetricSize::M4, 16.0);
    joint.options.is_recessed = false;
    let found = joint.report();
    assert_holds(&found);
    let (_, text) = told(&found, Subject::Fastener, "/head");
    assert!(text.contains("rests on a face of lid"), "{text}");
}

#[test]
fn a_short_thread_does_not_hold() {
    // 2 mm in the base
    let joint = Joint::new(FastenerKind::Countersunk, MetricSize::M4, 8.0);
    let found = joint.report();
    assert_fails(&found, &["thread"]);
    let (_, text) = told(&found, Subject::Fastener, "/thread");
    assert!(
        text.contains("/thread: 2mm (should be at least 6mm)"),
        "{text}"
    );

    // metal holds with one diameter, and a design may ask for its own length
    let mut joint = Joint::new(FastenerKind::Countersunk, MetricSize::M4, 11.0);
    assert_fails(&joint.report(), &["thread"]);
    joint.medium = Medium::Metal;
    assert_holds(&joint.report());
    joint.medium = Medium::Plastic;
    joint.rules.engagement = Some(mm(5.0));
    assert_holds(&joint.report());
    // a clearance hole all the way holds nothing
    let hole = joint.screw.hole(&joint.options).unwrap();
    let hole = hole.moved(joint.seat()).unwrap();
    let (parts, install) = joint.with_holes(
        &joint.lid.cut(&hole).unwrap(),
        &joint.base.cut(&hole).unwrap(),
    );
    assert_fails(&report(&parts, vec![install.into()]), &["thread"]);
}

#[test]
fn a_thread_that_is_cut_already_holds_with_all_of_its_length() {
    let mut joint = Joint::new(FastenerKind::SocketHeadCap, MetricSize::M10, 30.0);
    joint.lid = slab(40.0, 0.0, 14.0);
    joint.base = slab(40.0, -30.0, 0.0);
    let size = ThreadSize {
        diameter: mm(10.0),
        pitch: mm(1.5),
        length: mm(30.0),
        clearance: mm(0.2),
    };
    let cutter = Solid::thread_cutter(size, &ThreadOptions::default()).unwrap();
    let base = joint.base.cut(&cutter.moved(at(0.0, 0.0, -30.0)).unwrap());
    let screw = joint.screw;
    let seat = at(0.0, 0.0, 4.0);
    let hole = screw.hole(&joint.options).unwrap().moved(seat).unwrap();
    let parts = [
        part("lid", &joint.lid.cut(&hole).unwrap()),
        part("base", &base.unwrap()),
    ];
    let install = FastenerInstall::new(
        screw,
        seat,
        -Direction::Z,
        &parts[0],
        &parts[1],
        Medium::Plastic,
    );
    let found = report(&parts, vec![install.unwrap().into()]);
    assert_holds(&found);
    let engaged = found
        .answers
        .iter()
        .find(|own| own.id().ends_with("/thread"))
        .and_then(|own| own.measured)
        .unwrap();
    let engaged: Length = engaged.typed().unwrap();
    // 26 mm less the slope at the mouth
    assert!(engaged > mm(24.0) && engaged < mm(26.1), "{engaged}");
}

#[test]
fn a_screw_may_not_meet_the_end_of_its_hole() {
    let joint = Joint::new(FastenerKind::Countersunk, MetricSize::M4, 16.0);
    let lid = joint.made().0[0].bodies()[0].solid().clone();
    // the tip is at -10 mm
    let tip = |deep: f64| {
        let base = bored(&joint.base, 3.3, -deep, 1.0);
        let (parts, install) = joint.with_holes(&lid, &base);
        told(
            &report(&parts, vec![install.into()]),
            Subject::Fastener,
            "/tip",
        )
    };
    assert_eq!(tip(11.0).0, Verdict::Holds);
    let (verdict, text) = tip(10.2);
    assert_eq!(verdict, Verdict::Fails, "{text}");
    assert!(
        text.contains("/tip: 0.2mm (should be at least 0.7mm)"),
        "{text}"
    );
    let (verdict, text) = tip(8.0);
    assert_eq!(verdict, Verdict::Fails, "{text}");
    assert!(text.contains("/tip: -2mm"), "{text}");
}

#[test]
fn a_thin_wall_around_a_hole_does_not_hold() {
    // the insert is 4.6 mm wide, and the boss leaves 0.5 mm around it
    for (boss, wanted) in [(5.6, Verdict::Fails), (7.8, Verdict::Holds)] {
        let insert = HeatSetInsert::new(MetricSize::M3).unwrap();
        let screw = Fastener::new(FastenerKind::SocketHeadCap, MetricSize::M3, mm(12.0)).unwrap();
        let lid = bored(&slab(20.0, 0.0, 4.0), 3.4, -1.0, 5.0);
        let post = Solid::cylinder(mm(boss / 2.0), mm(12.0), at(0.0, 0.0, -12.0)).unwrap();
        let foot = slab(20.0, -15.0, -12.0);
        let base = post.join(&foot).unwrap();
        let base = base.cut(&insert.hole(mm(4.0)).unwrap()).unwrap();
        let parts = [part("lid", &lid), part("base", &base)];
        let grip = mm(4.0);
        let install = FastenerInstall::new(
            screw,
            at(0.0, 0.0, 4.0),
            -Direction::Z,
            &parts[0],
            &parts[1],
            Medium::HeatSetInsert { insert, grip },
        );
        let found = report(&parts, vec![install.unwrap().into()]);
        let (verdict, text) = told(&found, Subject::Fastener, "/wall");
        assert_eq!(verdict, wanted, "{text}");
        if wanted == Verdict::Holds {
            assert_holds(&found);
        } else {
            assert!(text.contains("/wall: 0.49"), "{text}");
            assert!(text.contains("around the insert in base"), "{text}");
        }
    }
}

#[test]
fn a_counterbore_close_to_a_side_leaves_a_paper_wall() {
    let mut joint = Joint::new(FastenerKind::SocketHeadCap, MetricSize::M4, 16.0);
    // the counterbore is 8 mm wide
    joint.lid = slab(9.0, 0.0, 6.0);
    let found = joint.report();
    let (verdict, text) = told(&found, Subject::Fastener, "/wall");
    assert_eq!(verdict, Verdict::Fails, "{text}");
    assert!(text.contains("/wall: 0.50"), "{text}");
    assert!(text.contains("around the counterbore in lid"), "{text}");
    joint.rules.wall = Some(mm(0.4));
    assert_holds(&joint.report());
}

#[test]
fn a_thread_that_is_open_to_a_side_has_no_wall() {
    let joint = Joint::new(FastenerKind::Countersunk, MetricSize::M4, 16.0);
    let (parts, _) = joint.made();
    // a slit along the whole hole, 1 mm wide
    let slit = Solid::block(mm(1.0), mm(20.0), mm(30.0), at(0.0, 10.0, -8.0)).unwrap();
    let base = parts[1].bodies()[0].solid().cut(&slit).unwrap();
    let (parts, install) = joint.with_holes(parts[0].bodies()[0].solid(), &base);
    let found = report(&parts, vec![install.into()]);
    let (verdict, text) = told(&found, Subject::Fastener, "/wall");
    assert_eq!(verdict, Verdict::Fails, "{text}");
    assert!(text.contains("/wall: 0mm"), "{text}");
    assert!(text.contains("around the thread in base"), "{text}");
}

#[test]
fn a_thin_floor_does_not_carry_a_head_or_close_a_hole() {
    let mut joint = Joint::new(FastenerKind::SocketHeadCap, MetricSize::M4, 16.0);
    joint.lid = slab(20.0, 1.0, 6.0);
    let found = joint.report();
    let (verdict, text) = told(&found, Subject::Fastener, "/floor");
    assert_eq!(verdict, Verdict::Fails, "{text}");
    assert!(
        text.contains("/floor: 1mm (should be at least 1.6mm)"),
        "{text}"
    );
    assert!(text.contains("of lid under its head"), "{text}");

    // the hole ends 15 mm below the seat at 2 mm
    let mut joint = Joint::new(FastenerKind::SocketHeadCap, MetricSize::M4, 16.0);
    joint.base = slab(20.0, -15.8, 0.0);
    let found = joint.report();
    let (verdict, text) = told(&found, Subject::Fastener, "/floor");
    assert_eq!(verdict, Verdict::Fails, "{text}");
    assert!(text.contains("of base below its hole"), "{text}");
}

#[test]
fn a_blocked_key_names_the_part_and_the_place() {
    let joint = Joint::new(FastenerKind::SocketHeadCap, MetricSize::M4, 16.0);
    let (mut parts, install) = joint.made();
    let rules = vec![Requirement::from(install.clone())];
    assert_holds(&report(&parts, rules.clone()));
    // an arm of another part 14 mm above the lid
    let post = Solid::block(mm(4.0), mm(20.0), mm(40.0), at(14.0, 0.0, 0.0)).unwrap();
    let arm = Solid::block(mm(20.0), mm(20.0), mm(4.0), at(6.0, 0.0, 22.0)).unwrap();
    parts.push(part("bracket", &post.join(&arm).unwrap()));
    let found = report(&parts, rules);
    let answer = found
        .answers
        .iter()
        .find(|own| own.subject == Subject::ToolAccess)
        .unwrap();
    assert_eq!(answer.verdict, Verdict::Fails);
    assert!(answer.text.contains("bracket blocks the tool"), "{answer}");
    assert_eq!(answer.id(), "tool-access:lid/0,0,2/-z");
    let place = answer.place.unwrap();
    assert!((place.z - mm(20.0)).abs() < mm(1e-6), "{place}");
    assert!(
        place.x.abs() < mm(2.0) && place.y.abs() < mm(2.0),
        "{place}"
    );
    let free: Length = answer.measured.unwrap().typed().unwrap();
    assert!((free - mm(14.0)).abs() < mm(1e-6), "{free}");

    // it goes on later, or the tool is short
    let later = install.clone().without(&[&parts[2]]).unwrap();
    assert_holds(&report(&parts, vec![later.into()]));
    let short = FastenerRules {
        access: mm(12.0),
        ..FastenerRules::default()
    };
    let short = install.with_rules(short).unwrap();
    assert_holds(&report(&parts, vec![short.into()]));
}

#[test]
fn a_nut_needs_room_and_a_face_to_pull_on() {
    let screw = Fastener::new(FastenerKind::SocketHeadCap, MetricSize::M4, mm(16.0)).unwrap();
    let nut = HexNut(MetricSize::M4);
    let lid = bored(&slab(20.0, 0.0, 4.0), 4.5, -1.0, 5.0);
    let base = bored(&slab(20.0, -8.0, 0.0), 4.5, -9.0, 1.0);
    let made = |gap: f64, grip: f64| {
        // the pocket opens at the bottom, 4 mm deep
        let pocket = nut.pocket(mm(gap), mm(5.0)).unwrap();
        let base = base
            .cut(&pocket.moved(at(0.0, 0.0, -9.0)).unwrap())
            .unwrap();
        let parts = [part("lid", &lid), part("base", &base)];
        let grip = mm(grip);
        let medium = Medium::Nut { nut, grip };
        let seat = at(0.0, 0.0, 4.0);
        let install =
            FastenerInstall::new(screw, seat, -Direction::Z, &parts[0], &parts[1], medium);
        report(&parts, vec![install.unwrap().into()])
    };
    let whole = made(0.15, 8.0);
    assert_holds(&whole);
    // the part between the head and the nut is clamped too
    let (_, text) = told(&whole, Subject::Fastener, "/hole");
    assert!(text.contains("/hole: 4.4"), "{text}");
    let narrow = made(-0.2, 8.0);
    let (verdict, text) = told(&narrow, Subject::Fastener, "/thread");
    assert_eq!(verdict, Verdict::Fails, "{text}");
    assert!(text.contains("leaves for the nut"), "{text}");
    // the nut hangs 0.5 mm below its face
    let loose = made(0.15, 8.5);
    let (verdict, text) = told(&loose, Subject::Fastener, "/thread");
    assert_eq!(verdict, Verdict::Fails, "{text}");
    assert!(text.contains("to pull on"), "{text}");
}

#[test]
fn a_clamped_part_may_not_hold_the_thread() {
    let joint = Joint::new(FastenerKind::SocketHeadCap, MetricSize::M4, 16.0);
    let base = joint.made().0[1].bodies()[0].solid().clone();
    let lid = bored(&bored(&joint.lid, 3.3, -1.0, 7.0), 8.0, 2.0, 7.0);
    let (parts, install) = joint.with_holes(&lid, &base);
    let found = report(&parts, vec![install.into()]);
    assert_fails(&found, &["hole"]);
}

#[test]
fn what_does_not_go_together_is_refused_at_once() {
    let joint = Joint::new(FastenerKind::SocketHeadCap, MetricSize::M4, 16.0);
    let (parts, install) = joint.made();
    let new = |medium| {
        let [lid, base] = &parts[..] else { panic!() };
        FastenerInstall::new(
            joint.screw,
            at(0.0, 0.0, 2.0),
            -Direction::Z,
            lid,
            base,
            medium,
        )
    };
    let nut = HexNut(MetricSize::M3);
    assert!(new(Medium::Nut { nut, grip: mm(8.0) }).is_err());
    let nut = HexNut(MetricSize::M4);
    assert!(
        new(Medium::Nut {
            nut,
            grip: mm(17.0)
        })
        .is_err()
    );
    assert!(install.clone().through(&[&parts[0]]).is_err());
    assert!(install.clone().without(&[&parts[1]]).is_err());
    let rules = FastenerRules {
        tool: Some(DriveTool::Socket),
        ..FastenerRules::default()
    };
    assert!(install.clone().with_rules(rules).is_err());
    let rules = FastenerRules {
        wall: Some(mm(0.0)),
        ..FastenerRules::default()
    };
    assert!(install.clone().with_rules(rules).is_err());
    // a design needs every part that a screw names
    let alone = Design::new(
        &Printer::unmeasured(),
        parts[..1].to_vec(),
        vec![],
        vec![install.into()],
    );
    assert!(alone.is_err());
}

#[test]
fn digests_tell_screws_apart() {
    let joint = Joint::new(FastenerKind::SocketHeadCap, MetricSize::M4, 16.0);
    let (parts, install) = joint.made();
    let digest = |rules: Vec<Requirement>| {
        let design = Design::new(&Printer::unmeasured(), parts.clone(), vec![], rules);
        design.unwrap().digest().to_string()
    };
    let other = FastenerRules {
        access: mm(41.0),
        ..FastenerRules::default()
    };
    let all = [
        digest(vec![]),
        digest(vec![install.clone().into()]),
        digest(vec![install.clone().with_rules(other).unwrap().into()]),
        digest(vec![install.clone().into(), install.into()]),
    ];
    for (i, own) in all.iter().enumerate() {
        assert!(!all[..i].contains(own));
    }
}

#[test]
fn a_slender_spring_needs_a_guide() {
    let spring = StandardSpring::new(mm(6.0), mm(0.6), mm(30.0), 12.0).unwrap();
    assert_eq!(spring.mean_diameter(), mm(5.4));
    assert!((spring.solid_height() - mm(8.4)).abs() < mm(1e-9));
    assert!((spring.slenderness() - 30.0 / 5.4).abs() < 1e-12);
    assert!(spring.needs_guide());
    let solid = spring.solid().unwrap();
    assert!((solid.bounds().size().z - mm(30.0)).abs() < mm(0.05));

    let base = slab(20.0, -4.0, 0.0);
    let post = |high: f64| Solid::cylinder(mm(2.2), mm(high + 1.0), at(0.0, 0.0, -1.0)).unwrap();
    let tube = {
        let outside = Solid::cylinder(mm(6.0), mm(25.0), at(0.0, 0.0, -1.0)).unwrap();
        bored(&outside, 6.6, 0.0, 30.0)
    };
    let look = |own: &Solid, spring: StandardSpring| {
        let own = part("base", own);
        let install = SpringInstall::new(spring, Point3::ORIGIN, Direction::Z, &own);
        told(
            &report(&[own], vec![install.into()]),
            Subject::Spring,
            "/+z",
        )
    };
    let (verdict, text) = look(&base, spring);
    assert_eq!(verdict, Verdict::Fails, "{text}");
    assert!(
        text.contains("buckles") && text.contains("5.56 times"),
        "{text}"
    );
    // a short stub leaves too much of it free
    assert_eq!(
        look(&base.join(&post(5.0)).unwrap(), spring).0,
        Verdict::Fails
    );
    assert_eq!(
        look(&base.join(&post(20.0)).unwrap(), spring).0,
        Verdict::Holds
    );
    assert_eq!(look(&base.join(&tube).unwrap(), spring).0, Verdict::Holds);
    // at most 4 times as long as it is wide
    let short = StandardSpring::new(mm(6.0), mm(0.6), mm(21.6), 8.0).unwrap();
    assert!(!short.needs_guide());
    assert_eq!(look(&base, short).0, Verdict::Holds);

    assert!(StandardSpring::new(mm(6.0), mm(3.0), mm(30.0), 4.0).is_err());
    // it is shorter than its coils
    assert!(StandardSpring::new(mm(6.0), mm(0.6), mm(5.0), 12.0).is_err());
}

#[test]
fn threads_keep_the_gap_that_their_flanks_ask_for() {
    let near = |a: Length, b: f64| assert!((a - mm(b)).abs() < mm(1e-9), "{a}");
    near(thread_flank_clearance(mm(0.1), degrees(30.0)).unwrap(), 0.2);
    near(
        thread_flank_clearance(mm(0.1), degrees(90.0 / 2.0)).unwrap(),
        0.1 * 2f64.sqrt(),
    );
    assert!(thread_flank_clearance(mm(0.1), degrees(0.0)).is_err());
    assert!(thread_flank_clearance(mm(-0.1), degrees(30.0)).is_err());

    let gap = 0.15;
    // an ISO thread, and one with flanks at 45 degrees
    let steep = ThreadOptions {
        depth: Some(mm(0.625)),
        ..ThreadOptions::default()
    };
    for options in [ThreadOptions::default(), steep] {
        let size = ThreadSize {
            diameter: mm(12.0),
            pitch: mm(2.0),
            length: mm(8.0),
            clearance: mm(0.0),
        };
        let size = size.with_flank_gap(mm(gap), &options).unwrap();
        let sine = options.half_angle(size.pitch).unwrap().sin();
        near(size.clearance, gap / sine);
        let rod = Solid::threaded_rod(size, &options).unwrap();
        let cutter = Solid::thread_cutter(size, &options).unwrap();
        let nut = slab(20.0, 0.0, 8.0).cut(&cutter).unwrap();
        let room = rod.kernel().interference(nut.kernel(), 0.0).unwrap();
        let Interference::Clear(room) = room else {
            panic!("{room:?}");
        };
        // facets only add to it
        assert!(
            room.distance > gap - 0.003 && room.distance < gap + 0.03,
            "{room:?}"
        );
    }
}
