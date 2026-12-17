//! Groups: items (sources, parts, probes) that share a non-zero group id move and duplicate together.

use super::*;

/// A source, part or probe by its index in the project's lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ItemRef {
    Source(usize),
    Part(usize),
    Probe(usize),
}

impl Project {
    /// The group id of an item (0 when ungrouped or out of range).
    pub fn group_of(&self, r: ItemRef) -> i32 {
        match r {
            ItemRef::Source(i) => self.sources.get(i).map_or(0, |s| s.group),
            ItemRef::Part(i) => self.parts.get(i).map_or(0, |s| s.group),
            ItemRef::Probe(i) => self.probes.get(i).map_or(0, |s| s.group),
        }
    }

    fn set_group(&mut self, r: ItemRef, g: i32) {
        match r {
            ItemRef::Source(i) => self.sources.get_mut(i).map(|s| s.group = g),
            ItemRef::Part(i) => self.parts.get_mut(i).map(|s| s.group = g),
            ItemRef::Probe(i) => self.probes.get_mut(i).map(|s| s.group = g),
        };
    }

    /// Every item, in list order: sources, parts, probes.
    pub fn all_items(&self) -> Vec<ItemRef> {
        (0..self.sources.len()).map(ItemRef::Source).chain((0..self.parts.len()).map(ItemRef::Part)).chain((0..self.probes.len()).map(ItemRef::Probe)).collect()
    }

    /// The members of group `g` (empty for 0).
    pub fn group_members(&self, g: i32) -> Vec<ItemRef> {
        if g == 0 {
            return Vec::new();
        }
        self.all_items().into_iter().filter(|&r| self.group_of(r) == g).collect()
    }

    /// The items with every member of their groups added, without repeats.
    pub fn expand_groups(&self, items: &[ItemRef]) -> Vec<ItemRef> {
        let mut out: Vec<ItemRef> = Vec::new();
        for &r in items {
            let g = self.group_of(r);
            let add = if g == 0 { vec![r] } else { self.group_members(g) };
            for a in add {
                if !out.contains(&a) {
                    out.push(a);
                }
            }
        }
        out
    }

    fn fresh_group_id(&self) -> i32 {
        self.all_items().into_iter().map(|r| self.group_of(r)).max().unwrap_or(0) + 1
    }

    /// Puts the items (and the members of any group they belong to) into one new group. Fewer than two items change nothing.
    pub fn group_items(&mut self, items: &[ItemRef]) -> Option<i32> {
        let all = self.expand_groups(items);
        if all.len() < 2 {
            return None;
        }
        let g = self.fresh_group_id();
        for r in all {
            self.set_group(r, g);
        }
        Some(g)
    }

    /// Dissolves the groups the items belong to; returns how many items were freed.
    pub fn ungroup_items(&mut self, items: &[ItemRef]) -> usize {
        let all = self.expand_groups(items);
        let mut n = 0;
        for r in all {
            if self.group_of(r) != 0 {
                self.set_group(r, 0);
                n += 1;
            }
        }
        n
    }

    /// Smallest and largest canvas coordinate any anchor of the item uses: (min x, min y, max x, max y).
    pub fn item_bounds(&self, r: ItemRef) -> Option<(i32, i32, i32, i32)> {
        match r {
            ItemRef::Source(i) => self.sources.get(i).map(|s| (s.x, s.y, s.x, s.y)),
            ItemRef::Part(i) => self.parts.get(i).map(|s| (s.x, s.y, s.x, s.y)),
            ItemRef::Probe(i) => self.probes.get(i).map(|p| {
                let (mut x0, mut y0, mut x1, mut y1) = (p.ax, p.ay, p.ax, p.ay);
                if p.kind == ProbeKind::Line {
                    x0 = x0.min(p.bx);
                    y0 = y0.min(p.by);
                    x1 = x1.max(p.bx);
                    y1 = y1.max(p.by);
                }
                (x0, y0, x1, y1)
            }),
        }
    }

    /// The largest shift of all items that keeps each of them on the canvas: `(dx, dy)` limited.
    pub fn clamp_shift(&self, items: &[ItemRef], dx: i32, dy: i32) -> (i32, i32) {
        let (w, h) = (self.scene.width, self.scene.height);
        let (mut lo_x, mut hi_x, mut lo_y, mut hi_y) = (i32::MIN, i32::MAX, i32::MIN, i32::MAX);
        for &r in items {
            if let Some((x0, y0, x1, y1)) = self.item_bounds(r) {
                lo_x = lo_x.max(-x0);
                hi_x = hi_x.min(w - 1 - x1);
                lo_y = lo_y.max(-y0);
                hi_y = hi_y.min(h - 1 - y1);
            }
        }
        let cl = |v: i32, lo: i32, hi: i32| if lo > hi { 0 } else { v.clamp(lo, hi) };
        (cl(dx, lo_x, hi_x), cl(dy, lo_y, hi_y))
    }

    /// Moves one item by (dx, dy) (a probe takes its line and its graph box along).
    pub fn shift_item(&mut self, r: ItemRef, dx: i32, dy: i32) {
        match r {
            ItemRef::Source(i) => {
                if let Some(s) = self.sources.get_mut(i) {
                    s.x += dx;
                    s.y += dy;
                }
            }
            ItemRef::Part(i) => {
                if let Some(s) = self.parts.get_mut(i) {
                    s.x += dx;
                    s.y += dy;
                }
            }
            ItemRef::Probe(i) => {
                if let Some(p) = self.probes.get_mut(i) {
                    p.ax += dx;
                    p.ay += dy;
                    p.bx += dx;
                    p.by += dy;
                    p.box_x += dx;
                    p.box_y += dy;
                }
            }
        }
    }

    /// Moves the items by a common shift, limited so that none leaves the canvas; returns the shift applied.
    pub fn shift_items(&mut self, items: &[ItemRef], dx: i32, dy: i32) -> (i32, i32) {
        let (dx, dy) = self.clamp_shift(items, dx, dy);
        for &r in items {
            self.shift_item(r, dx, dy);
        }
        (dx, dy)
    }

    /// Duplicates the items (groups expanded) at the same place, appended to their lists under fresh names.
    /// Each group that was copied whole gets a new group of its own; returns the new items.
    pub fn duplicate_items(&mut self, items: &[ItemRef]) -> Vec<ItemRef> {
        let all = self.expand_groups(items);
        let mut next = self.fresh_group_id();
        let mut map: Vec<(i32, i32)> = Vec::new();
        let mut out = Vec::new();
        for r in all {
            let old = self.group_of(r);
            let g = if old == 0 {
                0
            } else if let Some(&(_, n)) = map.iter().find(|(o, _)| *o == old) {
                n
            } else {
                map.push((old, next));
                next += 1;
                next - 1
            };
            match r {
                ItemRef::Source(i) => {
                    let mut s = self.sources[i].clone();
                    s.name = copy_name(&s.name, self.sources.iter().map(|x| x.name.as_str()));
                    s.group = g;
                    self.sources.push(s);
                    out.push(ItemRef::Source(self.sources.len() - 1));
                }
                ItemRef::Part(i) => {
                    let mut s = self.parts[i].clone();
                    s.name = copy_name(&s.name, self.parts.iter().map(|x| x.name.as_str()));
                    s.group = g;
                    self.parts.push(s);
                    out.push(ItemRef::Part(self.parts.len() - 1));
                }
                ItemRef::Probe(i) => {
                    let mut s = self.probes[i].clone();
                    s.name = copy_name(&s.name, self.probes.iter().map(|x| x.name.as_str()));
                    s.group = g;
                    self.probes.push(s);
                    out.push(ItemRef::Probe(self.probes.len() - 1));
                }
            }
        }
        out
    }
}
