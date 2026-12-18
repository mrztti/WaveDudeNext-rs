//! What the program keeps between runs, in the user's application data folder: the settings (recently opened files, theme,
//! view options) and the library of blocks. Nothing here is part of a project.

use std::path::{Path, PathBuf};

/// The folder of the program's own files: `~/Library/Application Support/WaveDudeNext` on macOS, `%APPDATA%\WaveDudeNext`
/// on Windows, `$XDG_DATA_HOME/wavedude-next` (else `~/.local/share/wavedude-next`) elsewhere. `WAVEDUDE_DATA` overrides it.
pub fn data_dir() -> Option<PathBuf> {
    if let Some(d) = std::env::var_os("WAVEDUDE_DATA") {
        return Some(PathBuf::from(d));
    }
    let home = || std::env::var_os("HOME").map(PathBuf::from);
    if cfg!(target_os = "macos") {
        home().map(|h| h.join("Library/Application Support/WaveDudeNext"))
    } else if cfg!(windows) {
        std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("WaveDudeNext"))
    } else {
        std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).or_else(|| home().map(|h| h.join(".local/share"))).map(|d| d.join("wavedude-next"))
    }
}

fn settings_path() -> Option<PathBuf> {
    data_dir().map(|d| d.join("settings.txt"))
}

/// The folder of the saved blocks.
pub fn blocks_dir() -> Option<PathBuf> {
    data_dir().map(|d| d.join("blocks"))
}

/// The settings as `key=value` lines; a key may repeat (the recent files, newest first).
pub fn read_settings() -> Vec<(String, String)> {
    let Some(text) = settings_path().and_then(|p| std::fs::read_to_string(p).ok()) else { return Vec::new() };
    text.lines().filter_map(|l| l.split_once('=')).map(|(k, v)| (k.trim().to_string(), v.trim().to_string())).collect()
}

pub fn write_settings(text: &str) -> Result<(), String> {
    let path = settings_path().ok_or("no application data folder")?;
    write_file(&path, text.as_bytes())
}

fn write_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    // written beside and renamed, so that a crash never leaves half a file
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes).map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("{}: {e}", path.display()))
}

fn file_stem(name: &str) -> String {
    let s: String = name.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' { c } else { '_' }).collect();
    s.trim().to_string()
}

/// Every saved block file as (block name, file text), in name order. A file that cannot be read is skipped.
pub fn read_library() -> Vec<(String, String)> {
    let Some(dir) = blocks_dir() else { return Vec::new() };
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut out: Vec<(String, String)> = entries
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "wdblock"))
        .filter_map(|e| {
            let text = std::fs::read_to_string(e.path()).ok()?;
            let name = wavedude_core::model::Project::new().import_blocks(&text).ok()?;
            Some((name, text))
        })
        .collect();
    out.sort();
    out
}

pub fn save_block(name: &str, text: &str) -> Result<PathBuf, String> {
    let dir = blocks_dir().ok_or("no application data folder")?;
    let path = dir.join(format!("{}.wdblock", file_stem(name)));
    write_file(&path, text.as_bytes())?;
    Ok(path)
}

pub fn remove_block(name: &str) -> Result<(), String> {
    let dir = blocks_dir().ok_or("no application data folder")?;
    let path = dir.join(format!("{}.wdblock", file_stem(name)));
    match std::fs::remove_file(&path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

impl crate::app::WaveApp {
    /// Reads the settings and the block library; called once at the start.
    pub fn load_stored(&mut self) {
        let mut recent = Vec::new();
        for (k, v) in read_settings() {
            match (k.as_str(), v.as_str()) {
                ("recent", p) if !p.is_empty() => recent.push(PathBuf::from(p)),
                ("theme", "light") => self.view.theme = crate::theme::Theme::Light,
                ("theme", "dark") => self.view.theme = crate::theme::Theme::Dark,
                ("stacked", b) => self.view.stacked = b == "true",
                ("live", b) => self.view.live = b == "true",
                ("design_cells", b) => self.design.cells = b == "true",
                ("design_names", b) => self.design.names = b == "true",
                ("design_snap", b) => self.design.snap = b == "true",
                _ => {}
            }
        }
        recent.retain(|p| p.exists());
        recent.truncate(10);
        self.view.recent = recent;
        self.library = read_library();
        self.settings_written = self.settings_text();
    }

    fn settings_text(&self) -> String {
        let mut s = String::new();
        let v = &self.view;
        s += &format!("theme={}\n", if v.theme == crate::theme::Theme::Light { "light" } else { "dark" });
        s += &format!("stacked={}\nlive={}\n", v.stacked, v.live);
        s += &format!("design_cells={}\ndesign_names={}\ndesign_snap={}\n", self.design.cells, self.design.names, self.design.snap);
        for p in &v.recent {
            s += &format!("recent={}\n", p.display());
        }
        s
    }

    /// Writes the settings when they differ from what is on disk; cheap enough to ask every frame.
    pub fn save_stored(&mut self) {
        let text = self.settings_text();
        if text != self.settings_written {
            match write_settings(&text) {
                Ok(()) => self.settings_written = text,
                Err(e) => {
                    // say it once, not every frame
                    self.settings_written = text;
                    self.say(format!("Settings not saved: {e}"));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Settings and blocks written to the data folder come back, and a removed block is gone.
    #[test]
    fn data_folder_round_trip() {
        let dir = std::env::temp_dir().join(format!("wavedude-store-{}", std::process::id()));
        // the only test that sets this, and it sets it before reading anything
        unsafe { std::env::set_var("WAVEDUDE_DATA", &dir) };
        write_settings("theme=light\nrecent=/a/b.wdproj\nrecent=/c.wdproj\n").unwrap();
        let s = read_settings();
        assert_eq!(s.iter().filter(|(k, _)| k == "recent").count(), 2);
        assert!(s.contains(&("theme".into(), "light".into())));

        let block = wavedude_core::circuit::builtin_blocks().into_iter().find(|c| c.name == "Half adder").unwrap();
        let mut p = wavedude_core::model::Project::new();
        p.add_component(block);
        let text = p.export_block("Half adder").unwrap();
        let path = save_block("Half adder", &text).unwrap();
        assert!(path.starts_with(&dir));
        let lib = read_library();
        assert_eq!(lib.len(), 1);
        assert_eq!(lib[0].0, "Half adder");
        let mut q = wavedude_core::model::Project::new();
        q.import_blocks(&lib[0].1).unwrap();
        assert_eq!(q.components[0].parts.len(), p.components[0].parts.len());

        remove_block("Half adder").unwrap();
        assert!(read_library().is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }
}
