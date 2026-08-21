use crate::app::App;
use crate::format::format_bandwidth;
use crate::stats::{addrs, Interface, Reader};
use ratatui::layout::{Constraint, Layout};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Row, Table};
use ratatui::Frame;

const HEADINGS: [&str; 6] = [
    "Interface",
    " Receive",
    "Transmit",
    "   Total",
    "Receive Max",
    "Transmit Max",
];

/// One full redraw. Layout mirrors the C screen: title row, blank
/// row, interface table (10 rows), detail panel, filler, status row.
pub fn draw(f: &mut Frame, app: &App, reader: &Reader, visible: &[&Interface]) {
    let chunks = Layout::vertical([
        Constraint::Length(1),  // title
        Constraint::Length(1),  // blank
        Constraint::Length(10), // interface table
        Constraint::Length(10), // detail panel
        Constraint::Min(0),     // filler
        Constraint::Length(1),  // status bar
    ])
    .split(f.area());

    draw_title(f, chunks[0]);
    draw_table(f, app, visible, chunks[2]);
    draw_detail(f, app, reader, visible, chunks[3]);
    draw_status(f, app, chunks[5]);
}

fn draw_title(f: &mut Frame, area: ratatui::layout::Rect) {
    let style = Style::new()
        .fg(Color::White)
        .bg(Color::Blue)
        .add_modifier(Modifier::BOLD);
    f.render_widget(Paragraph::new("Color Bandwidth Meter").style(style), area);
}

fn draw_table(f: &mut Frame, app: &App, visible: &[&Interface], area: ratatui::layout::Rect) {
    let heading_style = Style::new().fg(Color::Red).add_modifier(Modifier::BOLD);
    let total_style = Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD);

    let mut rows: Vec<Row> = vec![Row::new(HEADINGS).style(heading_style)];

    // Grand-total row first (not selectable).
    let (mut rx, mut tx) = (0.0f64, 0.0f64);
    for iface in visible {
        rx += iface.receive_speed();
        tx += iface.transmit_speed();
    }
    rows.push(
        Row::new([
            "Total".to_string(),
            format_bandwidth(rx, app.bit_mode),
            format_bandwidth(tx, app.bit_mode),
            format_bandwidth(rx + tx, app.bit_mode),
            String::new(),
            String::new(),
        ])
        .style(total_style),
    );

    for iface in visible {
        let selected = match &app.selected {
            Some(name) => name == iface.name(),
            None => false,
        };
        let style = if selected {
            Style::new().add_modifier(Modifier::BOLD)
        } else {
            Style::new()
        };
        rows.push(
            Row::new([
                iface.name().to_string(),
                format_bandwidth(iface.receive_speed(), app.bit_mode),
                format_bandwidth(iface.transmit_speed(), app.bit_mode),
                format_bandwidth(iface.total_speed(), app.bit_mode),
                format_bandwidth(iface.receive_max(), app.bit_mode),
                format_bandwidth(iface.transmit_max(), app.bit_mode),
            ])
            .style(style),
        );
    }

    let widths = [
        Constraint::Min(12),
        Constraint::Length(12),
        Constraint::Length(12),
        Constraint::Length(12),
        Constraint::Length(12),
        Constraint::Length(12),
    ];
    let table = Table::new(rows, widths).column_spacing(1);
    f.render_widget(table, area);
}

fn draw_detail(
    f: &mut Frame,
    app: &App,
    reader: &Reader,
    visible: &[&Interface],
    area: ratatui::layout::Rect,
) {
    let heading = Style::new().fg(Color::Red).add_modifier(Modifier::BOLD);

    // Selection falls back to the first visible interface, matching
    // the C default of active row 1.
    let selected_name = app
        .selected
        .as_deref()
        .and_then(|n| visible.iter().find(|i| i.name() == n).map(|i| i.name()))
        .or_else(|| visible.first().map(|i| i.name()))
        .unwrap_or("");
    // Look up in the full reader: selection can outlive filtering.
    let iface = reader
        .interfaces()
        .iter()
        .find(|i| i.name() == selected_name);

    let mut lines: Vec<Line> = vec![Line::from(vec![
        Span::styled("Interface  ", heading),
        Span::raw(selected_name.to_string()),
    ])];
    match iface {
        Some(i) => {
            let v4 = addrs::ipv4_address(i.name()).unwrap_or_else(|| "N/A".into());
            let v6 = addrs::ipv6_address(i.name());
            lines.push(Line::from(vec![
                Span::styled("Address    ", heading),
                Span::raw(v4),
            ]));
            if let Some(v6) = v6 {
                lines.push(Line::from(Span::raw(format!("           {v6}"))));
            }
        }
        None => lines.push(Line::from(vec![
            Span::styled("Address    ", heading),
            Span::raw("N/A".to_string()),
        ])),
    }
    f.render_widget(Paragraph::new(lines), area);
}

fn draw_status(f: &mut Frame, app: &App, area: ratatui::layout::Rect) {
    let style = Style::new()
        .fg(Color::White)
        .bg(Color::Blue)
        .add_modifier(Modifier::BOLD);
    let text = format!(
        "Up/down | q Quit | b Bits/Bytes | +- Update interval ({}ms) | s Sort ({}) | i Idle {}",
        app.interval_ms,
        app.sort.label(),
        if app.hide_idle { "off" } else { "on" },
    );
    f.render_widget(Paragraph::new(text).style(style), area);
}
