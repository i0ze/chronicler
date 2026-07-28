use ratatui::prelude::*;
use ratatui::widgets::*;
use domain::alert::Alert;
use color_eyre::Result;

pub struct AlertsComponent {
    pub state: TableState,
}

impl AlertsComponent {
    pub fn new() -> Self {
        Self { state: TableState::default() }
    }

    pub fn draw(
        &mut self,
        frame: &mut Frame,
        area: Rect,
        alerts: &[Alert],
    ) -> Result<()> {
        let header = Row::new(vec![
            Cell::from(" Timestamp "),
            Cell::from(" Severity "),
            Cell::from(" Source "),
            Cell::from(" Message "),
        ])
        .style(Style::default().fg(Color::White).bg(Color::Rgb(40, 40, 60)).add_modifier(Modifier::BOLD))
        .height(1);

        let rows = alerts.iter().map(|alert| {
            let severity_style = match alert.severity {
                domain::alert::AlertSeverity::Critical => Style::default().fg(Color::Red).add_modifier(Modifier::BOLD),
                domain::alert::AlertSeverity::Warning => Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD),
                domain::alert::AlertSeverity::Info => Style::default().fg(Color::Cyan),
            };

            Row::new(vec![
                Cell::from(alert.timestamp.strftime("%Y-%m-%d %H:%M:%S").to_string()),
                Cell::from(format!("{:?}", alert.severity)).style(severity_style),
                Cell::from(alert.source.clone()),
                Cell::from(alert.message.clone()),
            ])
        });

        let table = Table::new(rows, [
            Constraint::Length(20),
            Constraint::Length(10),
            Constraint::Length(20),
            Constraint::Min(0),
        ])
        .header(header)
        .block(Block::default().borders(Borders::ALL).border_type(BorderType::Rounded).title(" 󰂚 System Alerts "))
        .row_highlight_style(Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD))
        .highlight_symbol(" 󰁔 ");

        frame.render_stateful_widget(table, area, &mut self.state);
        Ok(())
    }
}
