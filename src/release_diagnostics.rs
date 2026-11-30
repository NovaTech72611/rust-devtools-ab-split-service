use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildEvent {
    pub build_id: Uuid,
    pub user_id: String,
    pub commit_sha: String,
    pub branch: String,
    pub duration_ms: u64,
    pub status: BuildStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BuildStatus {
    Passed,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReleaseOperation {
    pub release_id: Uuid,
    pub environment: String,
    pub requested_by: String,
    pub build: BuildEvent,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ReleaseBucket {
    Control,
    Candidate,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DeveloperDiagnostics {
    pub summary: String,
    pub can_release: bool,
    pub needs_attention: bool,
}

pub fn diagnostics_for(operation: &ReleaseOperation, bucket: ReleaseBucket) -> DeveloperDiagnostics {
    match (&operation.build.status, bucket) {
        (BuildStatus::Passed, ReleaseBucket::Control) => DeveloperDiagnostics {
            summary: format!(
                "build {} passed on {}; keep control rollout",
                operation.build.commit_sha, operation.environment
            ),
            can_release: true,
            needs_attention: false,
        },
        (BuildStatus::Passed, ReleaseBucket::Candidate) => DeveloperDiagnostics {
            summary: format!(
                "build {} passed on {}; release candidate cohort",
                operation.build.commit_sha, operation.environment
            ),
            can_release: true,
            needs_attention: false,
        },
        (BuildStatus::Failed, _) => DeveloperDiagnostics {
            summary: format!(
                "build {} failed on {}; hold release and inspect logs",
                operation.build.commit_sha, operation.environment
            ),
            can_release: false,
            needs_attention: true,
        },
    }
}
