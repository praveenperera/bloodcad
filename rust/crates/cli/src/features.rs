//! The holes, slots, pockets and bosses of each part of a design with their sizes, and its thinnest wall

use std::fmt::Write as _;
use std::time::Duration;

use feruscad::{Budget, Design, Fault, Feature, FeatureKind, HoleEnd, Length, OutlineShape, Solid};
use feruscad_kernel::{Taper, Thinnest};
use feruscad_lang::json::Json;
use feruscad_lang::without_noise;

use crate::measure::{rounded, span, span_json, walls_stopped};
use crate::show::point;

/// How long the search for the features of one body may take, and then the one for its thinnest wall
const MOST_TIME: Duration = Duration::from_secs(15);

/// A body with what was found on it. A search that took too long has its fault, which is not the same
/// as one that found nothing
struct Found {
    features: Result<Vec<Feature>, Fault>,
    thinnest: Result<Thinnest, Fault>,
}

impl Found {
    fn of(solid: &Solid, time: Duration) -> Self {
        // each has its own time, so a long search for one does not take the other away
        let budget = || Budget::new().time(time);
        let features = budget().run(|| {
            let mut all = solid.features()?;
            all.retain(|own| is_told(&own.kind()));
            Ok(all)
        });
        let thinnest = budget().run(|| {
            let found = solid.kernel().thinnest(Taper::STANDARD);
            found.map_err(|_| walls_stopped())
        });
        Self { features, thinnest }
    }

    fn json(&self) -> Vec<(&'static str, Json)> {
        let problem = |own: Option<&Fault>| Json::text_or_null(own.map(ToString::to_string));
        let all = self.features.as_deref().unwrap_or_default();
        let wall = self.thinnest.as_ref().ok().and_then(|own| own.wall);
        vec![
            ("features", Json::List(all.iter().map(feature).collect())),
            ("problem", problem(self.features.as_ref().err())),
            ("thinnest_wall", span_json(wall)),
            ("wall_problem", problem(self.thinnest.as_ref().err())),
        ]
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
            let found = Found::of(body.solid(), MOST_TIME);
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
                Ok(own) => span(own.wall),
                Err(fault) => format!("not known: {fault}"),
            };
            let _ = writeln!(out, "  thinnest wall: {wall}");
        }
    }
}

pub fn json(design: &Design) -> Json {
    let parts = design.parts().iter().map(|part| {
        let bodies = part.bodies();
        let bodies = bodies.iter().map(|body| {
            let mut fields = vec![("name", body.name().as_str().into())];
            fields.extend(Found::of(body.solid(), MOST_TIME).json());
            Json::Object(fields)
        });
        Json::Object(vec![
            ("name", part.name().as_str().into()),
            ("bodies", Json::List(bodies.collect())),
        ])
    });
    Json::List(parts.collect())
}

/// A part of a direction without what a computation leaves in its last digits, and never the negative
/// zero
fn without_dust(own: f64) -> f64 {
    (own * 1e12).round() / 1e12 + 0.0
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
            ("shape", outline(shape)),
            ("depth_mm", size(depth)),
        ],
        FeatureKind::Boss { radius, height } => vec![
            ("kind", "boss".into()),
            ("diameter_mm", size(radius * 2.0)),
            ("height_mm", size(height)),
        ],
        FeatureKind::Post { shape, height } => vec![
            ("kind", "post".into()),
            ("shape", outline(shape)),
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
        Json::List(parts.map(|x| Json::Number(without_dust(x))).into())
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

/// The outline of a pocket or a post with its sizes
fn outline(own: OutlineShape) -> Json {
    let count = |sides: usize| Json::Number(sides as f64);
    Json::Object(match own {
        OutlineShape::Regular { sides, across } => vec![
            ("kind", "regular".into()),
            ("sides", count(sides)),
            ("across_mm", size(across)),
        ],
        OutlineShape::Rectangle { width, length } => vec![
            ("kind", "rectangle".into()),
            ("width_mm", size(width)),
            ("length_mm", size(length)),
        ],
        OutlineShape::Other {
            sides,
            width,
            length,
        } => vec![
            ("kind", "other".into()),
            ("sides", count(sides)),
            ("width_mm", size(width)),
            ("length_mm", size(length)),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use feruscad::{Point3, mm};

    #[test]
    fn a_search_without_time_is_told_apart_from_one_that_finds_nothing() {
        // the sides of a cone lie across from nothing
        let cone = Solid::cone(mm(10.0), mm(0.0), mm(10.0), Point3::ORIGIN).unwrap();
        let written = |time: Duration| Json::Object(Found::of(&cone, time).json()).to_string();
        let whole = written(MOST_TIME);
        for own in ["thinnest_wall", "problem", "wall_problem"] {
            assert!(whole.contains(&format!("\"{own}\":null")), "{whole}");
        }
        let stopped = written(Duration::ZERO);
        assert!(stopped.contains("\"thinnest_wall\":null"), "{stopped}");
        for own in ["problem", "wall_problem"] {
            assert!(stopped.contains(&format!("\"{own}\":\"")), "{stopped}");
        }
    }
}
