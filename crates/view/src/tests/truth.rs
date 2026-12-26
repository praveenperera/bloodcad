//! Boxes, balls, cylinders and turned plates by formula, held against every sample and every pixel
//!
//! Nothing here comes from the renderer: a ray meets a body between two places that a quadratic
//! equation and a few planes give, and the directions of the views are written out again

use std::f64::consts::PI;

use feruscad_kernel::V3;
use feruscad_kernel::trig::{cos, hypot, sin};

use crate::ink::FINE;
use crate::layer::{Seen, Spare};
use crate::scene::Scene;
use crate::test_support::{Heap, at, ball, circle, is_near, is_paper, is_red};
use crate::{Cut, Drawing, Pane, Part, Sheet, Side, View};

/// Sides of the round bodies, which stand in for true circles
const SIDES: usize = 240;

/// What a ray meets of a body: from the farther to the nearer height toward the viewer, and the
/// direction that the surface faces at the nearer one
#[derive(Clone, Copy)]
struct Span {
    far: f64,
    near: f64,
    normal: V3,
    /// Whether that is where the cut goes through material
    on_cut: bool,
}

/// A body as what its surfaces have in common, and the same body as triangles
struct Body {
    planes: Vec<(V3, V3)>,
    round: Option<Round>,
    heap: Heap,
}

/// A ball, or an endless cylinder along an axis
struct Round {
    middle: V3,
    axis: Option<V3>,
    radius: f64,
}

/// A turn by two angles in degrees, first about y and then about z
#[derive(Clone, Copy)]
struct Turn(f64, f64);

impl Turn {
    fn of(self, p: V3) -> V3 {
        let [a, b] = [self.0, self.1].map(|d| d * PI / 180.0);
        let q = at(
            p.x * cos(a) + p.z * sin(a),
            p.y,
            p.z * cos(a) - p.x * sin(a),
        );
        at(
            q.x * cos(b) - q.y * sin(b),
            q.x * sin(b) + q.y * cos(b),
            q.z,
        )
    }
}

impl Body {
    /// A box of this size around a place
    fn block(size: V3, turn: Turn, middle: V3) -> Self {
        let half = size * 0.5;
        let mut heap = Heap::default();
        heap.block(-half, half);
        let sides = [
            at(half.x, 0.0, 0.0),
            at(0.0, half.y, 0.0),
            at(0.0, 0.0, half.z),
        ];
        let planes = sides.into_iter().flat_map(|s| [s, -s]);
        let planes = planes.map(|s| (middle + turn.of(s), turn.of(s.unit())));
        Self {
            planes: planes.collect(),
            round: None,
            heap: heap.moved(turn, middle),
        }
    }

    fn cylinder(radius: f64, height: f64, turn: Turn, middle: V3) -> Self {
        let mut heap = Heap::default();
        let half = height / 2.0;
        heap.prism(&circle(radius, SIDES), &[], -half, half);
        let up = turn.of(at(0.0, 0.0, 1.0));
        Self {
            planes: vec![(middle + up * half, up), (middle - up * half, -up)],
            round: Some(Round {
                middle,
                axis: Some(up),
                radius,
            }),
            heap: heap.moved(turn, middle),
        }
    }

    fn ball(radius: f64, middle: V3) -> Self {
        Self {
            planes: vec![],
            round: Some(Round {
                middle,
                axis: None,
                radius,
            }),
            heap: ball(radius, SIDES).moved(Turn(0.0, 0.0), middle),
        }
    }

    /// Where the ray from `o` toward the viewer is within the body and below all further planes
    fn span(&self, o: V3, toward: V3, cut: Option<(V3, V3)>) -> Option<Span> {
        let mut s = Span {
            far: f64::NEG_INFINITY,
            near: f64::INFINITY,
            normal: toward,
            on_cut: false,
        };
        if let Some(r) = &self.round {
            let flat = |v: V3| r.axis.map_or(v, |a| v - a * v.dot(a));
            let (d, from) = (flat(toward), flat(o - r.middle));
            let (a, b, c) = (d.dot(d), d.dot(from), from.dot(from) - r.radius * r.radius);
            if a < 1e-12 {
                if c > 0.0 {
                    return None;
                }
            } else {
                let root = b * b - a * c;
                if root <= 0.0 {
                    return None;
                }
                let root = root.sqrt();
                (s.far, s.near) = ((-b - root) / a, (-b + root) / a);
                s.normal = flat(o + toward * s.near - r.middle).unit();
            }
        }
        let sides = self.planes.iter().map(|&(p, n)| (p, n, false));
        for (through, normal, on_cut) in sides.chain(cut.map(|(p, n)| (p, n, true))) {
            let (rise, past) = (normal.dot(toward), normal.dot(o - through));
            if rise.abs() < 1e-12 {
                if past > 0.0 {
                    return None;
                }
            } else if rise < 0.0 {
                s.far = s.far.max(-past / rise);
            } else if -past / rise < s.near {
                (s.near, s.normal, s.on_cut) = (-past / rise, normal, on_cut);
            }
        }
        (s.far < s.near).then_some(s)
    }
}

impl Heap {
    fn moved(mut self, turn: Turn, middle: V3) -> Self {
        self.points
            .iter_mut()
            .for_each(|p| *p = turn.of(*p) + middle);
        self
    }
}

/// To the right, up and toward the viewer, as the documentation of [`View`] says
fn axes(view: View) -> [V3; 3] {
    let (x, y, z) = (at(1.0, 0.0, 0.0), at(0.0, 1.0, 0.0), at(0.0, 0.0, 1.0));
    // a camera 30 degrees above the ground that has walked 35 degrees around from the front
    let (s, c) = (sin(35.0 * PI / 180.0), cos(35.0 * PI / 180.0));
    let level = 0.75_f64.sqrt();
    match view {
        View::Front => [x, z, -y],
        View::Back => [-x, z, y],
        View::Left => [-y, z, -x],
        View::Right => [y, z, x],
        View::Top => [x, y, z],
        View::Bottom => [x, -y, -z],
        View::Corner => [
            at(c, s, 0.0),
            at(-0.5 * s, 0.5 * c, level),
            at(level * s, -level * c, 0.5),
        ],
        View::Under => [
            at(-c, -s, 0.0),
            at(-0.5 * s, 0.5 * c, level),
            at(-level * s, level * c, -0.5),
        ],
        // both cuts of these tests take away what is in front
        View::Cut(_) => axes(View::Front),
        View::Opened(_) => axes(View::Corner),
        View::Section(side, _) => axes(side.view()),
    }
}

/// A scene with a body of each kind: two of them hide others, and none share space
fn bodies() -> Vec<Body> {
    vec![
        Body::block(at(30.0, 20.0, 8.0), Turn(0.0, 0.0), at(0.0, 0.0, 4.0)),
        Body::ball(7.0, at(-6.0, 1.0, 16.0)),
        Body::cylinder(4.0, 18.0, Turn(90.0, 90.0), at(9.0, 0.0, 13.0)),
        Body::block(at(24.0, 3.0, 16.0), Turn(20.0, 30.0), at(2.0, 22.0, 14.0)),
    ]
}

fn parts(bodies: &[Body]) -> Vec<Part> {
    let names = ["box", "ball", "cylinder", "plate"];
    let parts = bodies.iter().zip(names);
    parts.map(|(b, name)| b.heap.part(name)).collect()
}

fn views() -> Vec<View> {
    let cut = Cut::y(1.5);
    vec![
        View::Front,
        View::Back,
        View::Left,
        View::Right,
        View::Top,
        View::Bottom,
        View::Corner,
        View::Under,
        View::Cut(cut),
        View::Opened(cut),
        // edge on, and from below, where the other half goes
        Side::Right.section(Cut::z(12.0)),
        Side::Bottom.section(Cut::z(12.0)),
    ]
}

fn plane_of(view: View) -> Option<(V3, V3)> {
    let (View::Cut(c) | View::Opened(c) | View::Section(_, c)) = view else {
        return None;
    };
    Some((c.through(), c.away()))
}

/// The nearest body on a ray, and what the ray meets of it
fn nearest(bodies: &[Body], o: V3, toward: V3, cut: Option<(V3, V3)>) -> Option<(usize, Span)> {
    let spans = bodies.iter().map(|b| b.span(o, toward, cut)).enumerate();
    let spans = spans.filter_map(|(i, s)| Some((i, s?)));
    spans.max_by(|(_, a), (_, b)| a.near.total_cmp(&b.near))
}

/// The heading and the views of a sheet, each with the truth at some places of every pixel
fn sheet_of(bodies: &[Body]) -> Drawing {
    let sheet = Sheet::new("truth", parts(bodies)).with_views(views());
    sheet.draw().unwrap()
}

#[test]
fn every_sample_shows_the_body_and_the_height_that_the_formulas_give() {
    let bodies = bodies();
    let parts = parts(&bodies);
    let scene = Scene::new(&parts, None, &[], None).unwrap();
    // how far the flat sides of a round body lie within it, in both directions of a ball
    let sag = 2.0 * 7.0 * (1.0 - cos(PI / SIDES as f64));
    let drawing = sheet_of(&bodies);
    assert_eq!(drawing.panes.len(), views().len());
    for pane in &drawing.panes {
        let view = pane.view();
        let [right, up, toward] = axes(view);
        let cut = plane_of(view);
        let layer = pane
            .frame
            .surfaces(&scene, &mut Spare::default())
            .unwrap()
            .solid;
        let step = 1.0 / (pane.scale() * FINE as f64);
        let [x0, y0] = pane.pixel_of(at(0.0, 0.0, 0.0));
        let (x0, y0) = (x0 - pane.left() as f64, y0 - pane.top() as f64);
        let ray = |u: f64, v: f64| {
            let x = (u + 0.5) * step - x0 / pane.scale();
            let y = y0 / pane.scale() - (v + 0.5) * step;
            nearest(&bodies, right * x + up * y, toward, cut)
        };
        let row =
            |v: usize| -> Vec<_> { (0..layer.width).map(|u| ray(u as f64, v as f64)).collect() };
        let mut rows = [row(0), row(1), row(2)];
        let (mut judged, mut full) = (0, 0);
        for v in 1..layer.height - 1 {
            for u in 1..layer.width - 1 {
                let body = |r: usize, u: usize| rows[r][u].map(|(body, span)| (body, span.on_cut));
                let here = body(1, u);
                full += usize::from(here.is_some());
                // at an edge a sample may show either side
                if (0..3).any(|r| (u - 1..u + 2).any(|u| body(r, u) != here)) {
                    continue;
                }
                let i = v * layer.width + u;
                let seen = layer.owner[i].seen();
                let Some((body, span)) = rows[1][u] else {
                    assert_eq!(seen, Seen::Nothing, "{view:?} {u} {v}");
                    continue;
                };
                let slope = span.normal.dot(toward).abs();
                if slope < 0.05 {
                    continue;
                }
                let on_cut = span.on_cut;
                match seen {
                    Seen::Outside(t) => {
                        let part = scene.first.partition_point(|&first| first <= t) - 1;
                        assert!(part == body && !on_cut, "{view:?} {u} {v}: {part}");
                    }
                    Seen::CutFace(part) => {
                        assert!(part == body && on_cut, "{view:?} {u} {v}: {part}");
                    }
                    other => panic!("{view:?} {u} {v}: {other:?} at body {body}"),
                }
                let round = if bodies[body].round.is_some() && !on_cut {
                    sag
                } else {
                    0.0
                };
                let slack = 1e-6 + (round + step / 64.0) / slope;
                let found = layer.depth[i];
                assert!(
                    is_near(found, span.near, slack),
                    "{view:?} {u} {v}: {found} and not {} at body {body}",
                    span.near
                );
                judged += 1;
            }
            if v + 2 < layer.height {
                rows.rotate_left(1);
                rows[2] = row(v + 2);
            }
        }
        assert!(judged * 20 > full * 19, "{view:?}: {judged} of {full}");
    }
}

#[test]
fn every_pixel_of_the_picture_is_paper_or_part_as_the_formulas_say() {
    let bodies = bodies();
    let drawing = sheet_of(&bodies);
    for pane in &drawing.panes {
        let view = pane.view();
        let [right, up, toward] = axes(view);
        let origin = pane.pixel_of(at(0.0, 0.0, 0.0));
        let full = |x: usize, y: usize| {
            let a = (x as f64 + 0.5 - origin[0]) / pane.scale();
            let b = (origin[1] - y as f64 - 0.5) / pane.scale();
            nearest(&bodies, right * a + up * b, toward, plane_of(view)).is_some()
        };
        let places: Vec<[f64; 2]> = bodies
            .iter()
            .flat_map(|b| b.heap.points.iter().map(|&p| pane.pixel_of(p)))
            .collect();
        let range = |k: usize| {
            let of = |f: fn(f64, f64) -> f64, from| places.iter().map(|p| p[k]).fold(from, f);
            of(f64::min, f64::MAX) as usize - 4..of(f64::max, 0.0) as usize + 5
        };
        let (wide, high) = (range(0), range(1));
        let truth: Vec<Vec<bool>> = high
            .clone()
            .map(|y| wide.clone().map(|x| full(x, y)).collect())
            .collect();
        let mut judged = [0, 0];
        for j in 3..truth.len() - 3 {
            for i in 3..truth[j].len() - 3 {
                let here = truth[j][i];
                // the outline is up to three pixels wide
                let near = &truth[j - 3..j + 4];
                if near
                    .iter()
                    .any(|r| r[i - 3..i + 4].iter().any(|&t| t != here))
                {
                    continue;
                }
                let (x, y) = (wide.start + i, high.start + j);
                let color = drawing.picture.pixel(x, y).unwrap();
                assert_eq!(is_paper(color), !here, "{view:?} {x} {y}: {color:?}");
                judged[usize::from(here)] += 1;
            }
        }
        assert!(
            judged[0] > 1000 && judged[1] > 10_000,
            "{view:?}: {judged:?}"
        );
    }
    assert_eq!(drawing.problems, Vec::<String>::new());
}

/// Red pixels over the two blocks of a stack. The names of the x axis beside them are red too
fn reds(d: &Drawing) -> usize {
    let corners = (0..8).map(|i| {
        let of = |bit: i32, low: f64, high: f64| if i & bit == 0 { low } else { high };
        at(of(1, -10.0, 10.0), of(2, -8.0, 8.0), of(4, 0.0, 19.9))
    });
    let corners: Vec<V3> = corners.collect();
    let in_pane = |pane: &Pane| {
        let seen = corners.iter().map(|&p| pane.pixel_of(p));
        let [mut low, mut high] = [[f64::MAX; 2], [0.0_f64; 2]];
        for p in seen {
            low = [low[0].min(p[0]), low[1].min(p[1])];
            high = [high[0].max(p[0]), high[1].max(p[1])];
        }
        (low[1] as usize..high[1] as usize)
            .flat_map(|y| (low[0] as usize..high[0] as usize).map(move |x| (x, y)))
            .filter(|&(x, y)| is_red(d.picture.pixel(x, y).unwrap()))
            .count()
    };
    d.panes.iter().map(in_pane).sum()
}

#[test]
fn an_overlap_of_a_tenth_is_marked_and_parts_that_touch_have_no_mark() {
    let stack = |sunk: f64| {
        let cube = |z| Body::block(at(20.0, 16.0, 10.0), Turn(0.0, 0.0), at(0.0, 0.0, z));
        let parts = parts(&[cube(5.0), cube(15.0 - sunk)]);
        Sheet::new("stack", parts).draw().unwrap()
    };
    let (sunk, clean) = (stack(0.1), stack(0.0));
    assert_eq!(clean.problems, Vec::<String>::new());
    assert!(clean.overlaps.is_empty());
    assert_eq!(reds(&clean), 0);
    let [overlap] = &sunk.overlaps[..] else {
        panic!("{:?}", sunk.problems)
    };
    // one or two rows of rays go through a layer this thin from its edge, and very many from above
    let volume = 20.0 * 16.0 * 0.1;
    assert!(is_near(overlap.volume, volume, 0.02 * volume));
    assert!(is_near(overlap.size.z, 0.1, 0.01) && is_near(overlap.middle.z, 9.95, 0.01));
    assert!(sunk.problems[0].starts_with("collision 1: box and ball share about "));
    assert!(reds(&sunk) > 500);
}

#[test]
fn a_hole_of_four_tenths_is_seen_at_its_place_and_nowhere_else() {
    let plate = |hole: Option<f64>| {
        let mut heap = Heap::default();
        let around: Vec<[f64; 2]> = circle(1.0, 32)
            .iter()
            .map(|[x, y]| {
                let far = x.abs().max(y.abs());
                [20.0 * x / far, 15.0 * y / far]
            })
            .collect();
        let hole = hole.map_or(vec![], |radius| circle(radius, 32));
        heap.prism(&around, &hole, 0.0, 3.0);
        let sheet = Sheet::new("plate", vec![heap.part("plate")]);
        sheet.with_views(vec![View::Top]).draw().unwrap()
    };
    let (with, without) = (plate(Some(0.2)), plate(None));
    let pane = &with.panes[0];
    let [x, y] = pane.pixel_of(at(0.0, 0.0, 3.0));
    assert!(is_paper(with.color_at(0, at(0.0, 0.0, 3.0))));
    assert!(!is_paper(without.color_at(0, at(0.0, 0.0, 3.0))));
    let far = 0.2 * pane.scale();
    let mut other = 0;
    for v in pane.top()..pane.top() + pane.height() {
        for u in 0..with.picture.width() {
            if with.picture.pixel(u, v) != without.picture.pixel(u, v) {
                let from = hypot(u as f64 + 0.5 - x, v as f64 + 0.5 - y);
                // soft shade reaches 8 pixels from the rim
                assert!(from < far + 8.0 * 2.0_f64.sqrt() + 2.0, "{u} {v}");
                other += 1;
            }
        }
    }
    assert!(f64::from(other) > PI * far * far);
}

#[test]
fn a_gap_between_two_parts_is_open_and_parts_without_one_have_none() {
    let pair = |gap: f64| {
        let cube = |x| Body::block(at(20.0, 16.0, 10.0), Turn(0.0, 0.0), at(x, 0.0, 5.0));
        let parts = parts(&[cube(-10.0 - gap / 2.0), cube(10.0 + gap / 2.0)]);
        let sheet = Sheet::new("pair", parts).with_views(vec![View::Front]);
        sheet.draw().unwrap()
    };
    let open = |d: &Drawing| {
        let pane = &d.panes[0];
        let [[x0, y], [x1, _]] = [-5.0, 5.0].map(|x| pane.pixel_of(at(x, -8.0, 5.3)));
        let row = x0 as usize..x1 as usize;
        row.filter(|&x| is_paper(d.picture.pixel(x, y as usize).unwrap()))
            .count()
    };
    let gap = 0.4;
    let d = pair(gap);
    assert!(d.problems.is_empty());
    let wide = gap * d.panes[0].scale();
    let found = open(&d) as f64;
    // the outlines on both sides take up to three pixels
    assert!(
        found > 0.0 && found <= wide + 1.0 && found >= wide - 4.0,
        "{found} of {wide}"
    );
    assert_eq!(open(&pair(0.0)), 0);
}
