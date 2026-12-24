//! Screw threads

use bloodcad::{Hand, Length, RidgeOptions, Solid, ThreadOptions, ThreadSize};

use crate::host::Registry;

/// The shape of a thread, as the last arguments of a rod and its cutter
fn shaped(
    crest: Option<f64>,
    root: Option<f64>,
    depth: Option<Length>,
    hand: Option<Hand>,
    lead_in: Option<bool>,
) -> ThreadOptions {
    let usual = ThreadOptions::default();
    ThreadOptions {
        crest: crest.unwrap_or(usual.crest),
        root: root.unwrap_or(usual.root),
        depth,
        hand: hand.unwrap_or(usual.hand),
        lead_in: lead_in.unwrap_or(usual.lead_in),
    }
}

pub(super) fn register(all: &mut Registry) {
    all.function(
        "threaded_rod",
        "a rod with a screw thread that stands on the origin, as in `threaded_rod(diameter: 12mm, pitch: 1.75mm, length: 20mm, clearance: 0.4mm)?` for M12. `clearance` is the gap to the hole of a `thread_cutter` with the same one, and each takes half of it. Threads print best upright, with a pitch of 1.5 mm or more. `crest` and `root` are the flats as parts of the pitch, `depth` is the height of the ridge, which follows from flanks at 60 degrees without it, and both ends slope, so that a nut finds its way, unless `lead_in` is false",
        ["!diameter", "!pitch", "!length", "!clearance", "!crest", "!root", "!depth", "!hand", "!lead_in"],
        |diameter: Length, pitch: Length, length: Length, clearance: Length, crest: Option<f64>, root: Option<f64>, depth: Option<Length>, hand: Option<Hand>, lead_in: Option<bool>| {
            let size = ThreadSize { diameter, pitch, length, clearance };
            Solid::threaded_rod(size, &shaped(crest, root, depth, hand, lead_in))
        },
    );
    all.function(
        "thread_cutter",
        "what to cut from a part for a threaded hole, standing on the origin, as in `part.cut(thread_cutter(diameter: 12mm, pitch: 1.75mm, length: 10mm, clearance: 0.4mm)?)?`. It reaches a little past both ends, so that a hole as long as the part goes through. Give it the sizes and the options of its `threaded_rod`",
        ["!diameter", "!pitch", "!length", "!clearance", "!crest", "!root", "!depth", "!hand", "!lead_in"],
        |diameter: Length, pitch: Length, length: Length, clearance: Length, crest: Option<f64>, root: Option<f64>, depth: Option<Length>, hand: Option<Hand>, lead_in: Option<bool>| {
            let size = ThreadSize { diameter, pitch, length, clearance };
            Solid::thread_cutter(size, &shaped(crest, root, depth, hand, lead_in))
        },
    );
    all.function(
        "thread_ridge",
        "only the ridge of a thread on a round wall, for a cap or a jar. Join it to a wall of this radius, or cut it from a hole with `inward: true`. Its middle climbs from the ground to `height`. `depth` is the height of the tooth, 0.6 of the pitch without it, and `half_width` and `crest` are half of its width at the wall and at its top",
        ["!radius", "!pitch", "!height", "!depth", "!half_width", "!crest", "!hand", "!inward"],
        |radius: Length, pitch: Length, height: Length, depth: Option<Length>, half_width: Option<Length>, crest: Option<Length>, hand: Option<Hand>, inward: Option<bool>| {
            let usual = RidgeOptions::default();
            let how = RidgeOptions {
                depth,
                half_width,
                crest: crest.unwrap_or(usual.crest),
                hand: hand.unwrap_or(usual.hand),
                inward: inward.unwrap_or(usual.inward),
            };
            Solid::thread_ridge(radius, pitch, height, &how)
        },
    );
}
