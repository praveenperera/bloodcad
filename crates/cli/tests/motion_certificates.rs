//! Continuous motion certificates through the language and command

#[path = "shared/folder.rs"]
mod folder;

use feruscad::motion_certificate::{Certificate, verify};
use folder::{Folder, assert_has};
use serde::Deserialize;
use serde_json::value::RawValue;

const MODEL: &str = r#"
fn build() -> Result<Design> {
    let arm = part("arm", box(width: 4mm, depth: 4mm, height: 4mm, center: (8mm, 0mm, 2mm))?)?
    let guide = part("guide", box(width: 4mm, depth: 4mm, height: 4mm, center: (8mm, 8mm, 2mm))?)?
    let clearance = MOTION
    design(parts: [arm, guide], requirements: [clearance])
}
"#;

const SLIDE: &str =
    "slide_clearance(moving: arm, still: guide, along: X, from: 0mm, to: 10mm, gap: 3mm)?";
const TURN: &str =
    "turn_clearance(moving: arm, still: guide, around: Z, from: -80deg, to: 10deg, gap: 1mm)?";

#[derive(Deserialize)]
struct Output<'a> {
    #[serde(borrow)]
    motion_certificates: Vec<Motion<'a>>,
}

#[derive(Deserialize)]
struct Motion<'a> {
    status: &'a str,
    certificate: &'a RawValue,
}

#[test]
fn cli_proofs_round_trip_through_json() {
    for (name, motion) in [("certify-slide", SLIDE), ("certify-turn", TURN)] {
        let model = MODEL.replace("MOTION", motion);
        let folder = Folder::new(name, &[("motion.fcad", &model)]);
        let (exit, output) = folder.told(&["check", "motion.fcad", "--certify-motion", "--json"]);
        assert_eq!(exit, 0, "{output}");
        let output: Output<'_> = serde_json::from_str(&output).unwrap();
        let [motion] = output.motion_certificates.as_slice() else {
            panic!("expected one motion");
        };
        assert_eq!(motion.status, "certified");
        let bytes = motion.certificate.get().as_bytes();
        let mut certificate: Certificate = serde_json::from_slice(bytes).unwrap();
        assert!(verify(&certificate));
        certificate.pairs[0].spans.clear();
        assert!(!verify(&certificate));
    }
}

#[test]
fn clearance_certification_is_opt_in_and_refuses_an_unproven_gap() {
    let model = MODEL.replace("MOTION", &SLIDE.replace("3mm", "4mm"));
    let folder = Folder::new("certify-limit", &[("motion.fcad", &model)]);
    let (exit, output) = folder.told(&["check", "motion.fcad", "--json"]);
    assert_eq!(exit, 0, "{output}");
    assert!(!output.contains("motion_certificates"));
    let (exit, output) = folder.told(&["check", "motion.fcad", "--certify-motion"]);
    assert_eq!(exit, 1, "{output}");
    assert_has(
        &output,
        &["motion not_clear", "motion clearance was not certified"],
    );
}
