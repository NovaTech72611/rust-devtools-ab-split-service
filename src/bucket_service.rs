use crate::infrai::{demo_flag_call, InfraiClient, InfraiError};
use crate::release_diagnostics::{diagnostics_for, BuildStatus, DeveloperDiagnostics, ReleaseBucket, ReleaseOperation};
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::{routing::post, Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::Arc;
use thiserror::Error;

#[derive(Clone)]
pub struct AppState {
    pub infrai: Arc<InfraiClient>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct ReleaseGateRequest {
    pub flag_key: String,
    pub operation: ReleaseOperation,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ReleaseGateResponse {
    pub resolved_user_id: String,
    pub bucket: ReleaseBucket,
    pub diagnostics: DeveloperDiagnostics,
}

#[derive(Debug, Error)]
pub enum ServiceError {
    #[error("invalid release request: build failed")]
    BuildFailed,
    #[error("upstream api error")]
    Upstream(#[from] InfraiError),
}

impl IntoResponse for ServiceError {
    fn into_response(self) -> Response {
        match self {
            ServiceError::BuildFailed => (
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(serde_json::json!({"error": "build_failed"})),
            )
                .into_response(),
            ServiceError::Upstream(_) => (
                StatusCode::BAD_GATEWAY,
                Json(serde_json::json!({"error": "upstream_error"})),
            )
                .into_response(),
        }
    }
}

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/release-gates/assign", post(assign_release_gate))
        .with_state(state)
}

pub async fn assign_release_gate(
    State(state): State<AppState>,
    Json(request): Json<ReleaseGateRequest>,
) -> Result<Json<ReleaseGateResponse>, ServiceError> {
    let response = decide_release_gate(&state.infrai, request).await?;
    Ok(Json(response))
}

pub async fn decide_release_gate(
    infrai: &InfraiClient,
    request: ReleaseGateRequest,
) -> Result<ReleaseGateResponse, ServiceError> {
    let user = infrai.user_get(&request.operation.requested_by).await?;
    let flag = demo_flag_call(infrai, &request.flag_key).await?;

    let percentage = rollout_percentage(flag.value.as_ref().or(flag.default_value.as_ref()));
    let bucket = stable_bucket(&user.id, &request.flag_key, percentage);
    let diagnostics = diagnostics_for(&request.operation, bucket.clone());

    if matches!(request.operation.build.status, BuildStatus::Failed) {
        let _ = infrai
            .error_message(crate::infrai::ErrorMessage {
                message: &diagnostics.summary,
            })
            .await?;
        return Err(ServiceError::BuildFailed);
    }

    Ok(ReleaseGateResponse {
        resolved_user_id: user.id,
        bucket,
        diagnostics,
    })
}

fn rollout_percentage(value: Option<&Value>) -> u8 {
    match value {
        Some(Value::Number(n)) => n.as_u64().unwrap_or(0).min(100) as u8,
        Some(Value::Object(map)) => map
            .get("percentage")
            .and_then(|v| v.as_u64())
            .unwrap_or(0)
            .min(100) as u8,
        _ => 0,
    }
}

pub fn stable_bucket(user_id: &str, flag_key: &str, percentage: u8) -> ReleaseBucket {
    let mut hasher = DefaultHasher::new();
    user_id.hash(&mut hasher);
    flag_key.hash(&mut hasher);
    let slot = (hasher.finish() % 100) as u8;
    if slot < percentage {
        ReleaseBucket::Candidate
    } else {
        ReleaseBucket::Control
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::release_diagnostics::{BuildEvent, BuildStatus, ReleaseOperation};
    use uuid::Uuid;

    #[test]
    fn keeps_bucket_stable_for_same_user_and_flag() {
        let first = stable_bucket("user_42", "cli-release-cohort", 30);
        let second = stable_bucket("user_42", "cli-release-cohort", 30);
        assert_eq!(first, second);
    }

    #[test]
    fn failed_build_blocks_release_with_attention() {
        let operation = ReleaseOperation {
            release_id: Uuid::nil(),
            environment: "prod".to_string(),
            requested_by: "user_42".to_string(),
            build: BuildEvent {
                build_id: Uuid::nil(),
                user_id: "user_42".to_string(),
                commit_sha: "abc1234".to_string(),
                branch: "main".to_string(),
                duration_ms: 18_000,
                status: BuildStatus::Failed,
            },
        };

        let diagnostics = diagnostics_for(&operation, ReleaseBucket::Candidate);
        assert_eq!(diagnostics.can_release, false);
        assert_eq!(diagnostics.needs_attention, true);
        assert_eq!(
            diagnostics.summary,
            "build abc1234 failed on prod; hold release and inspect logs"
        );
    }
}
