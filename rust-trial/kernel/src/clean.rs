//! `cad/boolean_clean.blood`

use crate::faces::{FaceNumber, Faces};
use crate::flatten::Folds;
use crate::math::V3;
use crate::solid::{Solid, after, before};
use crate::tolerance::LEVEL;

/// A mesh being edited in place. Removed triangles stay in the arrays with `gone` set
pub struct Workshop {
    pub points: Vec<V3>,
    pub corners: Vec<usize>,
    pub pair: Vec<usize>,
    pub face: Vec<FaceNumber>,
    pub gone: Vec<bool>,
    pub awake: Vec<bool>,
    pub changed: Vec<bool>,
    witness: usize,
    pub speck: f64,
    pub level: f64,
}

/// A solid after cleaning
pub struct Cleaned {
    pub solid: Solid,
    pub changed: Vec<bool>,
    pub at_rest: bool,
}

/// Smallest height and unit normal of a triangle
pub fn height_and_normal(a: V3, b: V3, c: V3) -> (f64, V3) {
    let n = b.minus(a).cross(c.minus(a));
    let longest = b.minus(a).len().max(c.minus(b).len()).max(a.minus(c).len());
    if longest == 0.0 {
        return (0.0, n);
    }
    (n.len() / longest, n.unit())
}

impl Solid {
    /// Cleans a surface where only the triangles marked in `fresh`, and what lies around them, can need it
    pub(crate) fn cleaned_near(&self, fresh: &[bool], speck: f64) -> Option<Cleaned> {
        let mut w = Workshop {
            points: self.points.clone(),
            corners: self.corners.clone(),
            pair: self.pair.clone(),
            face: self.faces.of.clone(),
            gone: vec![false; self.triangle_count()],
            awake: fresh.to_vec(),
            changed: fresh.to_vec(),
            witness: 0,
            speck,
            level: LEVEL.min(speck / 20.0),
        };
        if fresh.iter().any(|f| !f) {
            let mut known = vec![false; self.points.len()];
            for h in 0..self.corners.len() {
                if !fresh[h / 3] || known[self.corners[h]] {
                    continue;
                }
                known[self.corners[h]] = true;
                w.rouse(h);
            }
        }
        let mut is_tidy = w.tidy();
        let mut at_rest = false;
        for _ in 0..4 {
            match w.flatten() {
                Folds::None => {
                    at_rest = is_tidy;
                    break;
                }
                Folds::Kept => break,
                Folds::Filled => is_tidy = w.tidy(),
            }
        }
        w.finish(&self.faces, at_rest)
    }

    fn thin_shells(&self, shell: &[usize], count: usize, speck: f64) -> Vec<bool> {
        let mut volume = vec![0.0f64; count];
        let mut area = vec![0.0f64; count];
        let mut triangles = vec![0.0f64; count];
        let o = self.points[0];
        for t in 0..shell.len() {
            let n = self.normal(t);
            volume[shell[t]] += self.corner(3 * t).minus(o).dot(n) / 6.0;
            area[shell[t]] += n.len() / 2.0;
            triangles[shell[t]] += 1.0;
        }
        let longest = self.bounds().size().len();
        let thin: Vec<bool> = (0..count)
            .map(|i| volume[i].abs() <= 1.01 * speck * (area[i] + 3.0 * speck * longest * triangles[i]))
            .collect();
        if !thin.contains(&true) {
            return thin;
        }
        for t in 0..shell.len() {
            if !thin[shell[t]] {
                continue;
            }
            for h in 3 * t..3 * t + 3 {
                area[shell[t]] += speck * self.side_length(h);
            }
        }
        (0..count).map(|i| thin[i] && volume[i].abs() <= speck * area[i]).collect()
    }
}

impl Workshop {
    #[inline]
    pub fn mark(&mut self, h: usize) {
        if !self.changed.is_empty() {
            self.changed[h / 3] = true;
        }
    }

    pub fn rouse(&mut self, h: usize) {
        if self.awake.is_empty() {
            return;
        }
        let mut k = h;
        loop {
            self.awake[k / 3] = true;
            self.awake[self.pair[after(k)] / 3] = true;
            k = after(self.pair[k]);
            if k == h {
                break;
            }
        }
    }

    fn tidy(&mut self) -> bool {
        for _ in 0..10 {
            let mut done = false;
            for _ in 0..20 {
                if !self.repair() {
                    done = true;
                    break;
                }
            }
            if !self.has_twins() {
                return done;
            }
            let mut cut = false;
            for h in 0..self.corners.len() {
                if !self.gone[h / 3] && self.untangle(h, f64::INFINITY) {
                    cut = true;
                }
            }
            if !cut {
                break;
            }
        }
        false
    }

    fn has_twins(&self) -> bool {
        let mut seen = vec![false; self.points.len()];
        let mut from = vec![self.corners.len(); self.points.len()];
        for h in 0..self.corners.len() {
            if self.gone[h / 3] || !self.changed[h / 3] || seen[self.corners[h]] {
                continue;
            }
            seen[self.corners[h]] = true;
            let mut k = h;
            let mut around = 0;
            loop {
                let to = self.corners[after(k)];
                if from[to] == h {
                    return true;
                }
                from[to] = h;
                around += 1;
                k = after(self.pair[k]);
                if k == h {
                    break;
                }
            }
            if around <= 2 {
                return true;
            }
        }
        false
    }

    fn repair(&mut self) -> bool {
        let mut changed = false;
        let mut looks = false;
        for h in 0..self.corners.len() {
            if h.is_multiple_of(3) {
                looks = self.awake[h / 3];
                self.awake[h / 3] = false;
            }
            if !looks || self.gone[h / 3] {
                continue;
            }
            let done = if self.edge(h).len() <= self.speck {
                self.merge(h, false) || self.merge(self.pair[h], false) || self.merge(h, true)
            } else if self.is_sliver(h) {
                self.turn(h) || self.pinch(h)
            } else {
                self.unfold(h) || self.merge(h, false)
            };
            if done {
                changed = true;
            }
        }
        changed
    }

    pub fn at(&self, h: usize) -> V3 {
        self.points[self.corners[h]]
    }
    pub fn edge(&self, h: usize) -> V3 {
        self.at(after(h)).minus(self.at(h))
    }

    fn is_sliver(&self, h: usize) -> bool {
        let base = self.edge(h);
        let n = base.len();
        if self.edge(after(h)).len() > n || self.edge(before(h)).len() > n {
            return false;
        }
        base.cross(self.edge(after(h))).len() / n <= self.speck
    }

    pub fn fan(&self, h: usize) -> Vec<usize> {
        let mut sides = vec![];
        let mut k = h;
        loop {
            sides.push(k);
            k = after(self.pair[k]);
            if k == h {
                break;
            }
        }
        sides
    }

    pub fn link(&mut self, a: usize, b: usize) {
        self.pair[a] = b;
        self.pair[b] = a;
    }

    /// Moves the start of side `h` onto its end, if the surface keeps its shape and stays closed
    pub fn merge(&mut self, h: usize, speck: bool) -> bool {
        let g = self.pair[h];
        if g / 3 == h / 3 {
            return speck && self.merge(if after(h) == g { before(h) } else { after(h) }, true);
        }
        if !speck && self.is_corner_beside(h) {
            return false;
        }
        let goal = self.at(after(h));
        let fan = self.fan(h);
        let mut flips = false;
        let mut area = 0.0;
        let mut new_area = 0.0;
        for &k in &fan {
            let here = self.at(k);
            let b = self.at(after(k));
            let c = self.at(before(k));
            let (height, normal) = height_and_normal(here, b, c);
            let thin = height <= self.speck;
            if !speck && !thin && normal.dot(goal.minus(here)).abs() > self.level {
                return false;
            }
            area += b.minus(here).cross(c.minus(here)).len();
            if k / 3 == h / 3 || k / 3 == g / 3 {
                continue;
            }
            if thin {
                if speck {
                    continue;
                }
                return false;
            }
            let (new_height, new_normal) = height_and_normal(goal, b, c);
            if new_height <= self.speck {
                return false;
            }
            if new_normal.dot(normal) <= 0.0 {
                flips = true;
            }
            new_area += b.minus(goal).cross(c.minus(goal)).len();
        }
        // Blood sums these too and does not use them
        std::hint::black_box((area, new_area));
        if flips {
            return false;
        }
        if !speck {
            let mine: Vec<usize> = fan.iter().map(|&k| self.corners[after(k)]).collect();
            let mut shared = 0;
            for k in self.fan(g) {
                for &m in &mine {
                    if self.corners[after(k)] == m {
                        shared += 1;
                    }
                }
            }
            if shared != 2 || self.fan(before(h)).len() <= 3 || self.fan(before(g)).len() <= 3 {
                return false;
            }
            if !self.keeps_borders(h, &fan) {
                return false;
            }
        }
        let end = self.corners[after(h)];
        for &k in &fan {
            self.corners[k] = end;
        }
        self.gone[h / 3] = true;
        self.gone[g / 3] = true;
        let mut live = vec![];
        for k in [after(h), before(h), after(g), before(g)] {
            if !self.gone[self.pair[k] / 3] {
                live.push(self.pair[k]);
            }
        }
        let mut across = vec![];
        for &k in &live {
            let mut far = self.pair[k];
            while self.gone[far / 3] {
                let base = if far / 3 == h / 3 { h } else { g };
                far = self.pair[if far == after(base) { before(base) } else { after(base) }];
            }
            across.push(far);
        }
        for i in 0..live.len() {
            self.pair[live[i]] = across[i];
        }
        self.rouse_around(&fan);
        for &k in &live {
            self.mark(k);
            self.rouse(k);
            self.rouse(after(k));
        }
        let mut around = vec![];
        for &k in &live {
            let from = if self.corners[k] == end { k } else { after(k) };
            if around.is_empty() {
                around = self.fan(from);
            }
            if self.corners[from] == end && !around.contains(&from) {
                self.renumber(from);
            }
        }
        if speck {
            for &k in &live {
                self.untangle(k, self.speck);
            }
        }
        true
    }

    fn is_corner_beside(&mut self, h: usize) -> bool {
        let way = self.edge(h);
        let last = self.witness;
        if self.corners[last] == self.corners[h] && !self.gone[last / 3] && self.faces_away(last, way) {
            return true;
        }
        let mut k = h;
        let mut steps = 0;
        loop {
            if self.faces_away(k, way) {
                if steps > 16 {
                    self.witness = k;
                }
                return true;
            }
            steps += 1;
            k = after(self.pair[k]);
            if k == h {
                return false;
            }
        }
    }

    fn faces_away(&self, k: usize, way: V3) -> bool {
        let here = self.at(k);
        let b = self.at(after(k)).minus(here);
        let c = self.at(before(k)).minus(here);
        let n = b.cross(c);
        let square = n.dot(n);
        let off = n.dot(way);
        let longest = b.dot(b).max(c.dot(c)).max(b.minus(c).dot(b.minus(c)));
        square > 1.01 * self.speck * self.speck * longest && off * off > 1.01 * self.level * self.level * square
    }

    fn keeps_borders(&self, h: usize, fan: &[usize]) -> bool {
        let borders: Vec<usize> =
            fan.iter().copied().filter(|&k| self.face[k / 3] != self.face[self.pair[k] / 3]).collect();
        if borders.is_empty() {
            return true;
        }
        if borders.len() != 2 || !borders.contains(&h) {
            return false;
        }
        let far = self.at(after(if borders[0] == h { borders[1] } else { borders[0] }));
        let along = self.at(after(h)).minus(far);
        self.at(h).minus(far).cross(along).len() <= self.level * along.len()
    }

    fn untangle(&mut self, h: usize, longest: f64) -> bool {
        let mut work = vec![h, self.pair[h]];
        let mut changed = false;
        while let Some(start) = work.pop() {
            let t = start / 3;
            if self.gone[t] {
                continue;
            }
            let other = self.pair[start] / 3;
            if self.pair[after(start)] / 3 == other && self.pair[before(start)] / 3 == other {
                self.gone[t] = true;
                self.gone[other] = true;
                changed = true;
                continue;
            }
            let fan = self.fan(start);
            let mut twin = None;
            for i in 0..fan.len() {
                if self.edge(fan[i]).len() > longest || self.corners[after(fan[i])] == self.corners[fan[i]] {
                    continue;
                }
                for j in i + 1..fan.len() {
                    if self.corners[after(fan[i])] == self.corners[after(fan[j])] {
                        twin = Some((fan[i], fan[j]));
                    }
                }
            }
            let Some((a, b)) = twin else { continue };
            let a2 = self.pair[a];
            let b2 = self.pair[b];
            self.link(a, b2);
            self.link(b, a2);
            self.renumber(b);
            self.renumber(b2);
            changed = true;
            for k in [a, a2, b, b2] {
                work.push(k);
                self.mark(k);
                for side in [k, after(k), before(k)] {
                    self.rouse(side);
                }
            }
        }
        changed
    }

    fn renumber(&mut self, h: usize) {
        let id = self.points.len();
        self.points.push(self.at(h));
        let fan = self.fan(h);
        for &k in &fan {
            self.corners[k] = id;
        }
        self.rouse_around(&fan);
    }

    pub fn rouse_around(&mut self, fan: &[usize]) {
        if self.awake.is_empty() {
            return;
        }
        let mut first = true;
        for &k in fan {
            if self.gone[k / 3] {
                continue;
            }
            self.mark(k);
            if first {
                self.rouse(k);
            }
            first = false;
            self.rouse(after(k));
        }
    }

    fn turn(&mut self, h: usize) -> bool {
        let g = self.pair[h];
        let a = self.at(h);
        let b = self.at(after(h));
        let c = self.at(before(h));
        let d = self.at(before(g));
        let (height, normal) = height_and_normal(b, a, d);
        if height <= self.speck {
            return d.minus(c).len() < 0.9 * b.minus(a).len() && self.swap_edge(h, self.face[g / 3], self.face[g / 3]);
        }
        let across = a.minus(c).cross(b.minus(c)).len() * a.minus(d).dot(b.minus(d))
            + a.minus(c).dot(b.minus(c)) * a.minus(d).cross(b.minus(d)).len();
        if across >= 0.0 {
            return false;
        }
        if height_and_normal(a, d, c).1.dot(normal) <= 0.0 || height_and_normal(d, b, c).1.dot(normal) <= 0.0 {
            return false;
        }
        self.swap_edge(h, self.face[g / 3], self.face[g / 3])
    }

    fn pinch(&mut self, h: usize) -> bool {
        let short = if self.edge(after(h)).len() < self.edge(before(h)).len() { after(h) } else { before(h) };
        if self.edge(short).len() > 2.0 * self.speck {
            return false;
        }
        self.merge(short, true) || self.merge(self.pair[short], true)
    }

    fn unfold(&mut self, h: usize) -> bool {
        let g = self.pair[h];
        let a = self.at(h);
        let b = self.at(after(h));
        let c = self.at(before(h));
        let d = self.at(before(g));
        let n = b.minus(a).cross(c.minus(a));
        let m = a.minus(b).cross(d.minus(b));
        if n.dot(m) >= 0.0 {
            return false;
        }
        if d.minus(a).dot(n).abs() > self.level * n.len() || c.minus(a).dot(m).abs() > self.level * m.len() {
            return false;
        }
        let first = d.minus(a).cross(c.minus(a));
        let second = b.minus(d).cross(c.minus(d));
        if first.len() + second.len() >= (n.len() + m.len()) * (1.0 - 1e-9) {
            return false;
        }
        let named = [first, second].map(|up| self.face[if up.dot(n) > 0.0 { h / 3 } else { g / 3 }]);
        self.swap_edge(h, named[0], named[1])
    }

    fn swap_edge(&mut self, h: usize, first: FaceNumber, second: FaceNumber) -> bool {
        let g = self.pair[h];
        let tip = self.corners[before(h)];
        let far = self.corners[before(g)];
        if tip == far {
            return false;
        }
        for k in self.fan(before(h)) {
            if self.corners[after(k)] == far {
                return false;
            }
        }
        let bc = self.pair[after(h)];
        let ad = self.pair[after(g)];
        let h1 = after(h);
        let g1 = after(g);
        self.corners[h1] = far;
        self.corners[g1] = tip;
        self.link(h, ad);
        self.link(g, bc);
        self.link(h1, g1);
        self.face[h / 3] = first;
        self.face[g / 3] = second;
        for k in [h, g] {
            self.mark(k);
        }
        for k in [h, h1, before(h), g] {
            self.rouse(k);
        }
        true
    }

    fn finish(&self, faces: &Faces, at_rest: bool) -> Option<Cleaned> {
        let s = self.packed(faces);
        let changed: Vec<bool> = (0..self.gone.len()).filter(|&t| !self.gone[t]).map(|t| self.changed[t]).collect();
        if s.corners.is_empty() {
            return None;
        }
        let (shell, count) = s.shells();
        let thin = s.thin_shells(&shell, count, self.speck);
        if !thin.contains(&true) {
            return Some(Cleaned { solid: s, changed, at_rest });
        }
        let rest = Workshop {
            points: s.points.clone(),
            corners: s.corners.clone(),
            pair: s.pair.clone(),
            face: s.faces.of.clone(),
            gone: shell.iter().map(|&i| thin[i]).collect(),
            awake: vec![],
            changed: vec![],
            witness: 0,
            speck: self.speck,
            level: self.level,
        };
        let kept = rest.packed(faces);
        if kept.corners.is_empty() {
            return None;
        }
        let changed = (0..shell.len()).filter(|&t| !thin[shell[t]]).map(|t| changed[t]).collect();
        Some(Cleaned { solid: kept, changed, at_rest })
    }

    fn packed(&self, faces: &Faces) -> Solid {
        let named = Faces { of: self.face.clone(), ..faces.clone() };
        packed(&self.points, &self.corners, &self.pair, &named, &self.gone)
    }
}

/// A solid without the triangles that are gone. No other may lie beside one of them
pub fn packed(points: &[V3], all: &[usize], pairs: &[usize], faces: &Faces, gone: &[bool]) -> Solid {
    let mut fresh = vec![];
    let mut corners = vec![];
    for h in 0..all.len() {
        fresh.push(corners.len());
        if !gone[h / 3] {
            corners.push(all[h]);
        }
    }
    let mut pair = vec![];
    for h in 0..all.len() {
        if !gone[h / 3] {
            pair.push(fresh[pairs[h]]);
        }
    }
    let of = (0..gone.len()).filter(|&t| !gone[t]).map(|t| faces.of[t]).collect();
    Solid::from_sides(points, &corners, pair, faces.with_triangles(of))
}
