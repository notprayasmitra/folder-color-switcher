use std::{io, process::Command};

use ratatui::{
    DefaultTerminal, Frame,
    crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers},
    layout::{Alignment, Constraint, Flex, Layout, Rect},
    style::{Color, Modifier, Style, Stylize},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Clear, ListState, Paragraph},
};

const THEME: &str = "Papirus-Dark";

// Palette (Catppuccin-Mocha inspired)
const TEXT: Color = Color::Rgb(205, 214, 244);
const DIM: Color = Color::Rgb(127, 132, 156);
const FAINT: Color = Color::Rgb(69, 71, 90);
const SURFACE: Color = Color::Rgb(49, 50, 68);
const ACCENT: Color = Color::Rgb(180, 190, 254);
const OK: Color = Color::Rgb(166, 227, 161);
const ERR: Color = Color::Rgb(243, 139, 168);

/// Single source of truth: papirus-folders color name -> hex.
const COLORS: [(&str, u32); 25] = [
    ("adwaita", 0x93C0EA),
    ("black", 0x4F4F4F),
    ("blue", 0x5294E2),
    ("bluegrey", 0x607D8B),
    ("breeze", 0x57B8EC),
    ("brown", 0xAE8E6C),
    ("carmine", 0xA30002),
    ("cyan", 0x00BCD4),
    ("darkcyan", 0x45ABB7),
    ("deeporange", 0xEB6637),
    ("green", 0x87B158),
    ("grey", 0x8E8E8E),
    ("indigo", 0x5C6BC0),
    ("magenta", 0xCA71DF),
    ("nordic", 0x81A1C1),
    ("orange", 0xEE923A),
    ("palebrown", 0xD1BFAE),
    ("paleorange", 0xEECA8F),
    ("pink", 0xF06292),
    ("red", 0xE25252),
    ("teal", 0x16A085),
    ("violet", 0x7E57C2),
    ("white", 0xE4E4E4),
    ("yaru", 0x973552),
    ("yellow", 0xF9BD30),
];

fn rgb(hex: u32) -> Color {
    Color::Rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Normal,
    Search,
    Confirm,
    Applying(&'static str),
}

struct App {
    current: String,
    filter: String,
    visible: Vec<usize>,
    list: ListState,
    cols: usize,
    scroll: usize,
    mode: Mode,
    status: Option<(bool, String)>,
    quit: bool,
}

impl App {
    fn new(current: String) -> Self {
        let mut app = App {
            filter: String::new(),
            visible: Vec::new(),
            list: ListState::default(),
            cols: 1,
            scroll: 0,
            mode: Mode::Normal,
            status: None,
            quit: false,
            current,
        };
        app.refilter();
        if let Some(pos) = app
            .visible
            .iter()
            .position(|&i| COLORS[i].0 == app.current)
        {
            app.list.select(Some(pos));
        }
        app
    }

    fn selected(&self) -> Option<(&'static str, u32)> {
        self.list
            .selected()
            .and_then(|p| self.visible.get(p))
            .map(|&i| COLORS[i])
    }

    fn refilter(&mut self) {
        let prev = self.selected().map(|(n, _)| n);
        let f = self.filter.to_lowercase();
        self.visible = COLORS
            .iter()
            .enumerate()
            .filter(|(_, (n, _))| n.contains(&f))
            .map(|(i, _)| i)
            .collect();
        let pos = prev
            .and_then(|n| self.visible.iter().position(|&i| COLORS[i].0 == n))
            .or(if self.visible.is_empty() { None } else { Some(0) });
        self.list.select(pos);
    }

    fn move_sel(&mut self, delta: isize) {
        if self.visible.is_empty() {
            return;
        }
        let cur = self.list.selected().unwrap_or(0) as isize;
        let next = (cur + delta).clamp(0, self.visible.len() as isize - 1);
        self.list.select(Some(next as usize));
    }

    fn on_key(&mut self, key: KeyEvent) {
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            self.quit = true;
            return;
        }
        match self.mode {
            Mode::Normal => {
                self.status = None;
                match key.code {
                    KeyCode::Left | KeyCode::Char('h') => self.move_sel(-1),
                    KeyCode::Right | KeyCode::Char('l') => self.move_sel(1),
                    KeyCode::Up | KeyCode::Char('k') => self.move_sel(-(self.cols as isize)),
                    KeyCode::Down | KeyCode::Char('j') => self.move_sel(self.cols as isize),
                    KeyCode::Home | KeyCode::Char('g') => self.move_sel(-100),
                    KeyCode::End | KeyCode::Char('G') => self.move_sel(100),
                    KeyCode::Char('/') => self.mode = Mode::Search,
                    KeyCode::Enter => {
                        if self.selected().is_some() {
                            self.mode = Mode::Confirm;
                        }
                    }
                    KeyCode::Esc => {
                        if self.filter.is_empty() {
                            self.quit = true;
                        } else {
                            self.filter.clear();
                            self.refilter();
                        }
                    }
                    KeyCode::Char('q') => self.quit = true,
                    _ => {}
                }
            }
            Mode::Search => match key.code {
                KeyCode::Char(c) => {
                    self.filter.push(c);
                    self.refilter();
                }
                KeyCode::Backspace => {
                    self.filter.pop();
                    self.refilter();
                }
                KeyCode::Up => self.move_sel(-(self.cols as isize)),
                KeyCode::Down => self.move_sel(self.cols as isize),
                KeyCode::Enter => self.mode = Mode::Normal,
                KeyCode::Esc => {
                    self.filter.clear();
                    self.refilter();
                    self.mode = Mode::Normal;
                }
                _ => {}
            },
            Mode::Confirm => match key.code {
                KeyCode::Enter | KeyCode::Char('y') => {
                    if let Some((name, _)) = self.selected() {
                        self.mode = Mode::Applying(name);
                    }
                }
                KeyCode::Esc | KeyCode::Char('n') | KeyCode::Char('q') => self.mode = Mode::Normal,
                _ => {}
            },
            Mode::Applying(_) => {}
        }
    }

    fn apply(&mut self, name: &'static str) {
        match set_color(name) {
            Ok(()) => {
                self.current = name.to_string();
                self.status = Some((true, format!("Applied {} folders", capitalize(name))));
            }
            Err(e) => {
                let mut msg = e.split_whitespace().collect::<Vec<_>>().join(" ");
                if msg.to_lowercase().contains("permission") {
                    msg.push_str(" — try running with sudo");
                }
                self.status = Some((false, msg));
            }
        }
        self.mode = Mode::Normal;
    }

    // ───────────────────────────── drawing ─────────────────────────────

    fn draw(&mut self, f: &mut Frame) {
        let area = f.area();
        let [header, body, bar, footer] = Layout::vertical([
            Constraint::Length(4),
            Constraint::Min(8),
            Constraint::Length(3),
            Constraint::Length(1),
        ])
        .areas(area);

        let accent = self.selected().map(|(_, h)| rgb(h)).unwrap_or(ACCENT);

        self.draw_header(f, header, accent);

        // 5 tiles of 13 columns + panel borders for the grid.
        if body.width >= 80 {
            let [left, right] =
                Layout::horizontal([Constraint::Length(67), Constraint::Min(18)]).areas(body);
            self.draw_grid(f, left, accent);
            self.draw_preview(f, right, accent);
        } else {
            self.draw_grid(f, body, accent);
        }

        self.draw_bar(f, bar);
        self.draw_footer(f, footer);

        match self.mode {
            Mode::Confirm => self.draw_popup(f, area, false),
            Mode::Applying(_) => self.draw_popup(f, area, true),
            _ => {}
        }
    }

    fn draw_header(&self, f: &mut Frame, area: Rect, accent: Color) {
        let title = Line::from(vec![
            Span::styled("◆ ", Style::new().fg(accent)),
            Span::styled(
                "Papirus Folder Colors",
                Style::new().fg(TEXT).add_modifier(Modifier::BOLD),
            ),
        ]);
        let sub = Line::from(vec![
            Span::styled(THEME, Style::new().fg(DIM)),
            Span::styled("  ·  ", Style::new().fg(FAINT)),
            Span::styled(format!("{} colors", COLORS.len()), Style::new().fg(DIM)),
            Span::styled("  ·  ", Style::new().fg(FAINT)),
            Span::styled("active ", Style::new().fg(DIM)),
            Span::styled(
                "██",
                Style::new().fg(
                    COLORS
                        .iter()
                        .find(|(n, _)| *n == self.current)
                        .map(|&(_, h)| rgb(h))
                        .unwrap_or(DIM),
                ),
            ),
            Span::styled(format!(" {}", self.current), Style::new().fg(TEXT)),
        ]);
        let block = Block::new()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::new().fg(FAINT));
        f.render_widget(
            Paragraph::new(vec![title, sub])
                .alignment(Alignment::Center)
                .block(block),
            area,
        );
    }

    fn draw_grid(&mut self, f: &mut Frame, area: Rect, accent: Color) {
        const TILE_W: u16 = 13;
        const TILE_H: u16 = 4;

        let count = format!(
            " {}/{} ",
            self.list.selected().map(|p| p + 1).unwrap_or(0),
            self.visible.len()
        );
        let block = Block::new()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::new().fg(if self.mode == Mode::Normal { accent } else { FAINT }))
            .title(Line::styled(" Colors ", Style::new().fg(TEXT).bold()))
            .title_bottom(Line::styled(count, Style::new().fg(DIM)).right_aligned());
        let inner = block.inner(area);
        f.render_widget(block, area);

        if self.visible.is_empty() {
            f.render_widget(
                Paragraph::new(Line::styled("No matching colors", Style::new().fg(DIM)))
                    .alignment(Alignment::Center),
                Rect { y: inner.y + inner.height / 2, height: 1, ..inner },
            );
            return;
        }

        let cols = ((inner.width / TILE_W) as usize).clamp(1, self.visible.len());
        let rows_visible = ((inner.height / TILE_H) as usize).max(1);
        self.cols = cols;

        let sel = self.list.selected().unwrap_or(0);
        let sel_row = sel / cols;
        if sel_row < self.scroll {
            self.scroll = sel_row;
        } else if sel_row >= self.scroll + rows_visible {
            self.scroll = sel_row + 1 - rows_visible;
        }

        let grid_w = cols as u16 * TILE_W;
        let x0 = inner.x + inner.width.saturating_sub(grid_w) / 2;

        for (pos, &i) in self.visible.iter().enumerate() {
            let (row, col) = (pos / cols, pos % cols);
            if row < self.scroll || row >= self.scroll + rows_visible {
                continue;
            }
            let tile = Rect {
                x: x0 + col as u16 * TILE_W,
                y: inner.y + (row - self.scroll) as u16 * TILE_H,
                width: TILE_W,
                height: TILE_H,
            };
            let (name, hex) = COLORS[i];
            let c = rgb(hex);
            let selected = pos == sel;

            let tb = Block::new()
                .borders(Borders::ALL)
                .border_type(if selected { BorderType::Thick } else { BorderType::Rounded })
                .border_style(Style::new().fg(if selected { c } else { FAINT }));
            let ti = tb.inner(tile);
            f.render_widget(tb, tile);

            let w = ti.width as usize;
            let swatch = Line::styled("█".repeat(w), Style::new().fg(c));
            let name_style = if selected {
                Style::new().fg(TEXT).add_modifier(Modifier::BOLD)
            } else {
                Style::new().fg(DIM)
            };
            let mut label = Vec::new();
            if name == self.current {
                label.push(Span::styled("●", Style::new().fg(OK)));
                if name.chars().count() + 2 <= w {
                    label.push(Span::raw(" "));
                }
            }
            label.push(Span::styled(name, name_style));
            f.render_widget(
                Paragraph::new(vec![swatch, Line::from(label).alignment(Alignment::Center)]),
                ti,
            );
        }

        let total_rows = self.visible.len().div_ceil(cols);
        if self.scroll > 0 {
            f.render_widget(
                Paragraph::new(Line::styled("▲", Style::new().fg(DIM))).alignment(Alignment::Right),
                Rect { height: 1, ..inner },
            );
        }
        if self.scroll + rows_visible < total_rows {
            f.render_widget(
                Paragraph::new(Line::styled("▼", Style::new().fg(DIM))).alignment(Alignment::Right),
                Rect { y: inner.y + inner.height - 1, height: 1, ..inner },
            );
        }
    }

    fn draw_preview(&self, f: &mut Frame, area: Rect, accent: Color) {
        let block = Block::new()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::new().fg(accent))
            .title(Line::styled(" Preview ", Style::new().fg(TEXT).bold()));
        let inner = block.inner(area);
        f.render_widget(block, area);

        let Some((name, hex)) = self.selected() else {
            f.render_widget(
                Paragraph::new(Line::styled("Nothing selected", Style::new().fg(DIM)))
                    .alignment(Alignment::Center),
                Rect { y: inner.y + inner.height / 2, height: 1, ..inner },
            );
            return;
        };
        let c = rgb(hex);

        let k: f32 = if inner.width >= 36 { 1.0 } else { 28.0 / 36.0 };
        let art_h: u16 = if inner.width < 28 {
            0
        } else {
            let h = (9.0 * k).round() as u16;
            if inner.height >= h + 4 { h } else { 0 }
        };
        let content_h = if art_h > 0 { art_h + 1 + 3 } else { 3 };
        let [_, content, _] = Layout::vertical([
            Constraint::Fill(1),
            Constraint::Length(content_h.min(inner.height)),
            Constraint::Fill(1),
        ])
        .areas(inner);
        let [art, _, info] = Layout::vertical([
            Constraint::Length(art_h),
            Constraint::Length(if art_h > 0 { 1 } else { 0 }),
            Constraint::Length(3),
        ])
        .areas(content);

        if art_h > 0 {
            f.render_widget(Paragraph::new(folder_art(c, k)).alignment(Alignment::Center), art);
        }

        let status = if name == self.current {
            Line::from(vec![
                Span::styled("● ", Style::new().fg(OK)),
                Span::styled("Currently active", Style::new().fg(OK)),
            ])
        } else {
            Line::from(vec![
                Span::styled("Press ", Style::new().fg(DIM)),
                Span::styled("Enter", Style::new().fg(TEXT).bold()),
                Span::styled(" to apply", Style::new().fg(DIM)),
            ])
        };
        f.render_widget(
            Paragraph::new(vec![
                Line::styled(capitalize(name), Style::new().fg(c).add_modifier(Modifier::BOLD)),
                Line::styled(format!("#{:06X}", hex), Style::new().fg(DIM)),
                status,
            ])
            .alignment(Alignment::Center),
            info,
        );
    }

    fn draw_bar(&self, f: &mut Frame, area: Rect) {
        let searching = self.mode == Mode::Search;
        let block = Block::new()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::new().fg(if searching { ACCENT } else { FAINT }));

        let line = if searching || !self.filter.is_empty() {
            let mut spans = vec![
                Span::styled(" / ", Style::new().fg(ACCENT).bold()),
                Span::styled(self.filter.clone(), Style::new().fg(TEXT)),
            ];
            if searching {
                spans.push(Span::styled("▏", Style::new().fg(ACCENT)));
            }
            Line::from(spans)
        } else if let Some((ok, msg)) = &self.status {
            let (icon, col) = if *ok { ("✓", OK) } else { ("✗", ERR) };
            Line::from(vec![
                Span::styled(format!(" {icon} "), Style::new().fg(col).bold()),
                Span::styled(msg.clone(), Style::new().fg(col)),
            ])
        } else {
            Line::from(vec![
                Span::styled(" / ", Style::new().fg(DIM)),
                Span::styled("Type to search colors…", Style::new().fg(FAINT)),
            ])
        };
        f.render_widget(Paragraph::new(line).block(block), area);
    }

    fn draw_footer(&self, f: &mut Frame, area: Rect) {
        let hints: &[(&str, &str)] = match self.mode {
            Mode::Normal => &[
                ("←↑↓→", "navigate"),
                ("/", "search"),
                ("Enter", "apply"),
                ("Esc", "quit"),
            ],
            Mode::Search => &[("↑↓", "move"), ("Enter", "keep filter"), ("Esc", "clear")],
            Mode::Confirm => &[("Enter", "confirm"), ("Esc", "cancel")],
            Mode::Applying(_) => &[],
        };
        let mut spans = Vec::new();
        for (k, d) in hints {
            spans.push(Span::styled(
                format!(" {k} "),
                Style::new().fg(TEXT).bg(SURFACE),
            ));
            spans.push(Span::styled(format!(" {d}   "), Style::new().fg(DIM)));
        }
        f.render_widget(
            Paragraph::new(Line::from(spans)).alignment(Alignment::Center),
            area,
        );
    }

    fn draw_popup(&self, f: &mut Frame, area: Rect, applying: bool) {
        let name = match self.mode {
            Mode::Applying(n) => Some(n),
            _ => self.selected().map(|(n, _)| n),
        };
        let Some(name) = name else { return };
        let hex = COLORS.iter().find(|(n, _)| *n == name).map(|&(_, h)| h).unwrap_or(0xFFFFFF);
        let c = rgb(hex);

        let [popup] = Layout::vertical([Constraint::Length(9)])
            .flex(Flex::Center)
            .areas(area);
        let [popup] = Layout::horizontal([Constraint::Length(46)])
            .flex(Flex::Center)
            .areas(popup);

        f.render_widget(Clear, popup);
        let block = Block::new()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::new().fg(c))
            .style(Style::new().bg(Color::Rgb(24, 24, 37)))
            .title(Line::styled(
                if applying { " Applying " } else { " Apply folder color " },
                Style::new().fg(TEXT).bold(),
            ));
        let inner = block.inner(popup);
        f.render_widget(block, popup);

        let swatch = Line::from(vec![
            Span::styled("██████", Style::new().fg(c)),
            Span::styled(format!("  {}", capitalize(name)), Style::new().fg(c).bold()),
            Span::styled(format!("  #{:06X}", hex), Style::new().fg(DIM)),
        ]);
        let lines = if applying {
            vec![
                Line::raw(""),
                swatch,
                Line::raw(""),
                Line::styled("Updating icon theme, please wait…", Style::new().fg(DIM)),
            ]
        } else {
            vec![
                Line::raw(""),
                swatch,
                Line::raw(""),
                Line::from(vec![
                    Span::styled(" Enter ", Style::new().fg(Color::Rgb(24, 24, 37)).bg(c).bold()),
                    Span::styled(" apply    ", Style::new().fg(DIM)),
                    Span::styled(" Esc ", Style::new().fg(TEXT).bg(SURFACE)),
                    Span::styled(" cancel", Style::new().fg(DIM)),
                ]),
            ]
        };
        f.render_widget(Paragraph::new(lines).alignment(Alignment::Center), inner);
    }
}

/// Positive `f` lightens towards white, negative darkens towards black.
fn shade(c: Color, f: f32) -> Color {
    let Color::Rgb(r, g, b) = c else { return c };
    let m = |v: u8| -> u8 {
        if f >= 0.0 {
            (v as f32 + (255.0 - v as f32) * f) as u8
        } else {
            (v as f32 * (1.0 + f)) as u8
        }
    };
    Color::Rgb(m(r), m(g), m(b))
}

fn rrect(x: f32, y: f32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> bool {
    if x < x0 || x >= x1 || y < y0 || y >= y1 {
        return false;
    }
    let cx = x.clamp(x0 + r, x1 - r);
    let cy = y.clamp(y0 + r, y1 - r);
    (x - cx).powi(2) + (y - cy).powi(2) <= r * r
}

/// A folder rendered at half-block resolution: back panel with a sloped tab,
/// a sheet of paper peeking out, and a gradient front panel with a highlight.
fn folder_art(c: Color, k: f32) -> Vec<Line<'static>> {
    // Shape is defined on a 36x18 reference grid and sampled at scale `k`.
    const RW: f32 = 36.0;
    const RH: f32 = 18.0;
    let w = (RW * k).round() as usize;
    let h = ((RH * k).round() as usize) & !1;
    let back = shade(c, -0.38);
    let paper = Color::Rgb(236, 238, 246);
    let paper_edge = Color::Rgb(200, 204, 220);

    let pixel = |px: usize, py: usize| -> Option<Color> {
        let (x, y) = ((px as f32 + 0.5) / k, (py as f32 + 0.5) / k);
        let ry = y.floor();

        // front panel
        if rrect(x, y, 0.0, 8.0, RW, RH, 2.5) {
            if ry == 8.0 {
                return Some(shade(c, 0.30));
            }
            let t = (y - 8.0) / (RH - 8.0);
            return Some(shade(c, 0.12 - 0.20 * t));
        }
        // paper
        if rrect(x, y, 3.0, 4.0, RW - 3.0, 10.0, 1.0) {
            return Some(if ry == 4.0 { paper } else { paper_edge });
        }
        // tab (sloped right edge) and back panel
        let in_tab = y < 5.0 && x >= 1.0 && x < 14.0 + y * 1.2 && rrect(x, y, 1.0, 0.0, 40.0, 8.0, 1.5);
        if in_tab || rrect(x, y, 0.0, 3.0, RW, RH, 2.5) {
            return Some(back);
        }
        None
    };

    (0..h / 2)
        .map(|row| {
            let spans: Vec<Span> = (0..w)
                .map(|px| match (pixel(px, row * 2), pixel(px, row * 2 + 1)) {
                    (Some(t), Some(b)) => Span::styled("▀", Style::new().fg(t).bg(b)),
                    (Some(t), None) => Span::styled("▀", Style::new().fg(t)),
                    (None, Some(b)) => Span::styled("▄", Style::new().fg(b)),
                    (None, None) => Span::raw(" "),
                })
                .collect();
            Line::from(spans)
        })
        .collect()
}

fn get_current_color() -> String {
    let output = Command::new("papirus-folders")
        .args(["-l", "--theme", THEME])
        .output();

    if let Ok(output) = output {
        if output.status.success() {
            let stdout = String::from_utf8_lossy(&output.stdout);
            for line in stdout.lines() {
                let trimmed = line.trim();
                if let Some(rest) = trimmed.strip_prefix('>') {
                    return rest.trim().to_string();
                }
            }
        }
    }

    String::from("adwaita")
}

fn set_color(color: &str) -> Result<(), String> {
    let output = Command::new("papirus-folders")
        .args(["-t", THEME, "--color", color])
        .output()
        .map_err(|e| format!("Failed to execute papirus-folders: {e}. Is it installed?"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        return Err(format!("Command failed: {stderr}{stdout}"));
    }

    Ok(())
}

fn run(terminal: &mut DefaultTerminal, app: &mut App) -> io::Result<()> {
    while !app.quit {
        terminal.draw(|f| app.draw(f))?;

        // The "Applying…" popup has just been drawn; now do the slow work.
        if let Mode::Applying(name) = app.mode {
            app.apply(name);
            continue;
        }

        if let Event::Key(key) = event::read()? {
            if key.kind == KeyEventKind::Press {
                app.on_key(key);
            }
        }
    }
    Ok(())
}

fn main() -> io::Result<()> {
    let current = get_current_color();
    let mut app = App::new(current);

    let mut terminal = ratatui::init();
    let result = run(&mut terminal, &mut app);
    ratatui::restore();
    result
}
