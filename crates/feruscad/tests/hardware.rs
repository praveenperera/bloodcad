//! Standard hardware has the sizes of its tables, and a design with it holds only when all fits

use feruscad::{
    BallBearing, Basis, Design, Direction, DriveTool, Exceptions, Fastener, FastenerInstall,
    FastenerKind, FastenerRules, FaultCode, HeatSetInsert, HexNut, HoleFit, HoleOptions, Length,
    Limits, Medium, MetricSize, Move, NemaFrame, NemaMotor, Part, Point3, Printer, Report,
    Requirement, Solid, SpringInstall, StandardSpring, Subject, ThreadOptions, ThreadSize, Verdict,
    Washer, degrees, mm, thread_flank_clearance,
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
        assert_eq!(answer.verdict, Verdict::Holds(Basis::Sampled), "{answer}");
    }
}

/// Only these questions about hardware fail
fn assert_fails(report: &Report, wanted: &[&str]) {
    let failing: Vec<String> = report
        .answers
        .iter()
        .filter(|own| !own.verdict.is_holds())
        .map(|own| {
            assert_eq!(own.verdict, Verdict::Fails(Basis::Sampled), "{own}");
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
    use MetricSize::{M2, M2_5, M3, M4, M5, M6, M8, M10};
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
        (HexBolt, M2, 4.618_802_154, 1.525, 4.0),
        (HexBolt, M2_5, 5.773_502_692, 1.825, 5.0),
        (HexBolt, M3, 6.350_852_961, 2.125, 5.5),
        (HexBolt, M4, 8.082_903_769, 2.925, 7.0),
        (HexBolt, M5, 9.237_604_307, 3.65, 8.0),
        (HexBolt, M6, 11.547_005_384, 4.15, 10.0),
        (HexBolt, M8, 15.011_106_999, 5.45, 13.0),
        (HexBolt, M10, 18.475_208_614, 6.58, 16.0),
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
    // the greatest heights of ISO 4032, of which DIN 934 has others
    let heights = [1.6, 2.0, 2.4, 3.2, 4.7, 5.2, 6.8, 8.4];
    for (size, height) in MetricSize::ALL.into_iter().zip(heights) {
        assert_eq!(HexNut(size).height(), mm(height), "{size}");
    }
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
            for is_recessed in [true, false] {
                joint.options.is_recessed = is_recessed;
                let found = joint.report();
                assert_holds(&found);
                let (_, text) = told(&found, Subject::ToolAccess, "/-z");
                assert!(text.contains("is free"), "{text}");
                let has_recess = is_recessed || kind == FastenerKind::Countersunk;
                let (_, text) = told(&found, Subject::Fastener, "/head");
                assert_eq!(text.contains("rests on a face"), !has_recess, "{text}");
            }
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
    let head = found
        .answers
        .iter()
        .find(|own| own.id().ends_with("/head"))
        .unwrap();
    assert_eq!(head.limits, Some(Limits::AtMost(mm(0.05).into())));
    let measured = head.measured.unwrap();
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
    assert_eq!(verdict, Verdict::Fails(Basis::Sampled), "{text}");
    assert!(text.contains("90 degrees"), "{text}");
}

#[test]
fn another_part_cannot_enter_the_countersunk_head() {
    let (mut parts, install) = Joint::new(FastenerKind::Countersunk, MetricSize::M4, 16.0).made();
    let tab = Solid::block(mm(2.5), mm(4.5), mm(0.5), at(1.4, 0.0, 5.4)).unwrap();
    let rules = FastenerRules {
        may_stand_out: true,
        ..FastenerRules::default()
    };
    let install = install.with_rules(rules).unwrap();
    parts.push(part("tab", &tab));
    let found = report(&parts, vec![install.clone().into()]);
    assert_fails(&found, &["head"]);
    let (_, text) = told(&found, Subject::Fastener, "/head");
    assert!(text.contains("tab"), "{text}");

    let install = install.without(&[&parts[2]]).unwrap();
    assert_holds(&report(&parts, vec![install.into()]));
}

#[test]
fn a_base_under_a_thin_lid_has_to_clear_the_head_cone() {
    let screw = Fastener::new(FastenerKind::Countersunk, MetricSize::M4, mm(16.0)).unwrap();
    let hole = screw
        .hole(&HoleOptions::default())
        .unwrap()
        .moved(at(0.0, 0.0, 2.0))
        .unwrap();
    let lid = slab(20.0, 0.0, 2.0).cut(&hole).unwrap();
    let base = bored(&slab(20.0, -26.0, 0.0), 3.3, -18.0, 1.0);
    let head = |base: &Solid| {
        let found = fixed(screw, 2.0, &[&lid, base], Medium::Plastic);
        told(&found, Subject::Fastener, "/head")
    };
    let (verdict, text) = head(&base);
    assert_eq!(verdict, Verdict::Fails(Basis::Sampled), "{text}");
    assert!(text.contains("second"), "{text}");
    // extend the cone into the base while keeping the pilot bore for the thread
    let cone = Solid::cone(mm(0.0), mm(4.48), mm(4.48), at(0.0, 0.0, -2.48)).unwrap();
    assert_eq!(
        head(&base.cut(&cone).unwrap()).0,
        Verdict::Holds(Basis::Sampled)
    );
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
    assert_eq!(verdict, Verdict::Holds(Basis::Sampled), "{text}");
    let (verdict, text) = head(&bored(&through, 5.2, 3.0, 7.0));
    assert_eq!(verdict, Verdict::Fails(Basis::Sampled), "{text}");
    assert!(text.contains("Make the counterbore wider"), "{text}");

    // 2 mm deep, so the head of 3 mm stands out by 1 mm
    let shallow = slab(20.0, 0.0, 5.0);
    let shallow = bored(&bored(&shallow, 3.4, -1.0, 6.0), 6.5, 3.0, 6.0);
    let (verdict, text) = head(&shallow);
    assert_eq!(verdict, Verdict::Fails(Basis::Sampled), "{text}");
    assert!(
        text.contains("/head: 2mm (should be at least 3mm)"),
        "{text}"
    );

    // a hole as wide as the head carries nothing
    let (verdict, text) = head(&bored(&joint.lid, 6.0, -1.0, 7.0));
    assert_eq!(verdict, Verdict::Fails(Basis::Sampled), "{text}");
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
    assert_eq!(tip(11.0).0, Verdict::Holds(Basis::Sampled));
    let (verdict, text) = tip(10.2);
    assert_eq!(verdict, Verdict::Fails(Basis::Sampled), "{text}");
    assert!(
        text.contains("/tip: 0.2mm (should be at least 0.7mm)"),
        "{text}"
    );
    let (verdict, text) = tip(8.0);
    assert_eq!(verdict, Verdict::Fails(Basis::Sampled), "{text}");
    assert!(text.contains("/tip: -2mm"), "{text}");
}

#[test]
fn a_pointed_blind_hole_needs_tip_room_off_axis() {
    let joint = Joint::new(FastenerKind::Countersunk, MetricSize::M4, 16.0);
    let lid = joint.made().0[0].bodies()[0].solid().clone();
    let tip = |apex: f64| {
        let radius = 1.65;
        let depth = radius / degrees(59.0).tan();
        let drill = Solid::cone(mm(0.0), mm(radius), mm(depth), at(0.0, 0.0, apex)).unwrap();
        let base = bored(&joint.base, 2.0 * radius, apex + depth - 0.05, 1.0)
            .cut(&drill)
            .unwrap();
        let (parts, install) = joint.with_holes(&lid, &base);
        report(&parts, vec![install.into()])
    };
    // the screw ends at -10 mm. Its center has 1 mm to spare, but its sides have less than 0.7 mm
    let found = tip(-11.0);
    assert_fails(&found, &["tip"]);
    assert_measured(&found, "/tip", 0.26, 0.03);
    let passing = tip(-11.6);
    assert_holds(&passing);
    assert_measured(&passing, "/tip", 0.86, 0.03);
}

#[test]
fn a_vent_in_a_blind_floor_does_not_give_the_tip_room() {
    let joint = Joint::new(FastenerKind::Countersunk, MetricSize::M4, 16.0);
    let lid = joint.made().0[0].bodies()[0].solid().clone();
    let base = bored(&joint.base, 3.3, -10.2, 1.0);
    let base = bored(&base, 1.0, -21.0, -10.1);
    let (parts, install) = joint.with_holes(&lid, &base);
    let found = report(&parts, vec![install.into()]);
    assert_fails(&found, &["tip"]);
    assert_measured(&found, "/tip", 0.2, 1e-6);
}

#[test]
fn a_thin_ring_between_the_radii_of_a_clearance_hole_is_measured() {
    let joint = Joint::new(FastenerKind::SocketHeadCap, MetricSize::M4, 16.0);
    let base = joint.made().0[1].bodies()[0].solid().clone();
    let ring = Solid::cylinder(mm(2.44), mm(6.0), Point3::ORIGIN).unwrap();
    let lid = bored(&ring, 4.3, -1.0, 7.0);
    let (parts, install) = joint.with_holes(&lid, &base);
    let found = report(&parts, vec![install.into()]);
    let (verdict, text) = told(&found, Subject::Fastener, "/wall");
    assert_eq!(verdict, Verdict::Fails(Basis::Sampled), "{text}");
    assert_measured(&found, "/wall", 0.29, 0.02);
    let wall = found
        .answers
        .iter()
        .find(|own| own.id().ends_with("/wall"))
        .unwrap();
    assert_eq!(wall.limits, Some(Limits::AtLeast(mm(1.6).into())));
}

#[test]
fn a_thin_wall_around_a_hole_does_not_hold() {
    // the insert is 4.6 mm wide, and the boss leaves 0.5 mm around it
    for (boss, wanted) in [
        (5.6, Verdict::Fails(Basis::Sampled)),
        (7.8, Verdict::Holds(Basis::Sampled)),
    ] {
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
        if wanted == Verdict::Holds(Basis::Sampled) {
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
    assert_eq!(verdict, Verdict::Fails(Basis::Sampled), "{text}");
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
    assert_eq!(verdict, Verdict::Fails(Basis::Sampled), "{text}");
    assert!(text.contains("/wall: 0mm"), "{text}");
    assert!(text.contains("around the thread in base"), "{text}");
}

#[test]
fn a_thin_floor_does_not_carry_a_head_or_close_a_hole() {
    let mut joint = Joint::new(FastenerKind::SocketHeadCap, MetricSize::M4, 16.0);
    joint.lid = slab(20.0, 1.0, 6.0);
    let found = joint.report();
    let (verdict, text) = told(&found, Subject::Fastener, "/floor");
    assert_eq!(verdict, Verdict::Fails(Basis::Sampled), "{text}");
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
    assert_eq!(verdict, Verdict::Fails(Basis::Sampled), "{text}");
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
    assert_eq!(answer.verdict, Verdict::Fails(Basis::Sampled));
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
    let made = |pocket: &Solid, grip: f64| {
        // the pocket opens at the bottom, 4 mm deep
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
    let pocket = nut.pocket(mm(0.15), mm(5.0)).unwrap();
    let whole = made(&pocket, 8.0);
    assert_holds(&whole);
    // the part between the head and the nut is clamped too
    let (_, text) = told(&whole, Subject::Fastener, "/hole");
    assert!(text.contains("/hole: 4.4"), "{text}");
    let narrow = made(&cylinder(6.6, 0.0, 5.0), 8.0);
    let (verdict, text) = told(&narrow, Subject::Fastener, "/thread");
    assert_eq!(verdict, Verdict::Fails(Basis::Sampled), "{text}");
    assert!(text.contains("leaves for the nut"), "{text}");
    // the nut hangs 0.5 mm below its face
    let loose = made(&pocket, 8.5);
    let (verdict, text) = told(&loose, Subject::Fastener, "/thread");
    assert_eq!(verdict, Verdict::Fails(Basis::Sampled), "{text}");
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
        digest(vec![
            install.clone().into(),
            FastenerInstall::new(
                install.fastener(),
                at(20.0, 0.0, 0.0),
                -Direction::Z,
                &parts[0],
                &parts[1],
                Medium::Plastic,
            )
            .unwrap()
            .into(),
        ]),
    ];
    for (i, own) in all.iter().enumerate() {
        assert!(!all[..i].contains(own));
    }
    let duplicate = vec![install.clone().into(), install.into()];
    let refused = Design::new(&Printer::unmeasured(), parts, vec![], duplicate).unwrap_err();
    assert_eq!(refused.code, FaultCode::AskedTwice);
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
    assert_eq!(verdict, Verdict::Fails(Basis::Sampled), "{text}");
    assert!(
        text.contains("buckles") && text.contains("5.56 times"),
        "{text}"
    );
    // a short stub leaves too much of it free
    assert_eq!(
        look(&base.join(&post(5.0)).unwrap(), spring).0,
        Verdict::Fails(Basis::Sampled)
    );
    assert_eq!(
        look(&base.join(&post(20.0)).unwrap(), spring).0,
        Verdict::Holds(Basis::Sampled)
    );
    assert_eq!(
        look(&base.join(&tube).unwrap(), spring).0,
        Verdict::Holds(Basis::Sampled)
    );
    // at most 4 times as long as it is wide
    let short = StandardSpring::new(mm(6.0), mm(0.6), mm(21.6), 8.0).unwrap();
    assert!(!short.needs_guide());
    assert_eq!(look(&base, short).0, Verdict::Holds(Basis::Sampled));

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

/// How far off the measured length of an answer may be, in mm
#[track_caller]
fn assert_measured(report: &Report, end: &str, wanted: f64, within: f64) {
    let own = report.answers.iter().find(|own| own.id().ends_with(end));
    let measured: Length = own.and_then(|own| own.measured).unwrap().typed().unwrap();
    assert!((measured - mm(wanted)).abs() < mm(within), "{measured}");
}

/// A spring of 6 mm that is 30 mm long, whose coil takes the room from 4.8 to 6 mm around the axis
fn long_spring() -> StandardSpring {
    StandardSpring::new(mm(6.0), mm(0.6), mm(30.0), 12.0).unwrap()
}

fn cylinder(diameter: f64, low: f64, high: f64) -> Solid {
    Solid::cylinder(mm(diameter / 2.0), mm(high - low), at(0.0, 0.0, low)).unwrap()
}

/// What the check of the long spring says when it stands on the origin
fn spring_told(parts: &[Part]) -> (Verdict, String) {
    let install = SpringInstall::new(long_spring(), Point3::ORIGIN, Direction::Z, &parts[0]);
    told(&report(parts, vec![install.into()]), Subject::Spring, "/+z")
}

#[test]
fn material_in_the_room_of_a_coil_is_no_guide() {
    let foot = slab(20.0, -4.0, 0.0);
    let block = slab(20.0, -4.0, 40.0);
    for (what, own) in [
        ("a block without a hole", block.clone()),
        (
            "a post wider than the coil",
            foot.join(&cylinder(7.0, -1.0, 30.0)).unwrap(),
        ),
        (
            "a post as wide as its middle",
            foot.join(&cylinder(5.4, -1.0, 30.0)).unwrap(),
        ),
        (
            "a channel narrower than the coil",
            bored(&block, 5.0, 0.0, 41.0),
        ),
        // it begins higher up, where the spring is a third of the way
        (
            "a channel that gets narrower",
            bored(&bored(&block, 6.4, 0.0, 10.0), 5.5, 9.0, 41.0),
        ),
    ] {
        let (verdict, text) = spring_told(&[part("base", &own)]);
        assert_eq!(verdict, Verdict::Fails(Basis::Sampled), "{what}: {text}");
        assert!(text.contains("base is in it"), "{what}: {text}");
    }
    for (what, own) in [
        ("a post", foot.join(&cylinder(4.6, -1.0, 30.0)).unwrap()),
        (
            "a post as wide as the coil inside",
            foot.join(&cylinder(4.8, -1.0, 30.0)).unwrap(),
        ),
        ("a channel", bored(&block, 6.2, 0.0, 41.0)),
    ] {
        let (verdict, text) = spring_told(&[part("base", &own)]);
        assert_eq!(verdict, Verdict::Holds(Basis::Sampled), "{what}: {text}");
    }
}

#[test]
fn a_cover_may_hold_a_spring_shorter_but_guides_nothing() {
    let foot = slab(20.0, -4.0, 0.0);
    let with_cover = |post: f64, low: f64| {
        let base = foot.join(&cylinder(4.6, -1.0, post)).unwrap();
        spring_told(&[
            part("base", &base),
            part("cover", &slab(20.0, low, low + 20.0)),
        ])
    };
    let (verdict, text) = with_cover(15.0, 20.0);
    assert_eq!(verdict, Verdict::Holds(Basis::Sampled), "{text}");
    assert!(text.contains("held at 20mm"), "{text}");
    // 18 of 20 mm have no guide, which is 27 of the 30 mm that the spring has
    let (verdict, text) = with_cover(2.0, 20.0);
    assert_eq!(verdict, Verdict::Fails(Basis::Sampled), "{text}");
    assert!(text.contains("/+z: 27mm"), "{text}");
    // the coils touch at 8.4 mm
    let (verdict, text) = with_cover(2.0, 8.0);
    assert_eq!(verdict, Verdict::Fails(Basis::Sampled), "{text}");
    assert!(text.contains("cover is in it"), "{text}");
}

#[test]
fn a_spring_that_the_design_has_does_not_block_itself() {
    let spring = StandardSpring::new(mm(12.0), mm(1.5), mm(16.0), 2.0).unwrap();
    let parts = [
        part("base", &slab(20.0, -4.0, 0.0)),
        part("spring", &spring.solid().unwrap()),
    ];
    let install = SpringInstall::new(spring, Point3::ORIGIN, Direction::Z, &parts[0]);
    let look = |own: SpringInstall| told(&report(&parts, vec![own.into()]), Subject::Spring, "/+z");
    assert_eq!(look(install.clone()).0, Verdict::Fails(Basis::Sampled));
    let own = install.clone().without(&[&parts[1]]).unwrap();
    assert_eq!(look(own.clone()).0, Verdict::Holds(Basis::Sampled));
    // the part that it stands on counts, and no part is named twice
    assert!(install.without(&[&parts[0]]).is_err());
    assert!(own.without(&[&parts[1]]).is_err());
}

/// A screw along -z that is measured from this height, through solids from the one under its head to the
/// one with its thread
fn fixed(screw: Fastener, seat: f64, solids: &[&Solid], medium: Medium) -> Report {
    let parts: Vec<Part> = solids
        .iter()
        .enumerate()
        .map(|(k, own)| part(["lid", "second", "third"][k], own))
        .collect();
    let [under, between @ .., last] = &parts[..] else {
        panic!("a screw needs two parts");
    };
    let between: Vec<&Part> = between.iter().collect();
    let install = FastenerInstall::new(
        screw,
        at(0.0, 0.0, seat),
        -Direction::Z,
        under,
        last,
        medium,
    )
    .unwrap()
    .through(&between)
    .unwrap();
    report(&parts, vec![install.into()])
}

#[test]
fn a_hole_too_narrow_for_the_core_of_a_screw_holds_no_thread() {
    let screw = Fastener::new(FastenerKind::SocketHeadCap, MetricSize::M8, mm(30.0)).unwrap();
    let lid = bored(&slab(40.0, 0.0, 6.0), 9.0, -1.0, 7.0);
    let base = |diameter: f64| bored(&slab(40.0, -40.0, 0.0), diameter, -28.0, 1.0);
    for medium in [Medium::Plastic, Medium::Metal] {
        // a pinhole, the hole for the thread of M2, and the one for M6
        for diameter in [1.0, 1.6, 5.0, 6.2] {
            let found = fixed(screw, 6.0, &[&lid, &base(diameter)], medium);
            let (verdict, text) = told(&found, Subject::Fastener, "/thread");
            assert_eq!(
                verdict,
                Verdict::Fails(Basis::Sampled),
                "{diameter}: {text}"
            );
            assert!(
                text.contains("the core of the screw does not get through"),
                "{text}"
            );
            assert!(text.contains("a hole of 6.75mm"), "{text}");
            assert_measured(&found, "/thread", diameter, 0.03);
        }
        for diameter in [6.5, 6.75, 7.0] {
            assert_holds(&fixed(screw, 6.0, &[&lid, &base(diameter)], medium));
        }
    }
    // it stops at the pinhole too, whatever holds its thread
    let found = fixed(screw, 6.0, &[&lid, &base(1.0)], Medium::Plastic);
    let (verdict, text) = told(&found, Subject::Fastener, "/tip");
    assert_eq!(verdict, Verdict::Fails(Basis::Sampled), "{text}");
    let insert = HeatSetInsert::new(MetricSize::M8).unwrap();
    let base = base(1.0).cut(&insert.hole(mm(0.0)).unwrap()).unwrap();
    let grip = mm(6.0);
    let found = fixed(
        screw,
        6.0,
        &[&lid, &base],
        Medium::HeatSetInsert { insert, grip },
    );
    let (verdict, text) = told(&found, Subject::Fastener, "/tip");
    assert_eq!(verdict, Verdict::Fails(Basis::Sampled), "{text}");
    assert!(
        text.contains("gets too narrow for the screw 18.7mm below"),
        "{text}"
    );
}

#[test]
fn the_wide_counterbore_of_a_small_bolt_is_measured() {
    for size in [
        MetricSize::M2,
        MetricSize::M2_5,
        MetricSize::M3,
        MetricSize::M5,
    ] {
        let screw = Fastener::new(FastenerKind::HexBolt, size, mm(16.0)).unwrap();
        for gap in [0.5, 1.0] {
            let wide = screw.recess(mm(gap)).unwrap().in_mm();
            let made = |width: f64, deep: f64| {
                let clear = size.clearance_hole(HoleFit::Medium).in_mm();
                let lid = bored(&slab(width, 0.0, 4.0 + deep), clear, -1.0, 20.0);
                let lid = bored(&lid, wide, 4.0, 20.0);
                let hole = size.thread_hole().in_mm();
                let base = bored(&slab(width, -20.0, 0.0), hole, -14.0, 1.0);
                fixed(screw, 4.0, &[&lid, &base], Medium::Plastic)
            };
            let high = screw.head().height.in_mm();
            assert_holds(&made(30.0, high));
            // half a millimeter too shallow
            let found = made(30.0, high - 0.5);
            let (verdict, text) = told(&found, Subject::Fastener, "/head");
            assert_eq!(verdict, Verdict::Fails(Basis::Sampled), "{text}");
            assert!(text.contains("stands 0.5mm out of lid"), "{text}");
            assert_measured(&found, "/head", high - 0.5, 1e-6);
            // 0.4 mm are left beside the counterbore
            let found = made(wide + 0.8, high);
            assert_fails(&found, &["wall"]);
            let (_, text) = told(&found, Subject::Fastener, "/wall");
            assert!(text.contains("around the counterbore in lid"), "{text}");
            assert_measured(&found, "/wall", 0.4, 0.05);
        }
    }
}

#[test]
fn thin_parts_are_measured_where_they_are() {
    // 0.42 mm of this lid lie below the head
    let screw = Fastener::new(FastenerKind::Countersunk, MetricSize::M4, mm(16.0)).unwrap();
    let hole = screw.hole(&HoleOptions::default()).unwrap();
    let base = bored(&slab(20.0, -30.0, 0.0), 3.3, -20.0, 1.0);
    for thick in [2.9, 2.5, 2.4] {
        let lid = slab(20.0, 0.0, thick);
        let lid = lid.cut(&hole.moved(at(0.0, 0.0, thick)).unwrap()).unwrap();
        let found = fixed(screw, thick, &[&lid, &base], Medium::Plastic);
        let (verdict, text) = told(&found, Subject::Fastener, "/hole");
        assert_eq!(verdict, Verdict::Holds(Basis::Sampled), "{thick}: {text}");
        assert_measured(&found, "/hole", 4.5, 0.1);
    }

    // a spacer of 2 mm lies between two heights of a long screw
    let screw = Fastener::new(FastenerKind::SocketHeadCap, MetricSize::M4, mm(30.0)).unwrap();
    let lid = bored(&slab(20.0, 0.0, 6.0), 4.5, -1.0, 7.0);
    for low in [-4.0, -4.7, -5.4, -6.1] {
        let base = bored(&slab(20.0, low - 30.0, low), 3.3, low - 26.0, 0.0);
        let made = |width: f64, diameter: f64| {
            let spacer = bored(&slab(width, low, low + 2.0), diameter, low - 1.0, low + 3.0);
            fixed(screw, 6.0, &[&lid, &spacer, &base], Medium::Plastic)
        };
        assert_holds(&made(20.0, 4.5));
        assert_fails(&made(20.0, 3.5), &["hole"]);
        let found = made(5.5, 4.5);
        assert_fails(&found, &["wall"]);
        let (_, text) = told(&found, Subject::Fastener, "/wall");
        assert!(text.contains("around the hole in second"), "{text}");
        assert_measured(&found, "/wall", 0.5, 0.05);
    }
}

#[test]
fn each_wall_of_a_hollow_part_is_measured() {
    // two plates of 2 mm, 18 mm apart, and only the lower one has a hole that is too narrow
    let screw = Fastener::new(FastenerKind::SocketHeadCap, MetricSize::M4, mm(35.0)).unwrap();
    let hollow = slab(20.0, 0.0, 22.0);
    let inside = Solid::block(mm(30.0), mm(16.0), mm(18.0), at(0.0, 0.0, 11.0)).unwrap();
    let hollow = bored(&hollow.cut(&inside).unwrap(), 4.5, 10.0, 23.0);
    let base = bored(&slab(20.0, -30.0, 0.0), 3.3, -20.0, 1.0);
    let made = |diameter: f64| {
        let lid = bored(&hollow, diameter, -1.0, 11.0);
        fixed(screw, 22.0, &[&lid, &base], Medium::Plastic)
    };
    assert_holds(&made(4.5));
    assert_fails(&made(3.5), &["hole"]);
}

#[test]
fn an_insert_or_a_nut_goes_around_the_shank_and_not_the_head() {
    let screw = Fastener::new(FastenerKind::Countersunk, MetricSize::M4, mm(20.0)).unwrap();
    let (lid, base) = (
        part("lid", &slab(20.0, 0.0, 6.0)),
        part("base", &slab(20.0, -20.0, 0.0)),
    );
    let nut = HexNut(MetricSize::M4);
    let insert = HeatSetInsert::new(MetricSize::M4).unwrap();
    let new = |screw: Fastener, medium: Medium| {
        FastenerInstall::new(screw, at(0.0, 0.0, 6.0), -Direction::Z, &lid, &base, medium)
    };
    // the head is 2.48 mm high
    for (grip, is_right) in [
        (0.0, false),
        (2.47, false),
        (2.48, true),
        (8.0, true),
        (20.0, false),
    ] {
        let grip = mm(grip);
        for medium in [
            Medium::Nut { nut, grip },
            Medium::HeatSetInsert { insert, grip },
        ] {
            assert_eq!(new(screw, medium).is_ok(), is_right, "{medium:?}");
        }
    }
    let grip = mm(1.0);
    let fault = new(screw, Medium::Nut { nut, grip }).unwrap_err();
    assert!(fault.to_string().contains("above the shank"), "{fault}");
    // a head that lies on its face takes nothing of the length
    let flat = Fastener::new(FastenerKind::SocketHeadCap, MetricSize::M4, mm(20.0)).unwrap();
    assert!(new(flat, Medium::Nut { nut, grip: mm(0.0) }).is_ok());
    assert!(
        new(
            flat,
            Medium::Nut {
                nut,
                grip: mm(-0.1)
            }
        )
        .is_err()
    );
}

#[test]
fn a_wall_far_below_a_through_hole_is_not_its_floor() {
    let screw = Fastener::new(FastenerKind::SocketHeadCap, MetricSize::M4, mm(16.0)).unwrap();
    let lid = bored(&slab(30.0, 0.0, 4.0), 4.5, -1.0, 5.0);
    // a bracket with a top of 8 mm, and a lower wall of 1 mm far below
    let whole = slab(30.0, -60.0, 0.0);
    let inside = Solid::block(mm(30.0), mm(26.0), mm(51.0), at(4.0, 0.0, -33.5)).unwrap();
    let bracket = bored(&whole.cut(&inside).unwrap(), 3.3, -9.0, 1.0);
    assert_holds(&fixed(screw, 4.0, &[&lid, &bracket], Medium::Plastic));
    // the same thickness below a blind hole is a floor
    let thin = bored(&slab(30.0, -14.0, 0.0), 3.3, -13.0, 1.0);
    let found = fixed(screw, 4.0, &[&lid, &thin], Medium::Plastic);
    assert_fails(&found, &["floor"]);
    assert_measured(&found, "/floor", 1.0, 1e-6);
    // and so it is below a hole that is much deeper than the screw
    let deep = bored(&slab(30.0, -41.0, 0.0), 3.3, -40.0, 1.0);
    assert_fails(
        &fixed(screw, 4.0, &[&lid, &deep], Medium::Plastic),
        &["floor"],
    );
}

#[test]
fn a_nut_needs_room_for_its_corners() {
    let screw = Fastener::new(FastenerKind::SocketHeadCap, MetricSize::M4, mm(16.0)).unwrap();
    let nut = HexNut(MetricSize::M4);
    let lid = bored(&slab(20.0, 0.0, 4.0), 4.5, -1.0, 5.0);
    let base = bored(&slab(20.0, -8.0, 0.0), 4.5, -9.0, 1.0);
    let grip = mm(8.0);
    let look = |room: &Solid| {
        let base = base.cut(room).unwrap();
        fixed(screw, 4.0, &[&lid, &base], Medium::Nut { nut, grip })
    };
    // 7 mm across its flats and 8.08 mm across its corners
    for (diameter, is_right) in [(7.1, false), (7.9, false), (8.2, true)] {
        let found = look(&cylinder(diameter, -9.0, -4.0));
        if is_right {
            assert_holds(&found);
            continue;
        }
        assert_fails(&found, &["thread"]);
        let (_, text) = told(&found, Subject::Fastener, "/thread");
        assert!(text.contains("across its corners"), "{text}");
        assert_measured(&found, "/thread", diameter, 0.08);
    }
    // a hexagon has them whichever way it is turned
    for degrees_off in [0.0, 7.3, 15.0, 29.9, 44.4] {
        let turn = Move::turn(degrees(degrees_off), Direction::Z).then(at(0.0, 0.0, -9.0));
        let pocket = nut.pocket(mm(0.05), mm(5.0)).unwrap();
        assert_holds(&look(&pocket.moved(turn).unwrap()));
    }
}

#[test]
fn a_countersink_has_ninety_degrees_at_any_size() {
    for size in MetricSize::ALL {
        let screw = Fastener::new(FastenerKind::Countersunk, size, mm(40.0)).unwrap();
        let wide = screw.head().diameter.in_mm() / 2.0;
        let clear = size.clearance_hole(HoleFit::Medium).in_mm();
        let hole = size.thread_hole().in_mm();
        let base = bored(&slab(40.0, -40.0, 0.0), hole, -36.0, 1.0);
        for angle in [60.0, 82.0, 90.0, 100.0] {
            // as wide as the head at the face
            let deep = wide / degrees(angle / 2.0).tan();
            let cone = Solid::cone(mm(0.0), mm(wide), mm(deep), at(0.0, 0.0, 10.0 - deep));
            let lid = slab(40.0, 0.0, 10.0).cut(&cone.unwrap()).unwrap();
            let lid = bored(&lid, clear, -1.0, 11.0);
            let found = fixed(screw, 10.0, &[&lid, &base], Medium::Plastic);
            let (verdict, text) = told(&found, Subject::Fastener, "/head");
            let is_right = verdict == Verdict::Holds(Basis::Sampled);
            assert_eq!(is_right, angle == 90.0, "{size} at {angle}: {text}");
        }
    }
}

#[test]
fn a_deep_countersink_has_a_mouth() {
    let mut joint = Joint::new(FastenerKind::Countersunk, MetricSize::M4, 16.0);
    joint.lid = slab(20.0, 0.0, 12.0);
    for sink in [0.5, 1.5, 4.0] {
        joint.options.sink = mm(sink);
        let hole = joint.screw.hole(&joint.options).unwrap();
        let lid = joint
            .lid
            .cut(&hole.moved(at(0.0, 0.0, 12.0 - sink)).unwrap());
        let base = bored(&joint.base, 3.3, -12.0, 1.0);
        let found = fixed(
            joint.screw,
            12.0 - sink,
            &[&lid.unwrap(), &base],
            Medium::Metal,
        );
        let (verdict, text) = told(&found, Subject::Fastener, "/head");
        assert_eq!(verdict, Verdict::Holds(Basis::Sampled), "{text}");
        // facets take a little of the 8.96 mm that the tool has
        assert!(text.contains("and 8.9"), "{text}");
    }
    // the way down gets a little wider above the head, so its upper wall begins beyond it
    let hole = joint.screw.hole(&HoleOptions::default()).unwrap();
    let lid = joint.lid.cut(&hole.moved(at(0.0, 0.0, 8.0)).unwrap());
    let lid = bored(&bored(&lid.unwrap(), 8.96, 8.0, 13.0), 9.2, 9.5, 13.0);
    let base = bored(&joint.base, 3.3, -12.0, 1.0);
    let found = fixed(joint.screw, 8.0, &[&lid, &base], Medium::Metal);
    let (verdict, text) = told(&found, Subject::Fastener, "/head");
    assert_eq!(verdict, Verdict::Holds(Basis::Sampled), "{text}");
    assert!(
        text.contains("and 9.1") || text.contains("and 9.2"),
        "{text}"
    );
}

#[test]
fn a_countersink_that_breaks_through_leaves_no_floor() {
    let screw = Fastener::new(FastenerKind::Countersunk, MetricSize::M10, mm(30.0)).unwrap();
    let hole = screw.hole(&HoleOptions::default()).unwrap();
    let base = bored(&slab(40.0, -40.0, 0.0), 8.5, -30.0, 1.0);
    let floor = |thick: f64| {
        let lid = slab(40.0, 0.0, thick);
        let lid = lid.cut(&hole.moved(at(0.0, 0.0, thick)).unwrap()).unwrap();
        fixed(screw, thick, &[&lid, &base], Medium::Plastic)
    };
    // the cone goes 5.7 mm deep at the edge of its hole
    let found = floor(5.0);
    let (verdict, text) = told(&found, Subject::Fastener, "/floor");
    assert_eq!(verdict, Verdict::Fails(Basis::Sampled), "{text}");
    assert_measured(&found, "/floor", 0.0, 0.45);
    let found = floor(6.7);
    let (verdict, text) = told(&found, Subject::Fastener, "/floor");
    assert_eq!(verdict, Verdict::Fails(Basis::Sampled), "{text}");
    assert_measured(&found, "/floor", 1.0, 0.3);
    assert_holds(&floor(7.5));
}

#[test]
fn sizes_that_make_no_sense_are_refused_by_name() {
    let screw = Fastener::new(FastenerKind::SocketHeadCap, MetricSize::M4, mm(16.0)).unwrap();
    let bolt = Fastener::new(FastenerKind::HexBolt, MetricSize::M4, mm(16.0)).unwrap();
    let motor = NemaMotor::new(NemaFrame::Nema17);
    let insert = HeatSetInsert::new(MetricSize::M4).unwrap();
    let nut = HexNut(MetricSize::M4);
    let install = Joint::new(FastenerKind::SocketHeadCap, MetricSize::M4, 16.0)
        .made()
        .1;
    // the room for a tool begins 0.05 mm above the head
    for length in [-1.0, 0.0, 0.03, 0.05, f64::NAN, f64::INFINITY] {
        for (own, tool) in [
            (screw, DriveTool::HexKey),
            (screw, DriveTool::Round(mm(9.0))),
            (bolt, DriveTool::Socket),
        ] {
            let fault = own.tool_room(tool, mm(length)).unwrap_err();
            assert!(fault.to_string().contains("room for the tool"), "{fault}");
        }
        let rules = FastenerRules {
            access: mm(length),
            ..FastenerRules::default()
        };
        assert!(install.clone().with_rules(rules).is_err(), "{length}");
    }
    assert!(screw.tool_room(DriveTool::HexKey, mm(0.06)).is_ok());
    for gap in [-0.01, -20.0, f64::NAN, f64::INFINITY] {
        let gap = mm(gap);
        assert!(screw.recess(gap).is_err() && bolt.recess(gap).is_err());
        assert!(insert.hole(gap).is_err());
        assert_eq!(
            nut.pocket(gap, mm(4.0)).unwrap_err().code,
            FaultCode::OutOfRange
        );
        assert!(motor.mount(mm(5.0), HoleFit::Medium, gap).is_err());
        let options = HoleOptions {
            head_gap: gap,
            ..HoleOptions::default()
        };
        assert!(screw.hole(&options).is_err());
    }
    assert_eq!(screw.recess(mm(0.0)).unwrap(), mm(7.0));
    assert!(insert.hole(mm(0.0)).is_ok());
    assert!(nut.pocket(mm(0.0), mm(4.0)).is_ok());
    assert!(motor.mount(mm(5.0), HoleFit::Medium, mm(0.0)).is_ok());
}

#[test]
fn a_thread_without_a_shape_has_no_flank() {
    let usual = ThreadOptions::default();
    let with_depth = |depth: f64| ThreadOptions {
        depth: Some(mm(depth)),
        ..usual
    };
    assert_eq!(usual.half_angle(mm(2.0)).unwrap(), degrees(30.0));
    assert!(with_depth(1.0).half_angle(mm(2.0)).is_ok());
    for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert!(usual.half_angle(mm(bad)).is_err(), "a pitch of {bad}");
        assert!(
            with_depth(1.0).half_angle(mm(bad)).is_err(),
            "a pitch of {bad}"
        );
        assert!(
            with_depth(bad).half_angle(mm(2.0)).is_err(),
            "a depth of {bad}"
        );
    }
    // the flats count without a depth too
    for (crest, root) in [
        (0.5, 0.5),
        (0.9, 0.3),
        (-0.1, 0.2),
        (f64::NAN, 0.2),
        (0.1, f64::INFINITY),
    ] {
        for depth in [None, Some(mm(1.0))] {
            let own = ThreadOptions {
                crest,
                root,
                depth,
                ..usual
            };
            assert!(own.half_angle(mm(2.0)).is_err(), "{own:?}");
        }
    }
}

#[test]
fn a_boss_as_wide_as_its_insert_asks_for_holds() {
    let sizes = MetricSize::ALL
        .into_iter()
        .filter(|own| *own != MetricSize::M10);
    for size in sizes {
        let insert = HeatSetInsert::new(size).unwrap();
        let grip = mm(4.0);
        let length = (grip + insert.length()).in_mm().ceil() + 1.0;
        let screw = Fastener::new(FastenerKind::SocketHeadCap, size, mm(length)).unwrap();
        let clear = size.clearance_hole(HoleFit::Medium).in_mm();
        let lid = bored(&slab(40.0, 0.0, 4.0), clear, -1.0, 5.0);
        let boss = cylinder(insert.boss_diameter().in_mm(), -length - 6.0, 0.0);
        let base = boss.cut(&insert.hole(mm(4.0)).unwrap()).unwrap();
        assert_holds(&fixed(
            screw,
            4.0,
            &[&lid, &base],
            Medium::HeatSetInsert { insert, grip },
        ));
    }
}

#[test]
fn a_recessed_insert_needs_a_clearance_hole_above_it() {
    let screw = Fastener::new(FastenerKind::SocketHeadCap, MetricSize::M4, mm(16.0)).unwrap();
    let insert = HeatSetInsert::new(MetricSize::M4).unwrap();
    let medium = Medium::HeatSetInsert {
        insert,
        grip: mm(2.0),
    };
    let body = bored(&slab(20.0, -22.0, 0.0), 5.6, -18.0, -2.0);
    let made = |diameter: f64| {
        let base = part("base", &bored(&body, diameter, -3.0, 1.0));
        let install =
            FastenerInstall::new(screw, Point3::ORIGIN, -Direction::Z, &base, &base, medium)
                .unwrap();
        report(&[base], vec![install.into()])
    };
    assert_holds(&made(4.5));
    let found = made(3.5);
    assert_fails(&found, &["hole"]);
    assert_measured(&found, "/hole", 3.5, 0.03);
}

#[test]
fn a_recessed_insert_needs_wall_around_its_clearance_hole() {
    let screw = Fastener::new(FastenerKind::SocketHeadCap, MetricSize::M4, mm(16.0)).unwrap();
    let insert = HeatSetInsert::new(MetricSize::M4).unwrap();
    let medium = Medium::HeatSetInsert {
        insert,
        grip: mm(6.0),
    };
    let lid = bored(&slab(20.0, 0.0, 4.0), 4.5, -1.0, 5.0);
    let base = bored(&slab(20.0, -22.0, 0.0), 5.6, -15.0, -2.0);
    let base = bored(&base, 4.5, -3.0, 1.0);
    assert_holds(&fixed(screw, 4.0, &[&lid, &base], medium));

    let relief = Solid::block(mm(20.0), mm(22.0), mm(4.0), at(12.75, 0.0, 0.0)).unwrap();
    let base = base.cut(&relief).unwrap();
    let found = fixed(screw, 4.0, &[&lid, &base], medium);
    assert_fails(&found, &["wall"]);
    let (_, text) = told(&found, Subject::Fastener, "/wall");
    assert!(text.contains("around the hole in second"), "{text}");
    assert_measured(&found, "/wall", 0.5, 0.03);
}

#[test]
fn a_head_that_is_flush_enough_has_its_measured_depth() {
    let screw = Fastener::new(FastenerKind::SocketHeadCap, MetricSize::M3, mm(16.0)).unwrap();
    let base = bored(&slab(20.0, -20.0, 0.0), 2.5, -14.0, 1.0);
    let lid = bored(
        &bored(&slab(20.0, 0.0, 5.97), 3.4, -1.0, 7.0),
        6.5,
        3.0,
        7.0,
    );
    let found = fixed(screw, 3.0, &[&lid, &base], Medium::Plastic);
    assert_holds(&found);
    assert_measured(&found, "/head", 2.97, 1e-6);
}

#[test]
fn a_part_that_begins_where_the_tool_ends_is_not_in_its_way() {
    let joint = Joint::new(FastenerKind::SocketHeadCap, MetricSize::M4, 16.0);
    let (mut parts, install) = joint.made();
    // the head has its top at 6 mm, and the tool comes from 40 mm above it
    parts.push(part("roof", &slab(20.0, 46.0, 50.0)));
    assert_holds(&report(&parts, vec![install.clone().into()]));
    parts[2] = part("roof", &slab(20.0, 45.9, 50.0));
    let found = report(&parts, vec![install.into()]);
    assert_fails(&found, &["tool-access"]);
    assert_measured(&found, "/-z", 39.9, 1e-6);
}
