use ratatui::prelude::*;
use ratatui::widgets::*;
use domain::log::Log;
use color_eyre::Result;

pub struct LogsComponent {
    pub state: TableState,
}

impl LogsComponent {
    pub fn new() -> Self {
        Self { state: TableState::default() }
    }

    pub fn draw(
        &mut self,
        frame: &mut Frame,
        area: Rect,
        logs: &[Log],
        search_results: &Option<Vec<Log>>,
        filter_query: &str,
        filter_level: &Option<String>,
        is_filtering: bool,
    ) -> Result<()> {
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(3), // Search
                Constraint::Min(0),    // Table
            ])
            .split(area);

        // Filter Bar
        let level_label = filter_level.as_deref().unwrap_or("ALL").to_uppercase();
        let filter_style = if is_filtering { Style::default().fg(Color::Cyan) } else { Style::default().fg(Color::DarkGray) };
        let filter_block = Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .title(format!(" 󰈲 Search: {} ", level_label))
            .border_style(filter_style);
        
        let search_content = if filter_query.is_empty() && !is_filtering {
            Span::styled("Press / to filter logs...", Style::default().dim())
        } else {
            Span::raw(filter_query)
        };
        frame.render_widget(Paragraph::new(Line::from(search_content)).block(filter_block), chunks[0]);

        // Table logic
        let logs_source = if let Some(results) = search_results {
            results
        } else {
            logs
        };

        let logs_filtered: Vec<&Log> = {
            let query = filter_query.to_lowercase();
            logs_source.iter()
                .filter(|l| {
                    if let Some(lf) = filter_level {
                        if l.level.to_lowercase() != lf.to_lowercase() { return false; }
                    }
                    if query.is_empty() { return true; }
                    l.message.to_lowercase().contains(&query) || l.source.to_lowercase().contains(&query)
                })
                .collect()
        };

        let rows: Vec<Row> = logs_filtered.iter().enumerate().map(|(i, log)| {
            let (lvl_icon, lvl_color) = match log.level.to_lowercase().as_str() {
                "error" => (" 󰅙 ERR ", Color::Red),
                "warn"  => (" 󰀦 WRN ", Color::Yellow),
                _       => (" 󰋼 INF ", Color::Cyan),
            };

            let style = if self.state.selected() == Some(i) {
                Style::default().bg(Color::Rgb(40, 40, 60)).fg(Color::White)
            } else {
                Style::default().fg(Color::White)
            };

            Row::new(vec![
                Cell::from(log.timestamp.strftime("%H:%M:%S").to_string()).fg(Color::DarkGray),
                Cell::from(lvl_icon).fg(lvl_color).bold(),
                Cell::from(log.source.as_str()).fg(Color::Magenta),
                Cell::from(log.message.as_str()),
            ]).style(style)
        }).collect();

        let table = Table::new(rows, [
            Constraint::Length(10),
            Constraint::Length(10),
            Constraint::Length(20),
            Constraint::Min(0),
        ])
        .header(Row::new(vec![" Time ", " Level ", " Source ", " Message "])
            .style(Style::default().fg(Color::White).bg(Color::Rgb(40, 40, 60)).add_modifier(Modifier::BOLD)))
        .block(Block::default().borders(Borders::ALL).border_type(BorderType::Rounded).title(" 󱖎 Live Log Stream "))
        .row_highlight_style(Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD))
        .highlight_symbol(" 󰁔 ");

        frame.render_stateful_widget(table, chunks[1], &mut self.state);
        Ok(())
    }
}
