//! The tools app — owns UI state; keys/render/run live in sibling files.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::Receiver;

use ratatui_ui::Theme;

use crate::adapters::settings::Settings;
use crate::adapters::tools::ToolList;
use crate::application::settings::SettingsUseCase;
use crate::application::tools::ToolsUseCase;
use crate::domain::Tool;
use crate::shared::kernel::Result;

use super::theme::github_dark_dimmed;

/// Modal/input mode the app is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Normal navigation.
    Normal,
    /// `/` incremental filter — `input` holds the query.
    Filter,
}

/// The cli-tools application.
pub struct ToolsApp {
    /// Tools use case over the `ToolsOps` port.
    pub uc: ToolsUseCase<ToolList>,
    /// Settings use case (`ui.mouse`, `ui.footer`).
    pub settings: SettingsUseCase<Settings>,
    /// Resolved data dir (tools.toml/pins.json/usage.jsonl live here).
    pub data_dir: PathBuf,
    /// Active theme.
    pub theme: Theme,
    /// Selected row index (filtered view).
    pub sel: usize,
    /// `/` filter text.
    pub filter: String,
    /// Usage mode: tools | commands | markdown+stats (toggled by `U`).
    pub usage_mode: bool,
    /// Command row selection inside usage mode.
    pub cmd_sel: usize,
    /// Detail pane scroll offset (lines).
    pub detail_scroll: u16,
    /// `true` when the detail/usage pane has focus.
    pub focus_detail: bool,
    /// Current modal mode.
    pub mode: Mode,
    /// Text input for `Filter` mode.
    pub input: String,
    /// Cached pinned tool names (refreshed on `refresh`).
    pub pins: Vec<String>,
    /// One-line status message.
    pub message: String,
    /// Set by `q`/`Esc` at top level.
    pub should_quit: bool,
    /// Whether the mouse wheel is enabled (`ui.mouse` setting).
    pub mouse: bool,
    /// Background package-manager scan result.
    pub tools_rx: Option<Receiver<ToolList>>,
    /// Background `<cmd> --help` / run-output fetch.
    pub help_rx: Option<Receiver<(String, String)>>,
    /// Help/run output cache keyed by tool name (`run:<name>` for runs).
    pub help_cache: HashMap<String, String>,
    /// Content pane rect from last render (mouse hit-test).
    pub detail_area: Option<ratatui::layout::Rect>,
}

impl ToolsApp {
    /// Build the app for `data_dir`; starts a background scan.
    pub fn new(data_dir: PathBuf) -> Result<Self> {
        let settings = SettingsUseCase::new(Settings::load(&data_dir));
        let mouse = settings.get("ui.mouse", "on") == "on";
        let mut app = Self {
            uc: ToolsUseCase::new(ToolList::empty(&data_dir)),
            settings,
            data_dir,
            theme: github_dark_dimmed(),
            sel: 0,
            filter: String::new(),
            usage_mode: false,
            cmd_sel: 0,
            detail_scroll: 0,
            focus_detail: false,
            mode: Mode::Normal,
            input: String::new(),
            pins: vec![],
            message: String::new(),
            should_quit: false,
            mouse,
            tools_rx: None,
            help_rx: None,
            help_cache: HashMap::new(),
            detail_area: None,
        };
        app.spawn_scan();
        app.refresh();
        Ok(app)
    }

    /// Spawn a background package-manager scan.
    pub fn spawn_scan(&mut self) {
        let dir = self.data_dir.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(ToolList::load(&dir));
        });
        self.tools_rx = Some(rx);
    }

    /// Drain background channels once per tick.
    pub fn tick(&mut self) {
        if let Some(rx) = &self.tools_rx {
            if let Ok(list) = rx.try_recv() {
                self.uc.replace(list);
                self.tools_rx = None;
                self.refresh();
                self.status(format!("{}", self.uc.status()));
            }
        }
        if let Some(rx) = &self.help_rx {
            if let Ok((name, text)) = rx.try_recv() {
                self.help_cache.insert(name, text);
                self.help_rx = None;
            }
        }
    }

    /// Reload pins cache + clamp selection.
    pub fn refresh(&mut self) {
        self.pins = self.uc.pins();
        let len = self.rows().len();
        if self.sel >= len {
            self.sel = len.saturating_sub(1);
        }
    }

    /// Tools matching the `/` filter (name/desc/source substring).
    #[must_use]
    pub fn rows(&self) -> Vec<Tool> {
        let f = self.filter.to_lowercase();
        let rows = self.uc.list();
        if f.is_empty() {
            return rows;
        }
        rows.into_iter()
            .filter(|t| {
                t.name.to_lowercase().contains(&f)
                    || t.desc.to_lowercase().contains(&f)
                    || t.source.to_lowercase().contains(&f)
            })
            .collect()
    }

    /// Selected tool row (filtered view).
    #[must_use]
    pub fn selected(&self) -> Option<Tool> {
        self.rows().get(self.sel).cloned()
    }

    /// `true` when `name` is pinned (cached set).
    #[must_use]
    pub fn pinned(&self, name: &str) -> bool {
        self.pins.iter().any(|n| n == name)
    }

    /// Set the status line message.
    pub fn status(&mut self, msg: impl Into<String>) {
        self.message = msg.into();
    }
}
