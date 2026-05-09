use ratatui::{
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Gauge, List, ListItem, ListState, Paragraph, Wrap, BorderType},
    Frame,
};

use crate::app::{filename, AppState, PlayerState, PlayMode};

const SPECTRUM_CHARS: &[char] = &[' ', '▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];

pub mod theme {
    use ratatui::style::Color;

    pub const BASE: Color = Color::Rgb(30, 30, 46);
    pub const MANTLE: Color = Color::Rgb(24, 24, 37);
    pub const CRUST: Color = Color::Rgb(17, 17, 27);
    pub const SURFACE0: Color = Color::Rgb(49, 50, 68);
    pub const SURFACE1: Color = Color::Rgb(69, 71, 90);
    pub const SURFACE2: Color = Color::Rgb(88, 91, 112);
    pub const OVERLAY0: Color = Color::Rgb(108, 112, 134);
    pub const OVERLAY1: Color = Color::Rgb(127, 132, 156);
    pub const OVERLAY2: Color = Color::Rgb(147, 153, 178);
    pub const SUBTEXT0: Color = Color::Rgb(166, 173, 200);
    pub const SUBTEXT1: Color = Color::Rgb(186, 194, 222);
    pub const TEXT: Color = Color::Rgb(205, 214, 244);
    pub const ROSE: Color = Color::Rgb(245, 224, 220);
    pub const LAVENDER: Color = Color::Rgb(180, 190, 254);
    pub const RED: Color = Color::Rgb(243, 139, 168);
    pub const MAROON: Color = Color::Rgb(235, 160, 172);
    pub const PEACH: Color = Color::Rgb(250, 179, 135);
    pub const YELLOW: Color = Color::Rgb(249, 226, 175);
    pub const GREEN: Color = Color::Rgb(166, 227, 161);
    pub const TEAL: Color = Color::Rgb(148, 226, 213);
    pub const SKY: Color = Color::Rgb(137, 220, 235);
    pub const SAPPHIRE: Color = Color::Rgb(116, 199, 236);
    pub const BLUE: Color = Color::Rgb(137, 180, 250);
    pub const MAUVE: Color = Color::Rgb(203, 166, 247);
    pub const PINK: Color = Color::Rgb(245, 194, 231);
    pub const FLAMINGO: Color = Color::Rgb(242, 205, 205);
}

fn fmt_time(seconds: f64) -> String {
    let total = seconds.max(0.0) as u64;
    let mins = total / 60;
    let secs = total % 60;
    let hrs = mins / 60;
    if hrs > 0 {
        format!("{}:{:02}:{:02}", hrs, mins % 60, secs)
    } else {
        format!("{:02}:{:02}", mins, secs)
    }
}

fn list_offset(selected: usize, total: usize, visible: u16) -> usize {
    let vis = (visible as usize).saturating_sub(2);
    if vis == 0 || total <= vis {
        return 0;
    }
    if selected < vis / 2 {
        0
    } else if selected >= total.saturating_sub(vis / 2) {
        total.saturating_sub(vis)
    } else {
        selected.saturating_sub(vis / 2)
    }
}

fn find_playing_index(state: &AppState) -> Option<usize> {
    let title = state.current_track.as_ref()?.title.as_str();
    state.playlist.iter().position(|p| filename(p) == title)
}

fn bin_color(i: usize, total: usize) -> Color {
    let ratio = i as f32 / total.saturating_sub(1).max(1) as f32;
    match ratio {
        r if r < 0.25 => theme::GREEN,
        r if r < 0.5 => theme::YELLOW,
        r if r < 0.75 => theme::PEACH,
        _ => theme::RED,
    }
}

fn help_row<'a>(key: &'a str, desc: &'a str) -> Line<'a> {
    Line::from(vec![
        Span::raw("  "),
        Span::styled(
            format!("{:<14}", key),
            Style::default().fg(theme::YELLOW).add_modifier(Modifier::BOLD),
        ),
        Span::styled(desc, Style::default().fg(theme::SUBTEXT1)),
    ])
}

pub fn render_now_playing(frame: &mut Frame, area: Rect, state: &AppState) {
    let (title, border_color) = match &state.current_track {
        Some(track) => {
            let color = match state.player_state {
                PlayerState::Playing => theme::GREEN,
                PlayerState::Paused => theme::YELLOW,
                PlayerState::Stopped => theme::SUBTEXT0,
            };
            (track.title.as_str(), color)
        }
        None => ("No track loaded", theme::SUBTEXT0),
    };

    let block = Block::default()
        .title(Line::from(vec![
            Span::raw(" ♪ "),
            Span::styled(title, Style::default().fg(theme::TEXT).add_modifier(Modifier::BOLD)),
            Span::raw(" ♪ "),
        ]))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(border_color))
        .style(Style::default().bg(theme::BASE));

    frame.render_widget(block, area);
}

pub fn render_progress(frame: &mut Frame, area: Rect, state: &AppState) {
    let (position, duration) = match &state.current_track {
        Some(track) => (track.position, track.duration),
        None => (0.0, 0.0),
    };

    let ratio = if duration > 0.0 {
        (position / duration).min(1.0)
    } else {
        0.0
    };
    let percent = (ratio * 100.0) as u16;

    let fill_color = match state.player_state {
        PlayerState::Playing => theme::GREEN,
        PlayerState::Paused => theme::YELLOW,
        PlayerState::Stopped => theme::SURFACE1,
    };

    let label = format!(" {} / {} ", fmt_time(position), fmt_time(duration));

    let gauge = Gauge::default()
        .block(
            Block::default()
                .title(" Progress ")
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(theme::TEAL))
                .style(Style::default().bg(theme::BASE)),
        )
        .gauge_style(Style::default().fg(fill_color).bg(theme::SURFACE0))
        .style(Style::default().bg(theme::SURFACE0))
        .percent(percent)
        .label(
            Span::styled(label, Style::default().fg(theme::TEXT).add_modifier(Modifier::BOLD)),
        );

    frame.render_widget(gauge, area);
}

pub fn render_spectrum(frame: &mut Frame, area: Rect, state: &AppState) {
    let block = Block::default()
        .title(" Spectrum ")
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(theme::PINK))
        .style(Style::default().bg(theme::BASE));

    frame.render_widget(block.clone(), area);

    let inner = block.inner(area);
    let bins = &state.spectrum_bins;

    if bins.is_empty() || inner.width < 2 || inner.height < 1 {
        return;
    }

    let cols = (inner.width as usize).min(bins.len());
    let per_col = bins.len() as f32 / cols.max(1) as f32;

    let col_mags: Vec<f32> = (0..cols)
        .map(|c| {
            let start = (c as f32 * per_col) as usize;
            let end = ((c + 1) as f32 * per_col).ceil() as usize;
            let slice = &bins[start..end.min(bins.len())];
            if slice.is_empty() {
                0.0
            } else {
                slice.iter().sum::<f32>() / slice.len() as f32
            }
        })
        .collect();

    for row in 0..inner.height as usize {
        let threshold = 1.0 - row as f32 / inner.height as f32;

        let line: Vec<Span> = col_mags
            .iter()
            .enumerate()
            .map(|(i, &mag)| {
                let ch = if mag >= threshold {
                    let level = ((mag - threshold) / (1.0 / (SPECTRUM_CHARS.len() - 1) as f32))
                        .min(1.0);
                    SPECTRUM_CHARS[(level * (SPECTRUM_CHARS.len() - 1) as f32) as usize]
                } else {
                    ' '
                };
                
                let color = bin_color(i, cols);
                Span::styled(ch.to_string(), Style::default().fg(color))
            })
            .collect();

        let y = inner.y + (inner.height as usize - 1 - row) as u16;
        let line_area = Rect::new(inner.x, y, inner.width, 1);
        frame.render_widget(Paragraph::new(Line::from(line)), line_area);
    }
}

pub fn render_playlist(frame: &mut Frame, area: Rect, state: &AppState) {
    let total = state.playlist.len();
    let playing_idx = find_playing_index(state);
    let offset = list_offset(state.selected_index, total, area.height);

    let items: Vec<ListItem> = state
        .playlist
        .iter()
        .enumerate()
        .map(|(i, path)| {
            let name = filename(path);
            let is_playing = playing_idx == Some(i);
            let is_selected = i == state.selected_index;

            let prefix = if is_playing {
                Span::styled(" ♫ ", Style::default().fg(theme::GREEN))
            } else if is_selected {
                Span::styled(" > ", Style::default().fg(theme::BLUE))
            } else {
                Span::raw("   ")
            };

            let name_style = if is_playing {
                Style::default().fg(theme::GREEN).add_modifier(Modifier::BOLD)
            } else if is_selected {
                Style::default().fg(theme::BLUE).add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(theme::TEXT)
            };

            let num = Span::styled(
                format!("{:02}. ", i + 1),
                Style::default().fg(theme::SUBTEXT0),
            );

            ListItem::new(Line::from(vec![prefix, num, Span::styled(name, name_style)]))
        })
        .collect();

    let count_text = format!(" {}/{} ", state.selected_index.saturating_add(1), total);
    let title = Line::from(vec![
        Span::raw(" Playlist "),
        Span::styled(count_text, Style::default().fg(theme::SUBTEXT0)),
    ]);

    let list = List::new(items)
        .block(
            Block::default()
                .title(title)
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(theme::MAUVE))
                .style(Style::default().bg(theme::BASE)),
        )
        .highlight_style(
            Style::default()
                .bg(theme::SURFACE1)
                .add_modifier(Modifier::BOLD),
        );

    let mut list_state = ListState::default()
        .with_selected(Some(state.selected_index))
        .with_offset(offset);

    frame.render_stateful_widget(list, area, &mut list_state);
}

pub fn render_status_bar(frame: &mut Frame, area: Rect, state: &AppState) {
    let volume = Span::styled(
        format!(" Vol {}% ", (state.volume * 100.0) as u8),
        Style::default().fg(theme::BASE).bg(theme::GREEN),
    );

    let play_mode = Span::styled(
        format!(" {} {} ", state.play_mode.to_symbol(), state.play_mode.to_str()),
        Style::default().fg(theme::BASE).bg(theme::PINK),
    );

    let status_icon = match state.player_state {
        PlayerState::Playing => Span::styled(
            " ♫ Playing",
            Style::default().fg(theme::BASE).bg(theme::BLUE),
        ),
        PlayerState::Paused => Span::styled(
            " ⏸ Paused",
            Style::default().fg(theme::BASE).bg(theme::YELLOW),
        ),
        PlayerState::Stopped => Span::styled(
            " ■ Stopped",
            Style::default().fg(theme::TEXT).bg(theme::SURFACE1),
        ),
    };

    let keys = Span::styled(
        " h:Help  q:Quit ",
        Style::default().fg(theme::SUBTEXT1).bg(theme::SURFACE0),
    );

    let line = Line::from(vec![volume, Span::raw(" "), play_mode, Span::raw(" "), status_icon, Span::raw(" "), keys]);

    frame.render_widget(
        Paragraph::new(line).style(Style::default().bg(theme::MANTLE)),
        area,
    );
}

pub fn render_help(frame: &mut Frame, area: Rect) {
    let lines = vec![
        Line::from(Span::styled(
            "  🎵 Key Bindings 🎵",
            Style::default().fg(theme::LAVENDER).add_modifier(Modifier::BOLD),
        )),
        Line::default(),
        help_row("Space / p", "Play / Pause"),
        help_row("s", "Stop playback"),
        help_row("Enter", "Play selected track"),
        help_row("↑↓ / j k", "Navigate playlist"),
        help_row("←→ / , .", "Previous / Next track"),
        help_row("+ / -", "Volume up / down (1%)"),
        help_row("m", "Toggle play mode (Normal→RepeatOne→RepeatAll→Shuffle)"),
        help_row("h", "Toggle this help"),
        help_row("q", "Quit application"),
        Line::default(),
        Line::from(Span::styled(
            "  Press h to close",
            Style::default().fg(theme::SUBTEXT0),
        )),
    ];

    let paragraph = Paragraph::new(lines)
        .block(
            Block::default()
                .title(" Help ")
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(theme::LAVENDER))
                .style(Style::default().bg(theme::CRUST)),
        )
        .style(Style::default().fg(theme::TEXT))
        .wrap(Wrap { trim: true });

    frame.render_widget(paragraph, area);
}
