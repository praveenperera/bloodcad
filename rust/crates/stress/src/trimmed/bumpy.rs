//! A block with a spline as its top

use feruscad_kernel::{ShapeError, SurfaceSpline, TrimmedSurface, V3, v3};

use super::bench::{Bench, Bend};
use super::judge::{Hill, Truth};
use super::{Dice, Made};

/// The knots of a spline whose ends are its first and last controls, with random stops between
fn knots(degree: usize, pieces: usize, d: &mut Dice) -> Vec<f64> {
    let mut out = vec![0.0; degree + 1];
    for i in 1..pieces {
        let stop = i as f64 + d.between(-0.3, 0.3);
        // twice the same one lets the surface bend sharply there
        let count = if degree > 2 && d.one_in(3) { 2 } else { 1 };
        out.extend(vec![stop; count]);
    }
    out.extend(vec![pieces as f64; degree + 1]);
    out
}

/// Where the controls of a straight line from 0 to 1 lie
fn even_places(degree: usize, knots: &[f64]) -> Vec<f64> {
    let last = knots[knots.len() - 1];
    (0..knots.len() - degree - 1)
        .map(|i| knots[i + 1..=i + degree].iter().sum::<f64>() / (degree as f64 * last))
        .collect()
}

pub(super) fn bumpy(mut bench: Bench, d: &mut Dice) -> Result<Made, ShapeError> {
    let [us, vs] = [(); 2].map(|()| {
        let degree = 1 + d.row(4);
        let pieces = 1 + d.row(4);
        (degree, knots(degree, pieces, d))
    });
    let (wide, deep) = (d.between(6.0, 14.0), d.between(6.0, 14.0));
    let bump = d.between(0.02, 1.0);
    let has_level_rim = d.one_in(3);
    let (x, y) = (even_places(us.0, &us.1), even_places(vs.0, &vs.1));
    let (last, end) = (x.len() - 1, y.len() - 1);
    let rows: Vec<Vec<V3>> = (0..x.len())
        .map(|i| {
            (0..y.len())
                .map(|j| {
                    let lift = d.between(-bump, bump);
                    let is_rim = i == 0 || j == 0 || i == last || j == end;
                    let lift = if is_rim && has_level_rim { 0.0 } else { lift };
                    v3(wide * x[i], deep * y[j], 4.0 + lift)
                })
                .collect()
        })
        .collect();
    let tops = [rows[0][0], rows[last][0], rows[last][end], rows[0][end]];
    let low = tops.map(|p| bench.corner(v3(p.x, p.y, 0.0)));
    let high = tops.map(|p| bench.corner(p));
    let column = |j: usize| -> Vec<V3> { rows.iter().map(|r| r[j]).collect() };
    // the last two run against the splines, so they are stored turned around
    let rims = [
        (column(0), &us.1),
        (rows[last].clone(), &vs.1),
        (column(end), &us.1),
        (rows[0].clone(), &vs.1),
    ];
    let [mut floor, mut lid, mut ups] = [Vec::new(), Vec::new(), Vec::new()];
    for i in 0..4 {
        let next = (i + 1) % 4;
        floor.push(bench.edge([low[i], low[next]], &Bend::Line, d)?);
        ups.push(bench.edge([low[i], high[i]], &Bend::Line, d)?);
        let (controls, knots) = &rims[i];
        let bend = if has_level_rim {
            Bend::Line
        } else {
            Bend::Spline {
                controls: controls.clone(),
                weights: vec![1.0; controls.len()],
                knots: (*knots).clone(),
            }
        };
        lid.push(if i < 2 {
            bench.edge([high[i], high[next]], &bend, d)?
        } else {
            bench.edge([high[next], high[i]], &bend, d)?.turned()
        });
    }
    let outs = [
        v3(0.0, -1.0, 0.0),
        v3(1.0, 0.0, 0.0),
        v3(0.0, 1.0, 0.0),
        v3(-1.0, 0.0, 0.0),
    ];
    for i in 0..4 {
        let outline = vec![floor[i], ups[(i + 1) % 4], lid[i].turned(), ups[i].turned()];
        let through = v3(tops[i].x, tops[i].y, 0.0);
        bench.face(bench.flat(through, outs[i]), vec![outline]);
    }
    let under = floor.iter().rev().map(|u| u.turned()).collect();
    bench.face(
        bench.flat(v3(0.0, 0.0, 0.0), v3(0.0, 0.0, -1.0)),
        vec![under],
    );
    let place = |p: V3| bench.frame.point(p);
    let is_swapped = d.one_in(2);
    let spline = if is_swapped {
        let turned: Vec<Vec<V3>> = (0..=end)
            .map(|j| column(j).into_iter().map(place).collect())
            .collect();
        SurfaceSpline::new([vs.0, us.0], &turned, &vs.1, &us.1)?
    } else {
        let same: Vec<Vec<V3>> = rows
            .iter()
            .map(|r| r.iter().copied().map(place).collect())
            .collect();
        SurfaceSpline::new([us.0, vs.0], &same, &us.1, &vs.1)?
    };
    let top = TrimmedSurface::Spline {
        spline,
        outward: !is_swapped,
    };
    bench.face(top, vec![lid]);
    let truth = Truth::bumpy(Hill {
        size: [wide, deep],
        degrees: [us.0, vs.0],
        knots: [us.1, vs.1],
        heights: rows
            .iter()
            .map(|r| r.iter().map(|p| p.z).collect())
            .collect(),
    });
    Ok(Made {
        bench,
        truth,
        is_unclear: false,
    })
}
