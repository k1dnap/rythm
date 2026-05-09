use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    widgets::Paragraph,
    Frame,
};

use crate::app::AppState;

use super::components;

const MIN_TERMINAL_HEIGHT: u16 = 14;
const MIN_TERMINAL_WIDTH: u16 = 40;

fn centered_rect(percent_x: u16, percent_y: u16, r: Rect) -> Rect {
    let popup_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(r);

    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(popup_layout[1])[1]
}

pub fn render(frame: &mut Frame, state: &AppState) {
    let area = frame.area();

    if area.height < MIN_TERMINAL_HEIGHT || area.width < MIN_TERMINAL_WIDTH {
        let msg = Paragraph::new("Terminal too small. Resize to continue.")
            .style(ratatui::style::Style::default().fg(components::theme::RED));
        frame.render_widget(msg, area);
        return;
    }

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(2),
            Constraint::Length(3),
            Constraint::Length(5),
            Constraint::Min(3),
            Constraint::Length(1),
        ])
        .split(area);

    components::render_now_playing(frame, chunks[0], state);
    components::render_progress(frame, chunks[1], state);
    components::render_spectrum(frame, chunks[2], state);
    components::render_playlist(frame, chunks[3], state);
    components::render_status_bar(frame, chunks[4], state);

    if state.show_help {
        let popup = centered_rect(55, 70, area);
        components::render_help(frame, popup);
    }
}
