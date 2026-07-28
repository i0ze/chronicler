use axum::{extract::State, Json};
use domain::agent::{AgentsSettings, AgentStatus, AgentConfig};
use crate::{AppState, extractor::AdminUser};
use crate::error::ApiResult;
use validator::Validate;
use serde::Serialize;

/// Response containing both agent configurations and their real-time statuses.
#[derive(Serialize)]
pub struct AgentsResponse {
    pub settings: AgentsSettings,
    pub statuses: Vec<AgentStatus>,
}

/// Handler to retrieve current agent configurations and their real-time health.
///
/// Restricted to users with the `Admin` role.
pub async fn get_agents(
    _admin: AdminUser,
    State(state): State<AppState>,
) -> ApiResult<Json<AgentsResponse>> {
    let agents = state.agent_repo.find_all().await?;
    let statuses = state.agent_statuses.iter().map(|r| r.value().clone()).collect();
    
    Ok(Json(AgentsResponse {
        settings: AgentsSettings { agents },
        statuses,
    }))
}

/// Handler to update all agent configurations at once.
/// (Legacy support for TUI's current bulk update mechanism)
pub async fn update_agents(
    _admin: AdminUser,
    State(state): State<AppState>,
    Json(new_settings): Json<AgentsSettings>,
) -> ApiResult<()> {
    new_settings.validate()?;
    
    // In a real DB-backed system, we'd probably have granular CRUD,
    // but to maintain compatibility with the TUI, we'll sync the whole list.
    
    // 1. Get current agents to see what to delete
    let current_agents = state.agent_repo.find_all().await?;
    let new_ids: std::collections::HashSet<_> = new_settings.agents.iter().map(|a| a.id.clone()).collect();
    
    for old in current_agents {
        if !new_ids.contains(&old.id) {
            state.agent_repo.delete(&old.id).await?;
        }
    }
    
    // 2. Save/Update all new agents
    for agent in new_settings.agents {
        state.agent_repo.save(&agent).await?;
    }
    
    Ok(())
}

/// Handler to add or update a single agent.
pub async fn save_agent(
    _admin: AdminUser,
    State(state): State<AppState>,
    Json(agent): Json<AgentConfig>,
) -> ApiResult<()> {
    agent.validate()?;
    state.agent_repo.save(&agent).await?;
    Ok(())
}

/// Handler to delete a single agent.
pub async fn delete_agent(
    _admin: AdminUser,
    State(state): State<AppState>,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> ApiResult<()> {
    state.agent_repo.delete(&id).await?;
    Ok(())
}
