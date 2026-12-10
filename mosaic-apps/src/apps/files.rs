//! Native Files application for MOSAIC OS.
//! Supports directory navigation, file viewing, create/rename/delete,
//! metadata display, storage info, and advanced file search.

use crate::core::notifications::{NotificationCenter, NotificationLevel};
use crate::core::services::SystemRegistry;
use crate::core::vfs::{Vfs, VfsEntry};
use crate::ui::framebuffer::{Framebuffer, Rect};
use crate::ui::theme::Palette;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilesField {
    None,
    NameInput,
    SearchInput,
}

pub struct FilesApp {
    pub cwd: String,
    pub entries: Vec<VfsEntry>,
    pub selected: Option<usize>,
    pub name_input: String,
    pub search_input: String,
    pub focused: FilesField,
    pub search_results: Option<Vec<VfsEntry>>,
    pub preview_title: Option<String>,
    pub preview_lines: Vec<String>,
    pub status: String,
}

impl FilesApp {
    pub fn new(vfs: &Vfs) -> Self {
        let mut app = Self {
            cwd: "/".to_string(),
            entries: Vec::new(),
            selected: None,
            name_input: String::new(),
            search_input: String::new(),
            focused: FilesField::None,
            search_results: None,
            preview_title: None,
            preview_lines: Vec::new(),
            status: "Ready".to_string(),
        };
        app.refresh(vfs);
        app
    }

    pub fn refresh(&mut self, vfs: &Vfs) {
        match vfs.list_dir(&self.cwd) {
            Ok(list) => {
                self.entries = list;
                if let Some(sel) = self.selected {
                    if sel >= self.entries.len() {
                        self.selected = None;
                    }
                }
            }
            Err(e) => self.status = e,
        }
    }

    fn active_list(&self) -> &[VfsEntry] {
        self.search_results.as_deref().unwrap_or(&self.entries)
    }

    pub fn go_up(&mut self, vfs: &Vfs) {
        self.search_results = None;
        if self.cwd == "/" {
            return;
        }
        if let Ok(parent) = vfs.normalize_vfs_path(&self.cwd, "..") {
            self.cwd = parent;
            self.selected = None;
            self.refresh(vfs);
        }
    }

    pub fn open_selected(&mut self, vfs: &Vfs, reg: &SystemRegistry) -> Result<Option<String>, String> {
        if !reg.is_capability_enabled("vfs.read") {
            return Err("Capability 'vfs.read' is disabled".to_string());
        }
        let Some(idx) = self.selected else {
            return Err("No item selected".to_string());
        };
        let entry = self
            .active_list()
            .get(idx)
            .cloned()
            .ok_or("Invalid selection")?;

        if entry.is_dir {
            self.cwd = entry.vfs_path;
            self.search_results = None;
            self.selected = None;
            self.refresh(vfs);
            self.status = format!("Opened directory {}", self.cwd);
            Ok(None)
        } else {
            let content = vfs.read_file(&entry.vfs_path)?;
            self.preview_title = Some(entry.vfs_path.clone());
            self.preview_lines = content.lines().take(22).map(str::to_string).collect();
            self.status = format!("Opened {}", entry.vfs_path);
            Ok(Some(entry.vfs_path))
        }
    }

    pub fn create_file(
        &mut self,
        vfs: &Vfs,
        reg: &SystemRegistry,
        notifs: &mut NotificationCenter,
        name: &str,
        content: &str,
    ) -> Result<(), String> {
        if !reg.is_capability_enabled("vfs.write") {
            return Err("Capability 'vfs.write' is disabled".to_string());
        }
        let target = vfs.normalize_vfs_path(&self.cwd, name)?;
        vfs.create_file(&target, content)?;
        self.refresh(vfs);
        self.status = format!("Created file {}", target);
        notifs.push(
            "vfs-service",
            "File Created",
            &format!("Created {}", target),
            NotificationLevel::Success,
        );
        Ok(())
    }

    pub fn create_dir(
        &mut self,
        vfs: &Vfs,
        reg: &SystemRegistry,
        notifs: &mut NotificationCenter,
        name: &str,
    ) -> Result<(), String> {
        if !reg.is_capability_enabled("vfs.write") {
            return Err("Capability 'vfs.write' is disabled".to_string());
        }
        let target = vfs.normalize_vfs_path(&self.cwd, name)?;
        vfs.create_dir(&target)?;
        self.refresh(vfs);
        self.status = format!("Created folder {}", target);
        notifs.push(
            "vfs-service",
            "Folder Created",
            &format!("Created {}", target),
            NotificationLevel::Success,
        );
        Ok(())
    }

    pub fn rename_selected(
        &mut self,
        vfs: &Vfs,
        reg: &SystemRegistry,
        notifs: &mut NotificationCenter,
        new_name: &str,
    ) -> Result<(), String> {
        if !reg.is_capability_enabled("vfs.write") {
            return Err("Capability 'vfs.write' is disabled".to_string());
        }
        let idx = self.selected.ok_or("Select an item to rename")?;
        let entry = self.active_list().get(idx).cloned().ok_or("Invalid selection")?;
        let parent = entry
            .vfs_path
            .rsplit_once('/')
            .map(|(p, _)| if p.is_empty() { "/" } else { p })
            .unwrap_or("/");
        let dest = vfs.normalize_vfs_path(parent, new_name)?;
        vfs.rename(&entry.vfs_path, &dest)?;
        self.search_results = None;
        self.refresh(vfs);
        self.status = format!("Renamed {} -> {}", entry.name, new_name);
        notifs.push(
            "vfs-service",
            "Item Renamed",
            &format!("{} -> {}", entry.vfs_path, dest),
            NotificationLevel::Info,
        );
        Ok(())
    }

    pub fn delete_selected(
        &mut self,
        vfs: &Vfs,
        reg: &SystemRegistry,
        notifs: &mut NotificationCenter,
    ) -> Result<(), String> {
        if !reg.is_capability_enabled("vfs.delete") {
            return Err("Capability 'vfs.delete' is disabled".to_string());
        }
        let idx = self.selected.ok_or("Select an item to delete")?;
        let entry = self.active_list().get(idx).cloned().ok_or("Invalid selection")?;
        vfs.delete(&entry.vfs_path)?;
        self.selected = None;
        self.search_results = None;
        self.refresh(vfs);
        self.status = format!("Deleted {}", entry.vfs_path);
        notifs.push(
            "vfs-service",
            "Item Deleted",
            &format!("Deleted {}", entry.vfs_path),
            NotificationLevel::Warning,
        );
        Ok(())
    }

    pub fn run_search(&mut self, vfs: &Vfs) {
        if self.search_input.trim().is_empty() {
            self.search_results = None;
            self.status = "Cleared search".to_string();
        } else {
            let found = vfs.search(&self.search_input);
            self.status = format!("Search '{}': {} match(es)", self.search_input.trim(), found.len());
            self.search_results = Some(found);
            self.selected = None;
        }
    }

    pub fn handle_char(&mut self, ch: char) {
        if ch.is_control() {
            return;
        }
        match self.focused {
            FilesField::NameInput => {
                if self.name_input.len() < 48 {
                    self.name_input.push(ch);
                }
            }
            FilesField::SearchInput => {
                if self.search_input.len() < 48 {
                    self.search_input.push(ch);
                }
            }
            FilesField::None => {}
        }
    }

    pub fn handle_backspace(&mut self) {
        match self.focused {
            FilesField::NameInput => {
                self.name_input.pop();
            }
            FilesField::SearchInput => {
                self.search_input.pop();
            }
            FilesField::None => {}
        }
    }

    pub fn handle_click(
        &mut self,
        x: i32,
        y: i32,
        area: Rect,
        vfs: &Vfs,
        reg: &SystemRegistry,
        notifs: &mut NotificationCenter,
    ) {
        let layout = files_layout(area);
        if layout.up_btn.contains(x, y) {
            self.focused = FilesField::None;
            self.go_up(vfs);
            return;
        }
        if layout.open_btn.contains(x, y) {
            self.focused = FilesField::None;
            if let Err(e) = self.open_selected(vfs, reg) {
                self.status = e;
            }
            return;
        }
        if layout.search_input.contains(x, y) {
            self.focused = FilesField::SearchInput;
            return;
        }
        if layout.search_btn.contains(x, y) {
            self.focused = FilesField::None;
            self.run_search(vfs);
            return;
        }
        if layout.name_input.contains(x, y) {
            self.focused = FilesField::NameInput;
            return;
        }
        if layout.new_file_btn.contains(x, y) {
            self.focused = FilesField::None;
            let name = if self.name_input.trim().is_empty() {
                "untitled.txt".to_string()
            } else {
                self.name_input.trim().to_string()
            };
            if let Err(e) = self.create_file(vfs, reg, notifs, &name, "Created in MOSAIC Files\n") {
                self.status = e;
            } else {
                self.name_input.clear();
            }
            return;
        }
        if layout.new_dir_btn.contains(x, y) {
            self.focused = FilesField::None;
            let name = if self.name_input.trim().is_empty() {
                "new_folder".to_string()
            } else {
                self.name_input.trim().to_string()
            };
            if let Err(e) = self.create_dir(vfs, reg, notifs, &name) {
                self.status = e;
            } else {
                self.name_input.clear();
            }
            return;
        }
        if layout.rename_btn.contains(x, y) {
            self.focused = FilesField::None;
            let name = self.name_input.trim().to_string();
            if name.is_empty() {
                self.status = "Enter new name in Name box first".to_string();
            } else if let Err(e) = self.rename_selected(vfs, reg, notifs, &name) {
                self.status = e;
            } else {
                self.name_input.clear();
            }
            return;
        }
        if layout.delete_btn.contains(x, y) {
            self.focused = FilesField::None;
            if let Err(e) = self.delete_selected(vfs, reg, notifs) {
                self.status = e;
            }
            return;
        }

        self.focused = FilesField::None;
        if layout.list_rect.contains(x, y) {
            let row = ((y - layout.list_rect.y - 6) / 24).max(0) as usize;
            if row < self.active_list().len() {
                if self.selected == Some(row) {
                    if let Err(e) = self.open_selected(vfs, reg) {
                        self.status = e;
                    }
                } else {
                    self.selected = Some(row);
                }
            }
        }
    }

    pub fn render(&self, fb: &mut Framebuffer, area: Rect, pal: &Palette, vfs: &Vfs) {
        let l = files_layout(area);
        fb.fill_rect(area, pal.bg);

        // Top navigation & search bar
        fb.draw_button(l.up_btn, "Up", pal, false);
        fb.draw_button(l.open_btn, "Open", pal, false);
        fb.draw_text(l.path_x, area.y + 14, &format!("Path: {}", self.cwd), pal.text, 14, true);
        fb.draw_input(
            l.search_input,
            &self.search_input,
            "Search VFS...",
            self.focused == FilesField::SearchInput,
            pal,
        );
        fb.draw_button(l.search_btn, "Search", pal, self.search_results.is_some());

        // Action bar
        fb.draw_input(
            l.name_input,
            &self.name_input,
            "File/folder or new name...",
            self.focused == FilesField::NameInput,
            pal,
        );
        fb.draw_button(l.new_file_btn, "+File", pal, false);
        fb.draw_button(l.new_dir_btn, "+Dir", pal, false);
        fb.draw_button(l.rename_btn, "Rename", pal, false);
        fb.draw_button(l.delete_btn, "Delete", pal, false);

        // Left: directory listing
        fb.fill_rect(l.list_rect, pal.panel_bg);
        fb.stroke_rect(l.list_rect, pal.border, 1);
        for (i, entry) in self.active_list().iter().take(16).enumerate() {
            let ry = l.list_rect.y + 6 + (i as i32) * 24;
            let row_rect = Rect {
                x: l.list_rect.x + 4,
                y: ry,
                width: l.list_rect.width - 8,
                height: 22,
            };
            if self.selected == Some(i) {
                fb.fill_rect(row_rect, pal.accent);
            }
            let kind = if entry.is_dir { "[DIR]" } else { "[FIL]" };
            let label = format!("{} {} ({} B)", kind, entry.name, entry.size_bytes);
            let fg = if self.selected == Some(i) {
                pal.accent_text
            } else {
                pal.text
            };
            fb.draw_text_in(row_rect.x + 6, ry + 4, &label, fg, 13, entry.is_dir, row_rect);
        }

        // Right: Metadata, Storage Info & File Preview
        fb.fill_rect(l.info_rect, pal.panel_bg);
        fb.stroke_rect(l.info_rect, pal.border, 1);
        let mut iy = l.info_rect.y + 10;
        let ix = l.info_rect.x + 10;

        fb.draw_text_in(ix, iy, "Metadata & Storage", pal.text, 14, true, l.info_rect);
        iy += 22;
        if let Some(entry) = self.selected.and_then(|i| self.active_list().get(i)) {
            fb.draw_text_in(ix, iy, &format!("Name: {}", entry.name), pal.text, 13, false, l.info_rect);
            iy += 18;
            fb.draw_text_in(ix, iy, &format!("Path: {}", entry.vfs_path), pal.muted_text, 12, false, l.info_rect);
            iy += 18;
            fb.draw_text_in(
                ix,
                iy,
                &format!("Type: {}  Size: {} bytes", if entry.is_dir { "Directory" } else { "File" }, entry.size_bytes),
                pal.text,
                13,
                false,
                l.info_rect,
            );
            iy += 18;
            fb.draw_text_in(ix, iy, &format!("Readonly: {}", entry.readonly), pal.muted_text, 12, false, l.info_rect);
            iy += 24;
        } else {
            fb.draw_text_in(ix, iy, "Select an item to view metadata", pal.muted_text, 13, false, l.info_rect);
            iy += 24;
        }

        let stats = vfs.storage_stats();
        fb.draw_text_in(
            ix,
            iy,
            &format!("VFS: {} files, {} dirs ({} B)", stats.file_count, stats.dir_count, stats.vfs_used_bytes),
            pal.text,
            12,
            false,
            l.info_rect,
        );
        iy += 18;
        fb.draw_text_in(
            ix,
            iy,
            &format!(
                "Host Disk Free: {} GB / {} GB",
                stats.disk_free_bytes / (1024 * 1024 * 1024),
                stats.disk_total_bytes / (1024 * 1024 * 1024)
            ),
            pal.muted_text,
            12,
            false,
            l.info_rect,
        );
        iy += 26;

        if let Some(title) = &self.preview_title {
            fb.draw_text_in(ix, iy, &format!("Preview: {}", title), pal.accent, 13, true, l.info_rect);
            iy += 20;
            for line in self.preview_lines.iter().take(12) {
                if iy + 16 > l.info_rect.y + l.info_rect.height {
                    break;
                }
                fb.draw_text_in(ix, iy, line, pal.text, 12, false, l.info_rect);
                iy += 16;
            }
        }

        // Bottom status
        fb.draw_text(area.x + 12, area.y + area.height - 22, &self.status, pal.muted_text, 12, false);
    }
}

struct FilesLayout {
    up_btn: Rect,
    open_btn: Rect,
    path_x: i32,
    search_input: Rect,
    search_btn: Rect,
    name_input: Rect,
    new_file_btn: Rect,
    new_dir_btn: Rect,
    rename_btn: Rect,
    delete_btn: Rect,
    list_rect: Rect,
    info_rect: Rect,
}

fn files_layout(area: Rect) -> FilesLayout {
    let x = area.x + 10;
    let y = area.y + 8;
    let w = area.width - 20;
    let list_w = (w * 52) / 100;
    let info_x = x + list_w + 10;
    let info_w = w - list_w - 10;

    FilesLayout {
        up_btn: Rect { x, y, width: 44, height: 28 },
        open_btn: Rect { x: x + 50, y, width: 56, height: 28 },
        path_x: x + 116,
        search_input: Rect { x: area.x + area.width - 260, y, width: 174, height: 28 },
        search_btn: Rect { x: area.x + area.width - 80, y, width: 70, height: 28 },
        name_input: Rect { x, y: y + 36, width: w - 276, height: 28 },
        new_file_btn: Rect { x: area.x + area.width - 270, y: y + 36, width: 60, height: 28 },
        new_dir_btn: Rect { x: area.x + area.width - 206, y: y + 36, width: 56, height: 28 },
        rename_btn: Rect { x: area.x + area.width - 146, y: y + 36, width: 68, height: 28 },
        delete_btn: Rect { x: area.x + area.width - 74, y: y + 36, width: 64, height: 28 },
        list_rect: Rect { x, y: y + 72, width: list_w, height: area.height - 110 },
        info_rect: Rect { x: info_x, y: y + 72, width: info_w, height: area.height - 110 },
    }
}
