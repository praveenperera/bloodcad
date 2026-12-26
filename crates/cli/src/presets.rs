//! What is known of a printer without measuring it

/// A printer that somebody can name
pub struct Preset {
    /// As a caller writes it
    pub id: &'static str,
    /// As its maker writes it
    pub name: &'static str,
    /// Width, depth and height that it can print in, in mm, as its maker says
    pub bed: [u16; 3],
    /// What a reader has to know about the bed
    pub note: Option<&'static str>,
}

/// The nozzle that all of them come with, in mm. A profile has it only in its name, as no check asks for it
pub const NOZZLE: f64 = 0.4;

/// The first layer for that nozzle, in mm, which is the default of a profile too
pub const FIRST_LAYER: f64 = 0.2;

/// Gaps, holes and the spread of the first layer are not here. They differ from one printer to the next of the same kind, and with the
/// filament, so a number would only look as if somebody had measured it
pub const PRESETS: [Preset; 10] = [
    Preset::new("bambu-a1", "Bambu Lab A1", [256, 256, 256]),
    Preset::new("bambu-a1-mini", "Bambu Lab A1 mini", [180, 180, 180]),
    Preset::new("bambu-p1s", "Bambu Lab P1S", [256, 256, 256]),
    Preset::new("bambu-x1c", "Bambu Lab X1 Carbon", [256, 256, 256]),
    Preset {
        note: Some("the space that both nozzles reach. With the left one alone it is 325 mm wide"),
        ..Preset::new("bambu-h2d", "Bambu Lab H2D", [300, 320, 325])
    },
    Preset::new("prusa-mk4", "Original Prusa MK4", [250, 210, 220]),
    Preset::new("prusa-core-one", "Prusa CORE One", [250, 220, 270]),
    Preset::new("prusa-mini", "Original Prusa MINI", [180, 180, 180]),
    Preset {
        note: Some(
            "the smallest of its three sizes. Write the bed of a larger one into printer.json",
        ),
        ..Preset::new("voron-2.4", "Voron 2.4", [250, 250, 220])
    },
    Preset::new("ender-3", "Creality Ender 3", [220, 220, 250]),
];

impl Preset {
    const fn new(id: &'static str, name: &'static str, bed: [u16; 3]) -> Self {
        Self {
            id,
            name,
            bed,
            note: None,
        }
    }

    pub fn named(id: &str) -> Option<&'static Self> {
        PRESETS.iter().find(|own| own.id == id)
    }

    /// Its file, with only what its maker says. All else stays a default that every report names
    pub fn profile(&self) -> String {
        let [width, depth, height] = self.bed;
        format!(
            r#"{{
  "format": "kit-printer",
  "version": 1,
  "name": "{}, {NOZZLE} mm nozzle",
  "bed_mm": {{ "width": {width}, "depth": {depth}, "height": {height} }},
  "first_layer": {{ "height_mm": {FIRST_LAYER} }}
}}
"#,
            self.name
        )
    }
}

/// The file for a printer that nobody named. All values are defaults
pub fn unknown() -> &'static str {
    r#"{
  "format": "kit-printer",
  "version": 1,
  "name": "my printer"
}
"#
}

/// Whether a file is as this program writes it for one of these printers, so that nobody loses anything with it
pub fn is_untouched(text: &str) -> bool {
    text == unknown() || PRESETS.iter().any(|own| own.profile() == text)
}

#[cfg(test)]
mod tests {
    use feruscad::{Printer, mm};

    use super::*;

    #[test]
    fn every_profile_is_one_that_a_model_takes_and_says_what_nobody_measured() {
        let unmeasured = [
            "fits_mm.press",
            "fits_mm.snug",
            "fits_mm.sliding",
            "fits_mm.loose",
            "hole_allowance_mm",
            "first_layer.relief_mm",
        ];
        for preset in &PRESETS {
            let printer = Printer::parse(&preset.profile()).expect(preset.id);
            let bed = printer.bed();
            let sides = [bed.width, bed.depth, bed.height];
            assert_eq!(sides, preset.bed.map(|own| mm(f64::from(own))));
            assert_eq!(printer.defaults(), unmeasured, "{}", preset.id);
            assert!(is_untouched(&preset.profile()));
        }
        let printer = Printer::parse(unknown()).expect("a profile");
        assert_eq!(printer.defaults(), Printer::unmeasured().defaults());
        assert!(!is_untouched(r#"{"format": "kit-printer", "version": 1}"#));
    }
}
