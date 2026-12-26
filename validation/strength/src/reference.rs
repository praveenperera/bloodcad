//! Solves a case with gmsh and CalculiX on finer and finer meshes

use crate::Trouble;
use crate::bench::{Bench, read, write};
use crate::case::{Case, Inside, Question};
use crate::deck::{Contact, Solved};
use crate::expected::{Expected, Sure};
use crate::field::{AWAY, Field, Found};
use crate::mesh::{Grain, Mesh};
use crate::patch::{Facets, Sharp};
use crate::point::Point;
use crate::skin::Skin;
use crate::surface::Surface;
use crate::tensor::Tensor;
use crate::words::{of_point, short};

/// One mesh with its solution
pub struct Run {
    /// The pieces
    pub mesh: Mesh,
    /// Their strain and ways
    pub field: Field,
    /// What is largest
    pub found: Found,
    /// Where it is sharp
    pub sharp: Vec<Sharp>,
}

/// Lets gmsh fill a body and CalculiX solve it
pub fn solve(body: &Facets, case: &Case, grain: Grain, bench: &Bench) -> Result<Run, Trouble> {
    let mesh = fill(body, case, grain, bench)?;
    bear(body, case, mesh, bench)
}

/// Lets gmsh fill a body
fn fill(body: &Facets, case: &Case, grain: Grain, bench: &Bench) -> Result<Mesh, Trouble> {
    let lines = body.lines(case.holds.len())?;
    let file = |name: &str| bench.folder.join(name);
    // an old result must not stand in for a failed run
    for old in ["part.msh", "part.dat"] {
        write(&file(old), "")?;
    }
    write(&file("part.geo"), body.geo(&lines, grain)?)?;
    let gmsh = "gmsh -3 -order 2 -format msh22 -v 2 part.geo -o part.msh";
    bench.run(&gmsh.split(' ').collect::<Vec<_>>())?;
    let mesh = Mesh::read(&read(&file("part.msh"))?)?;
    if (mesh.volume() / body.volume() - 1.0).abs() > 1e-4 {
        let (own, part) = (short(mesh.volume()), short(body.volume()));
        return Err(Trouble::Contradiction(format!(
            "the mesh has {own} mm3, and the part {part}"
        )));
    }
    Ok(mesh)
}

/// The same mesh, if CalculiX can solve it in the memory that it gets. Otherwise it would be killed without a word after
/// a minute or two
fn must_fit(mesh: Mesh, bench: &Bench) -> Result<Mesh, Trouble> {
    let (points, most) = (mesh.points.len(), bench.most_points());
    if points > most {
        return Err(Trouble::TooLarge { points, most });
    }
    Ok(mesh)
}

/// Lets CalculiX solve a filled body
fn bear(body: &Facets, case: &Case, mesh: Mesh, bench: &Bench) -> Result<Run, Trouble> {
    let lines = body.lines(case.holds.len())?;
    let file = |name: &str| bench.folder.join(name);
    let skin = Skin::of(&mesh, case.inside);
    let mut contact = Contact::new(mesh.leaning(case));
    let solved = loop {
        let deck = mesh.deck(case, &skin, &contact.touching)?;
        write(&file("part.inp"), &deck.text)?;
        bench.run(&["ccx", "part"])?;
        let solved = Solved::read(&read(&file("part.dat"))?, &mesh, &deck, case, &skin)?;
        if !contact.change(&solved, case)? {
            break solved;
        }
    };
    let sharp = lines.ends.iter().zip(&lines.sharp).zip(&lines.inner);
    let sharp: Vec<Sharp> = sharp
        .filter(|((_, is_sharp), _)| **is_sharp)
        .map(|(((a, b), _), is_inner)| Sharp {
            from: body.points[*a],
            to: body.points[*b],
            is_inner: *is_inner,
        })
        .collect();
    let field = solved.field(&mesh);
    let found = field.found(&mesh, case, &skin, &sharp);
    Ok(Run {
        mesh,
        field,
        found,
        sharp,
    })
}

impl Run {
    /// The strain at a place inside of the body, between the corners of the piece around it
    pub fn strain_at(&self, place: Point) -> Result<Tensor, Trouble> {
        for (i, ten) in self.mesh.bricks.iter().enumerate() {
            let [a, b, c, d] = self.mesh.corners(i);
            let (u, v, w, to) = (b - a, c - a, d - a, place - a);
            let all = u.cross(v).dot(w);
            let shares = [
                to.cross(v).dot(w) / all,
                u.cross(to).dot(w) / all,
                u.cross(v).dot(to) / all,
            ];
            let first = 1.0 - shares.iter().sum::<f64>();
            if first < -1e-6 || shares.iter().any(|s| *s < -1e-6) {
                continue;
            }
            let own = |k: usize| self.field.strain[ten[k]];
            let start = own(0).times(first);
            return Ok((0..3).fold(start, |sum, k| sum.plus(own(k + 1), shares[k])));
        }
        Err(Trouble::Contradiction(format!(
            "no piece of the mesh lies at {}",
            of_point(place)
        )))
    }
    /// The number of the point that is nearest to a place
    pub fn near(&self, place: Point) -> usize {
        let far = |a: &usize| (self.mesh.points[*a] - place).len();
        (0..self.mesh.points.len())
            .min_by(|a, b| far(a).total_cmp(&far(b)))
            .unwrap_or_default()
    }
    /// How the nearest point moves
    pub fn moved_at(&self, place: Point) -> Point {
        self.field.moved[self.near(place)]
    }

    /// Fails when a load moves two walls of a part through each other. CalculiX gets no contact, so it would let them
    /// pass, and the answer would be about a part that cannot exist. `times` is how much the loads of this run are
    /// multiplied for the answer
    fn must_stay_apart(&self, s: &Surface, times: f64) -> Result<(), Trouble> {
        let most = 2.0 * self.found.farthest * times;
        for t in 0..s.corners.len() {
            let (n, middle) = (s.normal(t), s.middle(t));
            if n.len().is_nan() || n.len() <= 0.0 {
                continue;
            }
            for corner in s.places(t) {
                // just inside of a corner, so that the edge itself does not count as a wall
                let from = corner * 0.98 + middle * 0.02;
                let Some((far, at)) = next_wall(s, from, n, most) else {
                    continue;
                };
                let closer = (self.moved_at(from) - self.moved_at(at)).dot(n) * times;
                if closer > far {
                    let why = format!(
                        "the load closes a gap of {} mm at {} and moves its walls {} mm toward each other. This knows \
                         nothing about walls that touch",
                        short(far),
                        of_point(from),
                        short(closer)
                    );
                    return Err(Trouble::Unreadable(why));
                }
            }
        }
        Ok(())
    }
}

/// The first wall that a line meets outside of the part, and how far away
fn next_wall(s: &Surface, from: Point, way: Point, most: f64) -> Option<(f64, Point)> {
    // a wall that looks the same way is the wall itself or lies behind another
    let faces = (0..s.corners.len()).filter(|t| s.around(*t).dot(way) < -1e-12);
    let hits = faces
        .filter_map(|t| s.hit(t, from, way))
        .filter(|far| *far > 1e-6 && *far < most);
    hits.min_by(f64::total_cmp)
        .map(|far| (far, from + way * far))
}

/// A change between two meshes that counts as standing still
const STILL_WAY: f64 = 0.005;
const STILL_STRAIN: f64 = 0.02;

/// Solves a case until the way and the strain stand still. `most` is the largest mesh, in points. One that
/// does not fit into the memory is not begun
pub fn refine(
    s: &Surface,
    case: &Case,
    digest: String,
    bench: &Bench,
    most: usize,
) -> Result<Expected, Trouble> {
    let patches = case.patches();
    let body = s.scored(&patches).facets(&patches)?;
    let wall = s.thinnest();
    let first = first_grain(s, case);
    let one = |grain: Grain| -> Result<Found, Trouble> {
        let mesh = must_fit(fill(&body, case, grain, bench)?, bench)?;
        let run = bear(&body, case, mesh, bench)?;
        run.mesh.must_be(s)?;
        let times = match case.question {
            Question::Carries => 1.0,
            Question::Opens(by) => by / run.found.way,
        };
        run.must_stay_apart(s, times)?;
        let fits = run.field.fits(&run.mesh, case, wall);
        let found = Found { fits, ..run.found };
        let listed = |pick: fn(&crate::field::Peak) -> f64| {
            found
                .peaks
                .iter()
                .map(|peak| short(pick(peak)))
                .collect::<Vec<_>>()
                .join(" ")
        };
        eprintln!(
            "  {} and {} mm: {} points, way {}, along {}, across {}",
            short(grain.coarse),
            short(grain.fine),
            found.points,
            short(found.way),
            listed(|peak| peak.strain.along),
            listed(|peak| peak.strain.across)
        );
        Ok(found)
    };
    let (mut grain, run) = first_that_fits(first, &one)?;
    let first = grain;
    let mut runs = vec![run];
    loop {
        let points = runs[runs.len() - 1].points;
        let is_still = matches!(&runs[..], [_, .., before, now] if is_still(now, before));
        // the next mesh has about 2.5 times as many points
        if is_still || points * 5 / 2 > most {
            break;
        }
        grain = grain.times(0.7);
        match one(grain) {
            Err(Trouble::TooLarge { .. }) => break,
            run => runs.push(run?),
        }
    }
    // long sharp lines make even the first mesh large. Coarser ones then show how much the answer still changes
    let mut grain = first;
    while runs.len() < 3 {
        grain = grain.times(1.0 / 0.7);
        runs.insert(0, one(grain)?);
    }
    Expected::from_runs(&runs, case, digest)
}

/// A piece as large as the wall is thick, and at first no more than about 12,000 points
fn first_grain(s: &Surface, case: &Case) -> Grain {
    let mut coarse = s.thinnest().max((s.volume() / 1000.0).cbrt());
    // the border between skin and core needs pieces smaller than the skin. With larger ones a beam came out 27 % too weak
    if let Inside::Core { skin, .. } = case.inside {
        coarse = coarse.min(0.85 * skin);
    }
    Grain {
        coarse,
        fine: coarse.min(0.35),
    }
}

/// Whether a part has an inner edge, beside which the layers may be pulled apart
pub fn has_inner_edges(s: &Surface, case: &Case) -> Result<bool, Trouble> {
    let patches = case.patches();
    let body = s.scored(&patches).facets(&patches)?;
    let lines = body.lines(case.holds.len())?;
    Ok(lines.inner.iter().any(|yes| *yes))
}

/// The first of coarser and coarser meshes that CalculiX can solve in its memory
fn first_that_fits<T>(
    first: Grain,
    one: &impl Fn(Grain) -> Result<T, Trouble>,
) -> Result<(Grain, T), Trouble> {
    let mut grain = first;
    // four steps make the pieces four times as long. A coarser mesh would say nothing about a part
    for _ in 0..4 {
        match one(grain) {
            Err(Trouble::TooLarge { .. }) => grain = grain.times(1.0 / 0.7),
            run => return Ok((grain, run?)),
        }
    }
    Ok((grain, one(grain)?))
}

/// Looks beside the inner edges of a part whose other answers are known, with two meshes of a middle size
pub fn beside_inner(s: &Surface, case: &Case, bench: &Bench) -> Result<Sure, Trouble> {
    let patches = case.patches();
    let body = s.scored(&patches).facets(&patches)?;
    let one = |grain: Grain| -> Result<(Found, f64), Trouble> {
        let mesh = must_fit(fill(&body, case, grain, bench)?, bench)?;
        let run = bear(&body, case, mesh, bench)?;
        run.mesh.must_be(s)?;
        let times = match case.question {
            Question::Carries => 1.0,
            Question::Opens(by) => by / run.found.way,
        };
        Ok((run.found, times))
    };
    let (grain, run) = first_that_fits(first_grain(s, case), &one)?;
    // where a finer mesh does not fit, a coarser one shows how much the answer still changes
    let ((before, earlier), (now, times)) = match one(grain.times(0.7)) {
        Err(Trouble::TooLarge { .. }) => (one(grain.times(1.0 / 0.7))?, run),
        finer => (run, finer?),
    };
    let out = Expected::beside_inner(&now, &before, (times, earlier));
    out.ok_or_else(|| Trouble::Contradiction("no point of a mesh lies beside an inner edge".into()))
}

/// Whether nothing that matters changed since the mesh before
fn is_still(now: &Found, before: &Found) -> bool {
    let numbers =
        |peak: &crate::field::Peak| [peak.strain.along, peak.strain.across, peak.stress.slide];
    let largest = numbers(&now.peaks[1]).into_iter().fold(0.0, f64::max);
    // right at a sharp line it never stands still, so the first distance does not count
    let is_same = (1..AWAY.len())
        .filter(|k| now.peaks[*k].points > 0)
        .all(|k| {
            let both = numbers(&now.peaks[k])
                .into_iter()
                .zip(numbers(&before.peaks[k]));
            // a small number beside a large one does not have to be as good
            both.into_iter()
                .all(|(a, b)| (a - b).abs() <= STILL_STRAIN * a.max(0.2 * largest))
        });
    is_same && (now.way - before.way).abs() < STILL_WAY * now.way.abs()
}
