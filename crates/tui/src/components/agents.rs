use ratatui::prelude::*;
use ratatui::widgets::*;
use domain::agent::{AgentConfig, AgentStatus};
use color_eyre::Result;

pub struct AgentsComponent {
    pub state: TableState,
}

impl AgentsComponent {
    pub fn new() -> Self {
        Self { state: TableState::default() }
    }

    pub fn draw(
        &mut self,
        frame: &mut Frame,
        area: Rect,
        agents: &[AgentConfig],
        agent_statuses: &[AgentStatus],
    ) -> Result<()> {
        let header = Row::new(vec![
            Cell::from(" Name "),
            Cell::from(" Protocol "),
            Cell::from(" Status "),
            Cell::from(" Last Fetch "),
            Cell::from(" Errors "),
        ])
        .style(Style::default().fg(Color::White).bg(Color::Rgb(40, 40, 60)).add_modifier(Modifier::BOLD))
        .height(1);

        let rows = agents.iter().map(|agent| {
            let status = agent_statuses.iter().find(|s| s.id == agent.id);
            let (status_text, status_color) = match status {
                Some(s) if s.last_success => (" ONLINE ", Color::Green),
                Some(_) => (" ERROR ", Color::Red),
                None => (" PENDING ", Color::Yellow),
            };

            let last_fetch = status
                .and_then(|s| s.last_run)
                .map(|t| t.strftime("%H:%M:%S").to_string())
                .unwrap_or_else(|| "Never".into());

            let error_count = status.map(|s| s.last_error.as_ref().map(|_| "1").unwrap_or("0")).unwrap_or("0");

            let protocol_desc = match &agent.protocol {
                domain::agent::ProtocolConfig::Http { method, .. } => format!("HTTP ({})", method),
                domain::agent::ProtocolConfig::Rss { .. } => "RSS".to_string(),
            };

            Row::new(vec![
                Cell::from(agent.name.clone()).fg(Color::White).bold(),
                Cell::from(protocol_desc).fg(Color::Magenta),
                Cell::from(status_text).fg(status_color).bold(),
                Cell::from(last_fetch).fg(Color::DarkGray),
                Cell::from(error_count).fg(if error_count == "0" { Color::DarkGray } else { Color::Red }),
            ])
        });

        let table = Table::new(rows, [
            Constraint::Length(20),
            Constraint::Length(15),
            Constraint::Length(10),
            Constraint::Length(15),
            Constraint::Min(0),
        ])
        .header(header)
        .block(Block::default().borders(Borders::ALL).border_type(BorderType::Rounded).title(" 󰒋 Data Collectors "))
        .row_highlight_style(Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD))
        .highlight_symbol(" 󰁔 ");

        frame.render_stateful_widget(table, area, &mut self.state);
        Ok(())
    }
}
