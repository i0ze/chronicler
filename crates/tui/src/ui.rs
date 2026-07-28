use crate::app::{App, AppMode, Tab};
use ratatui::{
    layout::{Constraint, Direction, Layout, Rect, Alignment},
    style::{Color, Modifier, Style, Stylize},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, Paragraph, Tabs, BorderType, Wrap},
    Frame,
};

// --- Theme Constants ---
const CLR_PRIMARY: Color = Color::Cyan;
const CLR_ERROR: Color = Color::Red;
const CLR_TEXT_DIM: Color = Color::DarkGray;
const CLR_TEXT_BRIGHT: Color = Color::White;

pub fn draw(app: &mut App, frame: &mut Frame) {
    match &mut app.mode {
        AppMode::Login { login, password, is_password_focused, error, is_loading, is_register_mode } => {
            draw_login(frame, login, password, *is_password_focused, error, *is_loading, *is_register_mode);
        }
        AppMode::Running => {
            let main_layout = Layout::default()
                .direction(Direction::Vertical)
                .constraints([
                    Constraint::Length(3), // Header/Tabs
                    Constraint::Min(0),    // Content
                    Constraint::Length(1), // Footer
                ])
                .split(frame.area());

            draw_header(frame, main_layout[0], app);

            match app.active_tab {
                Tab::Dashboard => { 
                    let _ = app.dashboard_comp.draw(
                        frame, 
                        main_layout[1], 
                        &app.logs, 
                        &app.log_stats, 
                        &app.agent_statuses, 
                        &app.alerts, 
                        app.user_role, 
                        app.is_filtering
                    ); 
                },
                Tab::Logs => { 
                    let _ = app.logs_comp.draw(
                        frame, 
                        main_layout[1], 
                        &app.logs, 
                        &app.search_results, 
                        &app.filter_query, 
                        &app.filter_level, 
                        app.is_filtering
                    ); 
                },
                Tab::Agents => { 
                    let _ = app.agents_comp.draw(
                        frame, 
                        main_layout[1], 
                        &app.agents, 
                        &app.agent_statuses
                    ); 
                },
                Tab::Alerts => { 
                    let _ = app.alerts_comp.draw(
                        frame, 
                        main_layout[1], 
                        &app.alerts
                    ); 
                },
            }

            draw_footer(frame, main_layout[2], app.active_tab, app.is_filtering, app.filter_level.as_deref());

            if let Some(payload) = &app.selected_log_payload {
                draw_popup(frame, " Log Payload Details", payload);
            }
        }
        AppMode::EditAgent { index, name, interval, url, protocol_type, focused_field, error } => {
            draw_edit_agent(frame, index.is_some(), name, interval, url, protocol_type, *focused_field, error.as_deref());
        }
    }
}

fn draw_header(frame: &mut Frame, area: Rect, app: &App) {
    let chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Length(25), // Logo
            Constraint::Min(0),    // Tabs
            Constraint::Length(15), // Alerts
        ])
        .split(area);

    // 1. Logo/Title
    let title = Paragraph::new(Line::from(vec![
        Span::styled(" 󱐋 ", Style::default().fg(CLR_PRIMARY).add_modifier(Modifier::BOLD)),
        Span::styled("CHRONICLER", Style::default().fg(CLR_TEXT_BRIGHT).add_modifier(Modifier::BOLD)),
    ]))
    .block(Block::default().borders(Borders::ALL).border_type(BorderType::Rounded).border_style(Style::default().fg(CLR_PRIMARY)));
    frame.render_widget(title, chunks[0]);

    // 2. Tabs
    let all_tabs = Tab::all(app.user_role);
    let titles = all_tabs.iter().map(|t| {
        let text = match t {
            Tab::Dashboard => " Dashboard ",
            Tab::Logs => " Logs ",
            Tab::Agents => " Agents ",
            Tab::Alerts => " Alerts ",
        };
        Line::from(text)
    }).collect::<Vec<_>>();

    let tabs = Tabs::new(titles)
        .block(Block::default().borders(Borders::ALL).border_type(BorderType::Rounded))
        .select(all_tabs.iter().position(|t| t == &app.active_tab).unwrap_or(0))
        .style(Style::default().fg(CLR_TEXT_DIM))
        .highlight_style(Style::default().fg(CLR_PRIMARY).add_modifier(Modifier::BOLD))
        .divider(Span::raw("|").fg(CLR_TEXT_DIM));
    
    frame.render_widget(tabs, chunks[1]);

    // 3. Alerts Indicator
    let unack_count = app.alerts.len();
    let alert_style = if unack_count > 0 {
        Style::default().fg(CLR_ERROR).add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(CLR_TEXT_DIM)
    };
    
    let alert_icon = if unack_count > 0 { " 󰂚 " } else { " 󰂜 " };
    let alert_text = format!("{}{} ", alert_icon, unack_count);
    
    let alert_widget = Paragraph::new(Line::from(vec![
        Span::styled(alert_text, alert_style),
    ]))
    .alignment(Alignment::Right)
    .block(Block::default().borders(Borders::ALL).border_type(BorderType::Rounded).border_style(alert_style));
    
    frame.render_widget(alert_widget, chunks[2]);
}

fn draw_login(frame: &mut Frame, login: &str, password: &str, pass_focused: bool, error: &Option<String>, loading: bool, is_register: bool) {
    let area = centered_rect(50, 40, frame.area());
    frame.render_widget(Clear, area);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3), // Title
            Constraint::Length(3), // Login
            Constraint::Length(3), // Password
            Constraint::Length(2), // Error/Loading
            Constraint::Min(0),    // Help
        ])
        .split(area);

    let title = if is_register { " Create New Account " } else { " Welcome to Chronicler " };
    frame.render_widget(
        Paragraph::new(title).alignment(Alignment::Center).bold().cyan(),
        chunks[0]
    );

    let login_block = Block::default().borders(Borders::ALL).title(" Login ").border_type(BorderType::Rounded);
    let login_style = if !pass_focused { Style::default().fg(Color::Yellow) } else { Style::default() };
    frame.render_widget(Paragraph::new(login).block(login_block.border_style(login_style)), chunks[1]);

    let pass_block = Block::default().borders(Borders::ALL).title(" Password ").border_type(BorderType::Rounded);
    let pass_style = if pass_focused { Style::default().fg(Color::Yellow) } else { Style::default() };
    frame.render_widget(Paragraph::new("*".repeat(password.len())).block(pass_block.border_style(pass_style)), chunks[2]);

    if loading {
        frame.render_widget(Paragraph::new("Processing...").alignment(Alignment::Center).yellow(), chunks[3]);
    } else if let Some(err) = error {
        frame.render_widget(Paragraph::new(err.as_str()).alignment(Alignment::Center).red(), chunks[3]);
    }

    let help = if is_register {
        "Enter: Register | Esc: Back | Ctrl-Q: Quit"
    } else {
        "Enter: Login | r: Registration | Ctrl-Q: Quit"
    };
    frame.render_widget(
        Paragraph::new(help).alignment(Alignment::Center).dark_gray(),
        chunks[4]
    );
}

fn draw_edit_agent(frame: &mut Frame, is_edit: bool, name: &str, interval: &str, url: &str, protocol: &str, focused: usize, error: Option<&str>) {
    let area = centered_rect(60, 55, frame.area());
    frame.render_widget(Clear, area);
    
    let title = if is_edit { " 󰏫 Edit Source Config " } else { " 󰐕 Add New Source " };
    let block = Block::default()
        .title(title)
        .borders(Borders::ALL)
        .border_type(BorderType::Thick)
        .border_style(Style::default().fg(CLR_PRIMARY));
    
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .margin(1)
        .constraints([
            Constraint::Length(3), // Name
            Constraint::Length(3), // Interval
            Constraint::Length(3), // URL
            Constraint::Length(3), // Protocol
            Constraint::Length(2), // Error message if present
            Constraint::Length(1), // Help text
            Constraint::Min(0),
        ])
        .split(inner);

    let fields = [
        (" 󰗚 Source Name ", name),
        (" 󱎫 Interval (seconds) ", interval),
        (" 󰖟 Target URL ", url),
        (" 󰒋 Protocol (Space: Toggle, H: http, R: rss) ", protocol),
    ];

    for (i, (label, value)) in fields.iter().enumerate() {
        let style = if focused == i { Style::default().fg(CLR_PRIMARY).bold() } else { Style::default().fg(CLR_TEXT_DIM) };
        let p = Paragraph::new(*value)
            .block(Block::default().borders(Borders::ALL).border_type(BorderType::Rounded).title(*label).border_style(style));
        frame.render_widget(p, chunks[i]);
    }

    if let Some(err) = error {
        frame.render_widget(Paragraph::new(err).red().alignment(Alignment::Center), chunks[4]);
    }

    let help_text = "Tab/Arrows: Navigate | Space: Toggle | Enter: Save | Esc: Cancel";
    frame.render_widget(Paragraph::new(help_text).alignment(Alignment::Center).dark_gray(), chunks[5]);
}

fn draw_footer(frame: &mut Frame, area: Rect, tab: Tab, is_filtering: bool, level: Option<&str>) {
    let lvl = level.unwrap_or("ALL").to_uppercase();
    let text = if is_filtering {
        format!(" 󰈲 Typing Filter... Enter: Done | Esc: Cancel | Level: {} ", lvl)
    } else {
        match tab {
            Tab::Dashboard => " Tab: Switch | Ctrl-L: Logout | Ctrl-Q: Quit ".into(),
            Tab::Logs => format!(" /: Filter | Enter: Details | F1-F4: Level ({}) | c: Clear | Ctrl-L: Logout ", lvl),
            Tab::Agents => " a: Add | d: Del | Enter: Edit | Space: Toggle | Ctrl-L: Logout ".into(),
            Tab::Alerts => " Enter: Acknowledge | Up/Down: Navigate | Ctrl-L: Logout ".into(),
        }
    };

    let footer = Paragraph::new(Line::from(vec![
        Span::styled(text, Style::default().fg(CLR_TEXT_BRIGHT).bg(Color::Rgb(40, 40, 60))),
    ]))
    .alignment(Alignment::Right);
    frame.render_widget(footer, area);
}

fn draw_popup(frame: &mut Frame, title: &str, content: &str) {
    let area = centered_rect(80, 70, frame.area());
    frame.render_widget(Clear, area);
    
    let block = Block::default()
        .title(format!(" {} ", title))
        .borders(Borders::ALL)
        .border_type(BorderType::Thick)
        .border_style(Style::default().fg(CLR_PRIMARY));
    
    // Pretty-print JSON if possible
    let display_content = if let Ok(json) = serde_json::from_str::<serde_json::Value>(content) {
        serde_json::to_string_pretty(&json).unwrap_or_else(|_| content.to_string())
    } else {
        content.to_string()
    };

    frame.render_widget(Paragraph::new(display_content).block(block).wrap(Wrap { trim: true }), area);
}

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

