//! Frame rendering for the tools TUI.

use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Widget};
use ratatui::Frame;
use ratatui_ui::{MarkdownBlock, Panel};

use crate::domain::usage_md;

use super::app::{Mode, ToolsApp};
use super::keys::PMS;
use super::theme::selection_bg;

impl ToolsApp {
    /// Draw the whole frame.
    pub fn render(&mut self, frame: &mut Frame<'_>) {
        let area = frame.area();
        frame.render_widget(
            Paragraph::new("").style(Style::new().bg(self.theme.bg)),
            area,
        );

        let rows = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Length(1), Constraint::Min(0), Constraint::Length(1)])
            .split(area);

        self.render_header(rows[0], frame);
        self.render_body(rows[1], frame);
        self.render_footer(rows[2], frame);
    }

    /// `cli-tools — <data-dir>` title line.
    fn render_header(&self, area: Rect, frame: &mut Frame<'_>) {
        let today = self.uc.usage().total;
        let line = Line::from(vec![
            Span::styled(" cli-tools ", self.theme.primary_style()),
            Span::styled(
                format!("· {} · ", self.data_dir.display()),
                self.theme.muted_style(),
            ),
            Span::styled(
                format!(
                    "{} tool{} · {} pinned · {} run{} today ",
                    self.uc.list().len(),
                    if self.uc.list().len() == 1 { "" } else { "s" },
                    self.pins.len(),
                    today,
                    if today == 1 { "" } else { "s" },
                ),
                self.theme.muted_style(),
            ),
        ]);
        Paragraph::new(line).render(area, frame.buffer_mut());
    }

    /// Tools list | detail pane (or usage 3-col mode).
    fn render_body(&mut self, area: Rect, frame: &mut Frame<'_>) {
        if self.usage_mode {
            self.render_usage(area, frame);
        } else {
            self.render_table(area, frame);
        }
    }

    /// Table mode: PM sidebar | tool rows | detail.
    fn render_table(&mut self, area: Rect, frame: &mut Frame<'_>) {
        let cols = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Length(12),
                Constraint::Min(0),
                Constraint::Length(36),
            ])
            .split(area);
        self.render_pm_sidebar(cols[0], frame);
        self.render_tool_rows(cols[1], frame);
        self.detail_area = Some(cols[2]);
        self.render_detail(cols[2], frame);
    }

    /// PM-grouped source sidebar.
    fn render_pm_sidebar(&self, area: Rect, frame: &mut Frame<'_>) {
        let rows = self.rows();
        let block = Panel::new(&self.theme).title(" Source ").into_block();
        let inner = block.inner(area);
        block.render(area, frame.buffer_mut());
        let mut lines: Vec<Line<'static>> = vec![];
        for pm in PMS {
            let n = rows.iter().filter(|t| t.source == *pm).count();
            if n > 0 {
                lines.push(Line::from(vec![
                    Span::styled(format!("{pm:<10}"), self.theme.primary_style()),
                    Span::styled(format!("({n})"), self.theme.muted_style()),
                ]));
            }
        }
        // Custom groups from tools.toml (`group = "…"`).
        let mut groups: Vec<(&str, usize)> = rows
            .iter()
            .filter(|t| !t.group.is_empty())
            .fold(Default::default(), |mut m: std::collections::BTreeMap<&str, usize>, t| {
                *m.entry(t.group.as_str()).or_default() += 1;
                m
            })
            .into_iter()
            .collect();
        groups.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        for (g, n) in groups {
            lines.push(Line::from(vec![
                Span::styled(format!("#{g:<9}"), self.theme.info_style()),
                Span::styled(format!("({n})"), self.theme.muted_style()),
            ]));
        }
        Paragraph::new(ratatui::text::Text::from(lines)).render(inner, frame.buffer_mut());
    }

    /// Tool rows list.
    fn render_tool_rows(&self, area: Rect, frame: &mut Frame<'_>) {
        let rows = self.rows();
        let status = self.uc.status();
        let title = if self.filter.is_empty() {
            format!(" Tools — {status} ")
        } else {
            format!(" Tools /{} — {status} ", self.filter)
        };
        let block = Panel::new(&self.theme).title(title).into_block();
        let inner = block.inner(area);
        block.render(area, frame.buffer_mut());
        let lines: Vec<Line<'static>> = rows
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let sel = i == self.sel && !self.focus_detail;
                let style = if sel {
                    Style::new().bg(selection_bg()).add_modifier(Modifier::BOLD)
                } else {
                    self.theme.fg_style()
                };
                Line::from(vec![
                    Span::styled(
                        format!(
                            "{}{}",
                            if self.pinned(&t.name) { "📌 " } else { "  " },
                            t.name
                        ),
                        if sel {
                            style
                        } else {
                            self.theme.primary_style()
                        },
                    ),
                    Span::styled(
                        format!(
                            " {:<10} ",
                            if t.version.is_empty() {
                                "-".into()
                            } else {
                                t.version.clone()
                            }
                        ),
                        self.theme.muted_style(),
                    ),
                    Span::styled(
                        if t.update.is_empty() { "" } else { "↑ " },
                        self.theme.warning_style(),
                    ),
                    Span::styled(format!("{}", t.source), self.theme.muted_style()),
                ])
            })
            .collect();
        Paragraph::new(ratatui::text::Text::from(lines)).render(inner, frame.buffer_mut());
    }

    /// Detail pane for the selected tool.
    fn render_detail(&self, area: Rect, frame: &mut Frame<'_>) {
        let t = self.selected();
        let title = match &t {
            Some(t) => format!(" {} ", t.name),
            None => " Detail ".into(),
        };
        let block = Panel::new(&self.theme).title(title).into_block();
        let inner = block.inner(area);
        block.render(area, frame.buffer_mut());
        let mut lines = vec![];
        if let Some(t) = t {
            lines.push(Line::styled("desc", self.theme.muted_style()));
            lines.push(Line::styled(format!("  {}", t.desc), self.theme.fg_style()));
            lines.push(Line::raw(""));
            lines.push(Line::styled("version", self.theme.muted_style()));
            lines.push(Line::styled(
                if t.version.is_empty() {
                    "  (press v)".into()
                } else {
                    format!("  {}", t.version)
                },
                self.theme.fg_style(),
            ));
            lines.push(Line::raw(""));
            lines.push(Line::styled("source", self.theme.muted_style()));
            lines.push(Line::styled(
                format!("  {} · {}", t.source, t.location),
                self.theme.fg_style(),
            ));
            if !t.group.is_empty() {
                lines.push(Line::raw(""));
                lines.push(Line::styled("group", self.theme.muted_style()));
                lines.push(Line::styled(format!("  {}", t.group), self.theme.fg_style()));
            }
            if !t.env.is_empty() {
                lines.push(Line::raw(""));
                lines.push(Line::styled("env", self.theme.muted_style()));
                for (k, v) in &t.env {
                    lines.push(Line::styled(
                        format!("  {k} = {v}"),
                        self.theme.fg_style(),
                    ));
                }
            }
            lines.push(Line::raw(""));
            lines.push(Line::styled("commands", self.theme.muted_style()));
            for c in &t.commands {
                lines.push(Line::styled(format!("  {c}"), self.theme.info_style()));
            }
            if !t.update.is_empty() {
                lines.push(Line::raw(""));
                lines.push(Line::styled("update", self.theme.muted_style()));
                lines.push(Line::styled(format!("  {}", t.update), self.theme.fg_style()));
            }
        } else {
            lines.push(Line::styled(
                "(no tools — scan runs in background)",
                self.theme.muted_style(),
            ));
        }
        Paragraph::new(ratatui::text::Text::from(lines))
            .scroll((self.detail_scroll, 0))
            .render(inner, frame.buffer_mut());
    }

    /// Usage mode: tools | commands | markdown + today's stats.
    fn render_usage(&mut self, area: Rect, frame: &mut Frame<'_>) {
        let cols = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Length(20),
                Constraint::Length(26),
                Constraint::Min(0),
            ])
            .split(area);
        self.render_usage_tools(cols[0], frame);
        self.render_usage_commands(cols[1], frame);
        self.render_usage_doc(cols[2], frame);
    }

    /// Usage col 1: tool names.
    fn render_usage_tools(&self, area: Rect, frame: &mut Frame<'_>) {
        let rows = self.rows();
        let block = Panel::new(&self.theme).title(" Tools ").into_block();
        let inner = block.inner(area);
        block.render(area, frame.buffer_mut());
        let lines: Vec<Line<'static>> = rows
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let sel = i == self.sel;
                Line::styled(
                    format!(" {} {}", if sel { "●" } else { " " }, t.name),
                    if sel {
                        Style::new().bg(selection_bg()).add_modifier(Modifier::BOLD)
                    } else {
                        self.theme.fg_style()
                    },
                )
            })
            .collect();
        Paragraph::new(ratatui::text::Text::from(lines)).render(inner, frame.buffer_mut());
    }

    /// Usage col 2: commands/options for the selected tool.
    fn render_usage_commands(&self, area: Rect, frame: &mut Frame<'_>) {
        let block = Panel::new(&self.theme).title(" Commands ").into_block();
        let inner = block.inner(area);
        block.render(area, frame.buffer_mut());
        let mut lines = vec![];
        if let Some(t) = self.selected() {
            for (i, c) in t.commands.iter().enumerate() {
                let sel = i == self.cmd_sel;
                lines.push(Line::from(vec![
                    Span::styled(if sel { "● " } else { "  " }, self.theme.primary_style()),
                    Span::styled(
                        format!("{c:<24}"),
                        if sel {
                            Style::new().bg(selection_bg())
                        } else {
                            self.theme.fg_style()
                        },
                    ),
                    Span::styled(crate::domain::cmd_desc(c), self.theme.muted_style()),
                ]));
            }
            if !t.update.is_empty() {
                lines.push(Line::raw(""));
                lines.push(Line::styled("update", self.theme.muted_style()));
                lines.push(Line::styled(format!("  {}", t.update), self.theme.info_style()));
            }
        }
        Paragraph::new(ratatui::text::Text::from(lines)).render(inner, frame.buffer_mut());
    }

    /// Usage col 3: today's stats + `--help` output or generated markdown.
    fn render_usage_doc(&self, area: Rect, frame: &mut Frame<'_>) {
        let block = Panel::new(&self.theme).title(" Usage ").into_block();
        let inner = block.inner(area);
        block.render(area, frame.buffer_mut());
        let report = self.uc.usage();
        let mut stats = format!(
            "# Today (UTC)\n\n{} event(s)\n\n",
            report.total
        );
        for (tool, n) in report.by_tool.iter().take(8) {
            stats.push_str(&format!("- {tool}: {n}\n"));
        }
        if let Some(t) = self.selected() {
            if let Some(help) = self.help_cache.get(&t.name) {
                stats.push_str("\n---\n\n");
                stats.push_str(help);
            } else {
                stats.push_str("\n---\n\n");
                stats.push_str(&usage_md(&t));
            }
        }
        let text = MarkdownBlock::new(&self.theme).content(&stats).into_text();
        Paragraph::new(text)
            .scroll((self.detail_scroll, 0))
            .render(inner, frame.buffer_mut());
    }

    /// Status/footer line — mode prompt or last message.
    fn render_footer(&self, area: Rect, frame: &mut Frame<'_>) {
        let show_footer = self.settings.get("ui.footer", "on") == "on";
        let line = match self.mode {
            Mode::Filter => Line::from(vec![
                Span::styled(" filter: ", self.theme.primary_style()),
                Span::raw(self.input.clone()),
                Span::styled("  (Enter ok · Esc clear)", self.theme.muted_style()),
            ]),
            Mode::Normal if show_footer => Line::from(Span::styled(
                if self.message.is_empty() {
                    " j/k move · / filter · U usage · h help · x run · v ver · u update · p pin · R rescan · q quit "
                        .to_string()
                } else {
                    format!(" {} ", self.message)
                },
                self.theme.muted_style(),
            )),
            Mode::Normal => Line::from(""),
        };
        Paragraph::new(line).render(area, frame.buffer_mut());
    }
}
