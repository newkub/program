//! Key handling for the tools TUI.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::app::{Mode, ToolsApp};

/// Package-manager display order for the sidebar.
pub(crate) const PMS: &[&str] = &[
    "cargo", "npm", "bun", "scoop", "winget", "mise", "brew", "pipx", "custom",
];

impl ToolsApp {
    /// Route a key event to the active mode.
    pub fn handle_key(&mut self, key: KeyEvent) {
        match self.mode {
            Mode::Normal => self.normal_key(key),
            Mode::Filter => self.filter_key(key),
        }
    }

    /// Normal-mode keys — j/k move · v version · u update · x run ·
    /// h help · p pin · U usage · R rescan · / filter · q quit.
    fn normal_key(&mut self, key: KeyEvent) {
        let len = self.rows().len();
        match key.code {
            KeyCode::Char('q') | KeyCode::Esc => self.should_quit = true,
            KeyCode::Char('j') | KeyCode::Down => {
                if self.focus_detail {
                    self.detail_scroll = self.detail_scroll.saturating_add(1);
                } else if self.sel + 1 >= len && len > 0 {
                    self.focus_detail = true;
                } else {
                    self.sel = (self.sel + 1).min(len.saturating_sub(1));
                }
            }
            KeyCode::Char('k') | KeyCode::Up => {
                if self.focus_detail {
                    if self.detail_scroll == 0 {
                        self.focus_detail = false;
                    } else {
                        self.detail_scroll -= 1;
                    }
                } else {
                    self.sel = self.sel.saturating_sub(1);
                }
            }
            KeyCode::Char('g') => {
                self.sel = 0;
                self.detail_scroll = 0;
            }
            KeyCode::Char('G') => {
                self.sel = len.saturating_sub(1);
            }
            KeyCode::PageDown => self.detail_scroll = self.detail_scroll.saturating_add(10),
            KeyCode::PageUp => self.detail_scroll = self.detail_scroll.saturating_sub(10),
            KeyCode::Left | KeyCode::Tab => self.focus_detail = false,
            KeyCode::Right => self.focus_detail = true,
            KeyCode::Char('/') => {
                self.mode = Mode::Filter;
                self.input.clear();
            }
            KeyCode::Char('U') => {
                self.usage_mode = !self.usage_mode;
                self.cmd_sel = 0;
            }
            KeyCode::Char('h') => self.help_selected(),
            KeyCode::Char('x') => self.run_selected(),
            KeyCode::Char('v') => self.check_selected(),
            KeyCode::Char('u') => self.update_selected(),
            KeyCode::Char('p') => self.pin_selected(),
            KeyCode::Char('R') => {
                self.spawn_scan();
                self.status("rescanning…");
            }
            _ => {}
        }
    }

    /// `/` filter text input.
    fn filter_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => {
                self.mode = Mode::Normal;
                self.filter.clear();
                self.input.clear();
                self.sel = 0;
            }
            KeyCode::Enter => {
                self.mode = Mode::Normal;
                self.filter = self.input.clone();
                self.input.clear();
                self.sel = 0;
            }
            KeyCode::Backspace => {
                self.input.pop();
                self.filter = self.input.clone();
                self.sel = 0;
            }
            KeyCode::Char(c)
                if !key
                    .modifiers
                    .contains(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
            {
                self.input.push(c);
                self.filter = self.input.clone();
                self.sel = 0;
            }
            _ => {}
        }
    }

    /// `h` — fetch `<cmd> --help` on a background thread (cached).
    fn help_selected(&mut self) {
        let Some(t) = self.selected() else { return };
        let Some(cmd) = t.commands.first() else { return };
        let key = t.name.clone();
        if self.help_cache.contains_key(&key) || self.help_rx.is_some() {
            return;
        }
        let full = format!("{cmd} --help");
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            #[cfg(windows)]
            let out = std::process::Command::new("cmd").args(["/C", &full]).output();
            #[cfg(not(windows))]
            let out = std::process::Command::new("sh").args(["-c", &full]).output();
            let text = out
                .map(|o| {
                    let s = String::from_utf8_lossy(&o.stdout).to_string();
                    s.chars().take(8192).collect()
                })
                .unwrap_or_else(|e| format!("help failed: {e}"));
            let _ = tx.send((key, text));
        });
        self.help_rx = Some(rx);
        self.status(format!("fetching help for {}…", t.name));
    }

    /// `x` — run the tool's first command detached (records usage).
    fn run_selected(&mut self) {
        let Some(t) = self.selected() else { return };
        let Some(idx) = self.uc.resolve(&t.name) else { return };
        match self.uc.run(idx) {
            Ok(()) => self.status(format!("launched {}", t.name)),
            Err(e) => self.status(e.to_string()),
        }
    }

    /// `v` — probe `<cmd> --version` (records usage).
    fn check_selected(&mut self) {
        let Some(t) = self.selected() else { return };
        let Some(idx) = self.uc.resolve(&t.name) else { return };
        self.uc.check_version(idx);
        let ver = self
            .uc
            .list()
            .get(idx)
            .map(|t| t.version.clone())
            .unwrap_or_default();
        self.status(format!("{}: {ver}", t.name));
    }

    /// `u` — run the tool's update command (records usage).
    fn update_selected(&mut self) {
        let Some(t) = self.selected() else { return };
        let Some(idx) = self.uc.resolve(&t.name) else { return };
        self.status(format!("updating {}…", t.name));
        match self.uc.update(idx) {
            Ok(out) => {
                let tail = out
                    .lines()
                    .rev()
                    .find(|l| !l.trim().is_empty())
                    .unwrap_or("updated")
                    .to_string();
                self.status(format!("updated {}: {tail}", t.name));
                self.spawn_scan(); // versions/locations may have changed
            }
            Err(e) => self.status(e.to_string()),
        }
    }

    /// `p` — pin/unpin the selected tool.
    fn pin_selected(&mut self) {
        let Some(t) = self.selected() else { return };
        let pinned = self.pinned(&t.name);
        self.uc.pin(&t.name, !pinned);
        self.refresh();
        self.status(format!("{} {}", if pinned { "unpinned" } else { "pinned" }, t.name));
    }

    /// Mouse wheel — scroll the detail pane when enabled.
    pub fn handle_mouse(&mut self, mouse: crossterm::event::MouseEvent) {
        use crossterm::event::MouseEventKind;
        if !self.mouse || self.mode != Mode::Normal {
            return;
        }
        match mouse.kind {
            MouseEventKind::ScrollDown => self.detail_scroll = self.detail_scroll.saturating_add(3),
            MouseEventKind::ScrollUp => self.detail_scroll = self.detail_scroll.saturating_sub(3),
            _ => {}
        }
    }
}
