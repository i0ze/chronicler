use ratatui::prelude::*;
use ratatui::widgets::*;
use domain::log::{Log, LogStat};
use domain::agent::AgentStatus;
use domain::alert::Alert;
use domain::user::UserRole;
use color_eyre::Result;

pub struct DashboardComponent;

impl DashboardComponent {
    pub fn draw(
        &mut self,
        frame: &mut Frame,
        area: Rect,
        logs: &[Log],
        log_stats: &[LogStat],
        agent_statuses: &[AgentStatus],
        alerts: &[Alert],
        user_role: UserRole,
        is_filtering: bool,
    ) -> Result<()> {
        let main_chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(10), // Stats summary
                Constraint::Min(0),     // Activity chart
            ])
            .split(area);

        // 1. Stats Summary
        let stats_chunks = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Percentage(33),
                Constraint::Percentage(33),
                Constraint::Percentage(34),
            ])
            .split(main_chunks[0]);

        // Health Gauge
        let healthy_count = agent_statuses.iter().filter(|s| s.last_success).count();
        let total_count = agent_statuses.len();
        let health_ratio = if total_count > 0 { (healthy_count as f64 / total_count as f64) * 100.0 } else { 0.0 };
        
        let gauge = Gauge::default()
            .block(Block::default().borders(Borders::ALL).title(" 󱐋 Collector Health ").border_type(BorderType::Rounded))
            .gauge_style(Style::default().fg(Color::Cyan).bg(Color::Rgb(40, 40, 60)).add_modifier(Modifier::BOLD))
            .percent(health_ratio as u16)
            .label(format!("{}/{} Agents Active", healthy_count, total_count));
        frame.render_widget(gauge, stats_chunks[0]);

        // Total Logs
        let total_logs = logs.len();
        let logs_info = Paragraph::new(format!("\n  󱖎 Total Session Logs: {}\n\n  󰈲 Active Filters: {}", total_logs, if is_filtering { "ON" } else { "OFF" }))
            .block(Block::default().borders(Borders::ALL).title(" 󰃭 Stats Summary ").border_type(BorderType::Rounded));
        frame.render_widget(logs_info, stats_chunks[1]);

        // System Info
        let sys_info = Paragraph::new(format!("\n  󰇄 Role: {:?}\n\n  󰂚 Alerts: {}", user_role, alerts.len()))
            .block(Block::default().borders(Borders::ALL).title(" 󰒋 System Info ").border_type(BorderType::Rounded));
        frame.render_widget(sys_info, stats_chunks[2]);

        // 2. Activity Bar Chart
        let now = jiff::Timestamp::now();
        let mut chart_data_map = std::collections::HashMap::new();
        for i in 0..24 {
            let label = now.checked_sub(jiff::SignedDuration::from_hours(23 - i)).unwrap_or(now).strftime("%H").to_string();
            chart_data_map.insert(label, 0u64);
        }

        for s in log_stats {
            let hour_label = s.bucket.strftime("%H").to_string();
            if chart_data_map.contains_key(&hour_label) {
                chart_data_map.insert(hour_label, s.count as u64);
            }
        }
        let mut final_labels = Vec::new();
        let mut final_data = Vec::new();
        for i in 0..24 {
            let hour_ts = now.checked_sub(jiff::SignedDuration::from_hours(23 - i)).unwrap_or(now);
            let hour_label = hour_ts.strftime("%H").to_string();
            let count = chart_data_map.get(&hour_label).cloned().unwrap_or(0);
            final_labels.push(hour_label);
            final_data.push(count);
        }
        let chart_data: Vec<(&str, u64)> = final_labels.iter().zip(final_data.iter()).map(|(l, c)| (l.as_str(), *c)).collect();

        let chart = BarChart::default()
            .block(Block::default().borders(Borders::ALL).title(" 󱓟 Ingestion Metrics (24h) ").border_type(BorderType::Rounded).border_style(Style::default().fg(Color::Cyan)))
            .data(&chart_data)
            .bar_width(3)
            .bar_gap(1)
            .bar_style(Style::default().fg(Color::Cyan))
            .value_style(Style::default().bg(Color::Cyan).fg(Color::Black).add_modifier(Modifier::BOLD));

        frame.render_widget(chart, main_chunks[1]);
        Ok(())
    }
}
