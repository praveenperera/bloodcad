//! Surfaces that are too thin to stay

use crate::ids::{Table, Triangle};
use crate::solid::{Shell, Shells, Solid};
use crate::tolerance::SPECK;

impl Solid {
    /// Loose crumbs and needles inside of the material, and such hollows in the open
    ///
    /// Cleaning moves points by up to a speck, so a surface can pass over a crumb beside it. The
    /// crumb then touches nothing, and no search for crossings finds it. Only surfaces that are new
    /// all over and thinner than ten specks count, as a larger one on the wrong side is no crumb
    /// but a fault. A finer cleaning leaves larger crumbs, so the limit is always that of the first
    pub(super) fn lost_crumbs(
        &self,
        shells: &Shells,
        changed: &Table<Triangle, bool>,
    ) -> Vec<Shell> {
        if shells.count == 1 {
            return Vec::new();
        }
        let mut is_crumb = self.thin_shells(shells, 10.0 * SPECK);
        if !is_crumb.iter().any(|&is| is) {
            return Vec::new();
        }
        for (&shell, &is_new) in shells.of.iter().zip(changed) {
            is_crumb[shell] &= is_new;
        }
        if !is_crumb.iter().any(|&is| is) {
            return Vec::new();
        }
        let all = self.shell_boxes(shells);
        is_crumb
            .numbered()
            .filter(|&(i, &is)| is && !self.is_right_way(&all, i))
            .map(|(i, _)| i)
            .collect()
    }

    /// Which surfaces are thinner than a speck all over. A sheet has two sides, so its volume is
    /// half its area times that
    pub(in crate::boolean) fn thin_shells(
        &self,
        shells: &Shells,
        speck: f64,
    ) -> Table<Shell, bool> {
        let blank = || Table::<Shell, f64>::filled(shells.count, 0.0);
        let (mut volume, mut area, mut triangles) = (blank(), blank(), blank());
        let o = self.near();
        for (t, &shell) in shells.of.numbered() {
            let n = self.normal(t);
            volume[shell] += (self.corner(t.side(0)) - o).dot(n) / 6.0;
            area[shell] += n.len() / 2.0;
            triangles[shell] += 1.0;
        }
        // a needle has next to no area, but is no thicker than a speck either. So the sides count
        // too, but few surfaces are so thin that their true length can matter
        let longest = self.bounds().size().len();
        let thin: Table<Shell, bool> = volume
            .ids()
            .map(|i| {
                volume[i].abs() <= 0.505 * speck * (area[i] + 3.0 * speck * longest * triangles[i])
            })
            .collect();
        if !thin.iter().any(|&is| is) {
            return thin;
        }
        for (t, &shell) in shells.of.numbered() {
            if thin[shell] {
                for h in t.sides() {
                    area[shell] += speck * (self.corner(h.after()) - self.corner(h)).len();
                }
            }
        }
        thin.numbered()
            .map(|(i, &is)| is && volume[i].abs() <= 0.5 * speck * area[i])
            .collect()
    }
}
