//! The holes, slots, pockets and bosses of each part of a design with their sizes, and its thinnest wall

use std::fmt::Write as _;
use std::time::Duration;

use feruscad::{Budget, Design, Fault, Feature, FeatureKind, HoleEnd, Length, OutlineShape, Solid};
use feruscad_kernel::{Taper, Thinnest};
use feruscad_lang::json::Json;
use feruscad_lang::without_noise;

use crate::measure::{length, rounded, span, span_json};
use crate::show::point;

/// How long the search for the thinnest wall of one body may take
const WALL_TIME: Duration = Duration::from_secs(15);

/// A body with what was found on it
struct Found {
    features: Result<Vec<Feature>, Fault>,
    /// None when the search took too long
    thinnest: Option<Thinnest>,
}

impl Found {
    fn of(solid: &Solid) -> Self {
        let features = solid.features().map(|mut all| {
            all.retain(|own| is_told(&own.kind()));
            all
        });
        let budget = Budget::new().time(WALL_TIME);
        let thinnest = budget.run(|| Ok(solid.kernel().thinnest(Taper::STANDARD)));
        Self {
            features,
            thinnest: thinnest.ok().and_then(Result::ok),
        }
    }
}

/// Whether it is one that a summary has. Rounded edges and the like are left to `measure --features`
fn is_told(kind: &FeatureKind) -> bool {
    match kind {
        FeatureKind::Hole { .. }
        | FeatureKind::Slot { .. }
        | FeatureKind::Pocket { .. }
        | FeatureKind::Boss { .. }
        | FeatureKind::Post { .. } => true,
        FeatureKind::Round { .. }
        | FeatureKind::Chamfer { .. }
        | FeatureKind::Cone { .. }
        | FeatureKind::Ball { .. }
        | FeatureKind::Ring { .. }
        | FeatureKind::Arc { .. } => false,
    }
}

pub fn text(out: &mut String, design: &Design) {
    for part in design.parts() {
        for body in part.bodies() {
            let own = if body.name() == part.name() {
                String::new()
            } else {
                format!(" {}", body.name())
            };
            let _ = writeln!(out, "features of {}{own}:", part.name());
            let found = Found::of(body.solid());
            match &found.features {
                Ok(all) if all.is_empty() => {
                    out.push_str("  no holes, slots, pockets or bosses\n");
                }
                Ok(all) => {
                    for own in all {
                        let _ = writeln!(out, "  {}", without_noise(&own.to_string()));
                    }
                }
                Err(fault) => {
                    let _ = writeln!(out, "  not known: {fault}");
                }
            }
            let wall = match found.thinnest {
                Some(own) => span(own.wall),
                None => "not known, as the search took too long".into(),
            };
            let _ = writeln!(out, "  thinnest wall: {wall}");
        }
    }
}

pub fn json(design: &Design) -> Json {
    let parts = design.parts().iter().map(|part| {
        let bodies = part.bodies();
        let bodies = bodies.iter().map(|body| {
            let found = Found::of(body.solid());
            let problem = found.features.as_ref().err().map(ToString::to_string);
            let all = found.features.unwrap_or_default();
            Json::Object(vec![
                ("name", body.name().as_str().into()),
                ("features", Json::List(all.iter().map(feature).collect())),
                (
                    "thinnest_wall",
                    span_json(found.thinnest.and_then(|own| own.wall)),
                ),
                ("problem", Json::text_or_null(problem)),
            ])
        });
        Json::Object(vec![
            ("name", part.name().as_str().into()),
            ("bodies", Json::List(bodies.collect())),
        ])
    });
    Json::List(parts.collect())
}

/// Without the noise of a computation
fn size(own: Length) -> Json {
    Json::Number(rounded(own.in_mm()))
}

/// A feature with its sizes. Which ones there are depends on its kind
fn feature(own: &Feature) -> Json {
    let sizes = match own.kind() {
        FeatureKind::Hole {
            radius,
            depth,
            mouth,
            floor,
        } => vec![
            ("kind", "hole".into()),
            ("diameter_mm", size(radius * 2.0)),
            ("depth_mm", size(depth)),
            ("mouth", end(mouth)),
            ("floor", end(floor)),
        ],
        FeatureKind::Slot {
            width,
            length,
            depth,
            open,
            ..
        } => vec![
            ("kind", "slot".into()),
            ("width_mm", size(width)),
            ("length_mm", size(length)),
            ("depth_mm", size(depth)),
            ("open", Json::Bool(open)),
        ],
        FeatureKind::Pocket { shape, depth, .. } => vec![
            ("kind", "pocket".into()),
            ("shape", outline(shape).into()),
            ("depth_mm", size(depth)),
        ],
        FeatureKind::Boss { radius, height } => vec![
            ("kind", "boss".into()),
            ("diameter_mm", size(radius * 2.0)),
            ("height_mm", size(height)),
        ],
        FeatureKind::Post { shape, height } => vec![
            ("kind", "post".into()),
            ("shape", outline(shape).into()),
            ("height_mm", size(height)),
        ],
        _ => Vec::new(),
    };
    let mut fields = vec![("text", without_noise(&own.to_string()).into())];
    fields.extend(sizes);
    if let Some(through) = own.goes_through() {
        fields.push(("through", Json::Bool(through)));
    }
    fields.push(("at_mm", point(own.at())));
    let along = own.axis().map(|own| {
        let parts = [own.x(), own.y(), own.z()];
        Json::List(parts.map(Json::Number).into())
    });
    fields.push(("along", along.unwrap_or(Json::Null)));
    Json::Object(fields)
}

/// What is at one end of a hole
fn end(own: HoleEnd) -> Json {
    Json::Object(match own {
        HoleEnd::Open => vec![("kind", "open".into())],
        HoleEnd::Counterbore { radius, depth } => vec![
            ("kind", "counterbore".into()),
            ("diameter_mm", size(radius * 2.0)),
            ("depth_mm", size(depth)),
        ],
        HoleEnd::Countersink { radius, angle } => vec![
            ("kind", "countersink".into()),
            ("diameter_mm", size(radius * 2.0)),
            ("angle_deg", Json::Number(rounded(angle.in_degrees()))),
        ],
        HoleEnd::Flat => vec![("kind", "flat".into())],
        HoleEnd::Pointed { angle } => vec![
            ("kind", "pointed".into()),
            ("angle_deg", Json::Number(rounded(angle.in_degrees()))),
        ],
        HoleEnd::Ball => vec![("kind", "ball".into())],
        HoleEnd::Narrower { radius, open } => vec![
            ("kind", "narrower".into()),
            ("diameter_mm", size(radius * 2.0)),
            ("open", Json::Bool(open)),
        ],
        HoleEnd::Closed => vec![("kind", "closed".into())],
    })
}

fn outline(own: OutlineShape) -> String {
    match own {
        OutlineShape::Regular { sides, across } => {
            format!("{sides} sides, {} across", length(across.in_mm()))
        }
        OutlineShape::Rectangle {
            width,
            length: long,
        } => {
            format!("{} x {}", length(width.in_mm()), length(long.in_mm()))
        }
        OutlineShape::Other {
            sides,
            width,
            length: long,
        } => format!(
            "{sides} sides in {} x {}",
            length(width.in_mm()),
            length(long.in_mm())
        ),
    }
}
