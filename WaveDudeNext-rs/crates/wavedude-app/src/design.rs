//! The design view's state and editing operations. Drawing and the pointer are in `ui::design`.

use wavedude_core::circuit::{builtin_blocks, Component};
use wavedude_core::model::project::copy_name;
use wavedude_core::model::*;

use crate::app::WaveApp;
use crate::props::Sel;

/// Something that can be picked on the design canvas.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Pick {
    Source(usize),
    Part(usize),
    Probe(usize),
    Instance(usize),
    Wire(usize),
}

impl Pick {
    pub fn sel(self) -> Sel {
        match self {
            Pick::Source(i) => Sel::Source(i),
            Pick::Part(i) => Sel::Part(i),
            Pick::Probe(i) => Sel::Probe(i),
            Pick::Instance(i) => Sel::Instance(i),
            Pick::Wire(i) => Sel::Wire(i),
        }
    }
    pub fn from_sel(s: Sel) -> Option<Pick> {
        match s {
            Sel::Source(i) => Some(Pick::Source(i)),
            Sel::Part(i) => Some(Pick::Part(i)),
            Sel::Probe(i) => Some(Pick::Probe(i)),
            Sel::Instance(i) => Some(Pick::Instance(i)),
            Sel::Wire(i) => Some(Pick::Wire(i)),
            _ => None,
        }
    }
}

/// What the pointer is doing on the canvas.
#[derive(Clone, Debug, Default)]
pub enum Gesture {
    #[default]
    None,
    /// Moving the selection; holds the cells moved so far and where the drag began.
    Move { from: (f64, f64), done: (i32, i32), saved: bool },
    /// Drawing a wire from a port.
    Wire { from: String },
    Marquee { from: (f64, f64) },
    /// Dragging a handle of the one selected item.
    Handle { what: HandleKind, saved: bool },
}

/// A handle on the selected item that reshapes it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HandleKind {
    /// A vertex of a part's shape: part, role, index.
    Vertex(usize, crate::vertices::Role, usize),
    /// The far end of a line probe.
    ProbeB(usize),
}

pub struct Design {
    pub on: bool,
    /// Draw the grid of the simulation.
    pub cells: bool,
    pub names: bool,
    /// Move in steps of ten cells.
    pub snap: bool,
    pub picks: Vec<Pick>,
    pub gesture: Gesture,
    /// The fibre node the context menu was opened on: part and node index.
    pub menu_node: Option<(usize, usize)>,
    /// Magnification over the fitted canvas, and the offset in screen points.
    pub zoom: f32,
    pub pan: eframe::egui::Vec2,
}

impl Default for Design {
    fn default() -> Self {
        Design { on: false, cells: false, names: true, snap: true, picks: Vec::new(), gesture: Gesture::None, menu_node: None, zoom: 1.0, pan: eframe::egui::Vec2::ZERO }
    }
}

/// A block being edited: what to return to.
pub struct Editing {
    pub parent: Project,
    pub block: String,
    pub centre: (i32, i32),
    pub undo: Vec<String>,
    pub redo: Vec<String>,
}

impl WaveApp {
    pub fn set_design(&mut self, on: bool) {
        if self.design.on == on {
            return;
        }
        self.design.on = on;
        self.design.gesture = Gesture::None;
        if on {
            // nothing is simulated while designing
            self.stop_work();
            self.design.picks = Pick::from_sel(self.sel).into_iter().collect();
        } else {
            self.rebuild();
        }
    }

    pub fn design_select(&mut self, pick: Option<Pick>, add: bool) {
        match pick {
            None => {
                if !add {
                    self.design.picks.clear();
                    self.sel = Sel::Project;
                }
            }
            Some(p) => {
                if add {
                    match self.design.picks.iter().position(|&x| x == p) {
                        Some(i) => {
                            self.design.picks.remove(i);
                        }
                        None => self.design.picks.push(p),
                    }
                } else if !self.design.picks.contains(&p) {
                    self.design.picks = vec![p];
                }
                self.sel = if self.design.picks.contains(&p) { p.sel() } else { self.design.picks.last().map_or(Sel::Project, |p| p.sel()) };
            }
        }
        self.form_version += 1;
    }

    /// Keeps the picks within the lists (after undo or a removal from the tree).
    pub fn prune_picks(&mut self) {
        let p = &self.project;
        self.design.picks.retain(|k| match *k {
            Pick::Source(i) => i < p.sources.len(),
            Pick::Part(i) => i < p.parts.len(),
            Pick::Probe(i) => i < p.probes.len(),
            Pick::Instance(i) => i < p.instances.len(),
            Pick::Wire(i) => i < p.wires.len(),
        });
    }

    fn changed(&mut self) {
        self.dirty = true;
        self.form_version += 1;
        self.rebuild();
    }

    /// Moves the picked items; wires follow their ports.
    pub fn design_shift(&mut self, dx: i32, dy: i32) {
        if dx == 0 && dy == 0 {
            return;
        }
        let p = &mut self.project;
        for &k in &self.design.picks {
            match k {
                Pick::Instance(i) => {
                    if let Some(n) = p.instances.get_mut(i) {
                        (n.x, n.y) = ((n.x + dx).max(0), (n.y + dy).max(0));
                    }
                }
                Pick::Source(i) => {
                    p.shift_items(&[ItemRef::Source(i)], dx, dy);
                }
                Pick::Part(i) => {
                    p.shift_items(&[ItemRef::Part(i)], dx, dy);
                }
                Pick::Probe(i) => {
                    p.shift_items(&[ItemRef::Probe(i)], dx, dy);
                }
                Pick::Wire(_) => {}
            }
        }
        self.dirty = true;
        self.form_version += 1;
    }

    pub fn design_nudge(&mut self, dx: i32, dy: i32) {
        if self.design.picks.is_empty() {
            return;
        }
        self.snapshot();
        self.design_shift(dx, dy);
        self.changed();
    }

    /// Turns each picked item a quarter turn about its own position, or mirrors it top to bottom.
    pub fn design_turn(&mut self, flip: bool) {
        if self.design.picks.is_empty() {
            return;
        }
        self.snapshot();
        for &k in &self.design.picks {
            match k {
                Pick::Instance(i) => {
                    if let Some(n) = self.project.instances.get_mut(i) {
                        if flip {
                            n.flip = !n.flip;
                            n.angle = wavedude_core::model::part::normalize_angle(-n.angle);
                        } else {
                            n.angle = wavedude_core::model::part::normalize_angle(n.angle + 90.0);
                        }
                    }
                }
                Pick::Part(i) => {
                    if let Some(p) = self.project.parts.get_mut(i) {
                        if flip {
                            p.flip_vertical();
                        } else {
                            p.rotate_90();
                        }
                    }
                }
                Pick::Source(i) => {
                    if let Some(l) = self.project.sources.get_mut(i).and_then(|s| s.laser.as_mut()) {
                        l.angle = wavedude_core::model::part::normalize_angle(if flip { -l.angle } else { l.angle + 90.0 });
                    }
                }
                _ => {}
            }
        }
        self.changed();
    }

    pub fn design_delete(&mut self) {
        if self.design.picks.is_empty() {
            return;
        }
        self.snapshot();
        let mut picks = std::mem::take(&mut self.design.picks);
        picks.sort();
        picks.dedup();
        // from the back, so that earlier indices stay right; wires last of the enum sort first here
        for &k in picks.iter().rev() {
            let p = &mut self.project;
            match k {
                Pick::Wire(i) if i < p.wires.len() => {
                    p.wires.remove(i);
                }
                Pick::Instance(i) if i < p.instances.len() => {
                    p.instances.remove(i);
                }
                Pick::Probe(i) if i < p.probes.len() => {
                    p.probes.remove(i);
                }
                Pick::Part(i) if i < p.parts.len() => {
                    p.parts.remove(i);
                }
                Pick::Source(i) if i < p.sources.len() => {
                    p.sources.remove(i);
                }
                _ => {}
            }
        }
        self.project.prune_wires();
        self.sel = Sel::Project;
        self.changed();
    }

    /// Copies the picked items 20 cells down and right. Wires between copied items are copied with them.
    pub fn design_duplicate(&mut self) {
        if self.design.picks.is_empty() {
            return;
        }
        self.snapshot();
        let mut picks = self.design.picks.clone();
        picks.sort();
        let mut new = Vec::new();
        let mut renamed: Vec<(String, String)> = Vec::new();
        for k in picks {
            let p = &mut self.project;
            match k {
                Pick::Instance(i) => {
                    let old = p.instances.get(i).map(|n| n.name.clone());
                    if let (Some(old), Some(n)) = (old, p.duplicate_instance(i)) {
                        renamed.push((old, p.instances[n].name.clone()));
                        new.push(Pick::Instance(n));
                    }
                }
                Pick::Part(i) if i < p.parts.len() => {
                    let mut c = p.parts[i].clone();
                    let old = c.name.clone();
                    c.name = copy_name(&c.name, p.parts.iter().map(|x| x.name.as_str()));
                    (c.x, c.y) = (c.x + 20, c.y + 20);
                    renamed.push((old, c.name.clone()));
                    p.parts.push(c);
                    new.push(Pick::Part(p.parts.len() - 1));
                }
                Pick::Source(i) if i < p.sources.len() => {
                    let mut c = p.sources[i].clone();
                    c.name = copy_name(&c.name, p.sources.iter().map(|x| x.name.as_str()));
                    (c.x, c.y) = (c.x + 20, c.y + 20);
                    p.sources.push(c);
                    new.push(Pick::Source(p.sources.len() - 1));
                }
                Pick::Probe(i) if i < p.probes.len() => {
                    let mut c = p.probes[i].clone();
                    c.name = copy_name(&c.name, p.probes.iter().map(|x| x.name.as_str()));
                    (c.ax, c.ay, c.bx, c.by) = (c.ax + 20, c.ay + 20, c.bx + 20, c.by + 20);
                    (c.box_x, c.box_y) = (c.box_x + 20, c.box_y + 20);
                    p.probes.push(c);
                    new.push(Pick::Probe(p.probes.len() - 1));
                }
                _ => {}
            }
        }
        let item = |end: &str| end.rsplit_once('.').map(|(i, port)| (i.to_string(), port.to_string()));
        let copies: Vec<_> = self
            .project
            .wires
            .iter()
            .filter_map(|w| {
                let (a, ap) = item(&w.from)?;
                let (b, bp) = item(&w.to)?;
                let find = |n: &str| renamed.iter().find(|r| r.0 == n).map(|r| r.1.clone());
                Some((w.clone(), format!("{}.{ap}", find(&a)?), format!("{}.{bp}", find(&b)?)))
            })
            .collect();
        for (mut w, from, to) in copies {
            (w.from, w.to) = (from, to);
            w.name = copy_name(&w.name, self.project.wires.iter().map(|x| x.name.as_str()));
            self.project.wires.push(w);
        }
        self.design.picks = new;
        self.sel = self.design.picks.first().map_or(Sel::Project, |p| p.sel());
        self.changed();
    }

    /// The blocks that can be placed: the project's own, then the built-in ones it does not have yet.
    pub fn block_names(&self) -> (Vec<String>, Vec<String>) {
        let own: Vec<String> = self.project.components.iter().map(|c| c.name.clone()).collect();
        let built = wavedude_core::circuit::builtin_names().into_iter().filter(|n| !own.contains(n)).collect();
        (own, built)
    }

    /// Puts an instance of a block at (x, y), fetching a built-in block into the project first if need be.
    pub fn place_block(&mut self, name: &str, x: i32, y: i32) {
        let before = self.project.save_string();
        if !self.project.components.iter().any(|c| c.name == name) {
            if let Some((_, text)) = self.library.iter().find(|(n, _)| n == name).cloned() {
                if let Err(e) = self.project.import_blocks(&text) {
                    self.say(format!("Could not place {name}: {e}"));
                    return;
                }
            } else {
                if !self.add_builtin(name) {
                    return;
                }
            }
        }
        let Some(i) = self.project.place(name, x, y) else {
            return;
        };
        self.push_undo(before);
        self.design.picks = vec![Pick::Instance(i)];
        self.sel = Sel::Instance(i);
        self.say(format!("Placed {}", self.project.instances[i].name));
        self.changed();
    }

    pub fn can_make_block(&self) -> bool {
        self.design.picks.iter().any(|p| !matches!(p, Pick::Wire(_)))
    }

    pub fn make_block(&mut self) {
        let items: Vec<ItemRef> = self
            .design
            .picks
            .iter()
            .filter_map(|p| match *p {
                Pick::Source(i) => Some(ItemRef::Source(i)),
                Pick::Part(i) => Some(ItemRef::Part(i)),
                Pick::Probe(i) => Some(ItemRef::Probe(i)),
                _ => None,
            })
            .collect();
        let instances: Vec<usize> = self.design.picks.iter().filter_map(|p| if let Pick::Instance(i) = p { Some(*i) } else { None }).collect();
        let before = self.project.save_string();
        let name = wavedude_core::model::project::next_name("Block", self.project.components.iter().map(|c| c.name.as_str()));
        if let Some(i) = self.project.make_block(&name, &items, &instances) {
            self.push_undo(before);
            self.design.picks = vec![Pick::Instance(i)];
            self.sel = Sel::Instance(i);
            self.say(format!("Made {name}; rename it in the tree under Blocks"));
            self.changed();
        }
    }

    pub fn unpack_selected(&mut self) {
        let Sel::Instance(i) = self.sel else { return };
        let before = self.project.save_string();
        if self.project.unpack(i) {
            self.push_undo(before);
            self.design.picks.clear();
            self.sel = Sel::Project;
            self.changed();
        }
    }

    /// The block the selection points at: of an instance, or the block itself.
    pub fn selected_block(&self) -> Option<String> {
        match self.sel {
            Sel::Instance(i) => self.project.instances.get(i).map(|n| n.component.clone()),
            Sel::Block(i) => self.project.components.get(i).map(|c| c.name.clone()),
            _ => None,
        }
    }

    /// Shows the inside of a block on the canvas until [`finish_block`](Self::finish_block).
    pub fn edit_block(&mut self, name: &str) {
        let centre = (self.project.scene.width / 2, self.project.scene.height / 2);
        let Some(canvas) = self.project.open_block(name, centre) else {
            return;
        };
        let parent = std::mem::replace(&mut self.project, canvas);
        let (undo, redo) = self.take_history();
        self.editing.push(Editing { parent, block: name.to_string(), centre, undo, redo });
        self.design.picks.clear();
        self.sel = Sel::Project;
        self.set_design(true);
        self.form_version += 1;
        self.rebuild();
        self.say(format!("Editing block {name}: every instance follows when you press Done"));
    }

    /// Writes the edited block back and returns to the circuit it was opened from.
    pub fn finish_block(&mut self) {
        let Some(e) = self.editing.pop() else { return };
        let canvas = std::mem::replace(&mut self.project, e.parent);
        let before = self.project.save_string();
        self.project.close_block(&e.block, e.centre, &canvas);
        self.put_history(e.undo, e.redo);
        if self.project.save_string() != before {
            self.push_undo(before);
        }
        self.design.picks.clear();
        self.sel = Sel::Project;
        self.changed();
    }

    pub fn export_block(&mut self, name: &str) {
        let Some(text) = self.project.export_block(name) else { return };
        if let Some(path) = rfd::FileDialog::new().add_filter("WaveDude blocks", &["wdblock"]).set_file_name(format!("{name}.wdblock")).save_file() {
            match std::fs::write(&path, text) {
                Ok(()) => self.say(format!("Saved {}", path.display())),
                Err(e) => self.say(format!("Save failed: {e}")),
            }
        }
    }

    pub fn import_block(&mut self) {
        let Some(path) = rfd::FileDialog::new().add_filter("WaveDude blocks", &["wdblock"]).pick_file() else {
            return;
        };
        let before = self.project.save_string();
        let result = std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| self.project.import_blocks(&t));
        match result {
            Ok(name) => {
                self.push_undo(before);
                self.say(format!("Imported block {name}"));
                self.form_version += 1;
            }
            Err(e) => self.say(format!("Could not import: {e}")),
        }
    }

    /// Adds a copy of a block under a new name, to be changed on its own.
    pub fn copy_block(&mut self, name: &str) {
        let Some(mut c): Option<Component> = self.project.components.iter().find(|c| c.name == name).cloned() else {
            return;
        };
        self.snapshot();
        c.name = copy_name(&c.name, self.project.components.iter().map(|c| c.name.as_str()));
        self.project.components.push(c);
        self.form_version += 1;
    }
}

impl WaveApp {
    /// Moves a handle of the selected item to `target` (canvas cells). The caller has taken the undo snapshot.
    pub fn design_handle(&mut self, what: HandleKind, target: (f64, f64)) {
        match what {
            HandleKind::Vertex(i, role, index) => {
                if let Some(p) = self.project.parts.get_mut(i) {
                    crate::vertices::drag(p, role, index, target);
                }
            }
            HandleKind::ProbeB(i) => {
                if let Some(q) = self.project.probes.get_mut(i) {
                    (q.bx, q.by) = (target.0.round() as i32, target.1.round() as i32);
                    q.normalize();
                }
            }
        }
        self.dirty = true;
        self.form_version += 1;
    }
}

impl WaveApp {
    /// The names of the saved blocks that the project does not have already.
    pub fn library_names(&self) -> Vec<String> {
        self.library.iter().map(|(n, _)| n.clone()).filter(|n| !self.project.components.iter().any(|c| &c.name == n)).collect()
    }

    /// Keeps a block in the application data folder, so that it can be placed in any project and survives restarts.
    pub fn save_to_library(&mut self, name: &str) {
        let Some(text) = self.project.export_block(name) else { return };
        match crate::store::save_block(name, &text) {
            Ok(path) => {
                self.library.retain(|(n, _)| n != name);
                self.library.push((name.to_string(), text));
                self.library.sort();
                self.say(format!("Block {name} saved to the library ({})", path.display()));
            }
            Err(e) => self.say(format!("Could not save the block: {e}")),
        }
    }

    pub fn remove_from_library(&mut self, name: &str) {
        match crate::store::remove_block(name) {
            Ok(()) => {
                self.library.retain(|(n, _)| n != name);
                self.say(format!("Block {name} removed from the library"));
            }
            Err(e) => self.say(format!("Could not remove the block: {e}")),
        }
    }
}

impl WaveApp {
    /// Adds a node after node `k` of fibre `i`, on the curve; the fibre keeps its shape.
    pub fn design_insert_node(&mut self, i: usize, k: usize) {
        self.snapshot();
        if self.project.parts.get_mut(i).is_some_and(|p| p.insert_node_after(k)) {
            self.changed();
        }
    }

    pub fn design_remove_node(&mut self, i: usize, k: usize) {
        self.snapshot();
        if self.project.parts.get_mut(i).is_some_and(|p| p.remove_node(k)) {
            self.changed();
        } else {
            self.say("A fibre keeps at least two nodes");
        }
    }
}

impl WaveApp {
    /// Adds a built-in block and the blocks its own instances stand for (a full adder holds half adders).
    fn add_builtin(&mut self, name: &str) -> bool {
        if self.project.components.iter().any(|c| c.name == name) {
            return true;
        }
        let Some(c) = builtin_blocks().into_iter().find(|c| c.name == name) else {
            return false;
        };
        let inner: Vec<String> = c.instances.iter().map(|i| i.component.clone()).collect();
        self.project.add_component(c);
        inner.iter().all(|n| self.add_builtin(n))
    }
}
