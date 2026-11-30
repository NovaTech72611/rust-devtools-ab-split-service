use rust_devtools_ab_split_service::bucket_service::{stable_bucket, ReleaseGateRequest};
use rust_devtools_ab_split_service::release_diagnostics::{BuildEvent, BuildStatus, ReleaseOperation};
use uuid::Uuid;

fn main() {
    let request = ReleaseGateRequest {
        flag_key: "cli-release-cohort".to_string(),
        operation: ReleaseOperation {
            release_id: Uuid::new_v4(),
            environment: "prod".to_string(),
            requested_by: "dev_user_123".to_string(),
            build: BuildEvent {
                build_id: Uuid::new_v4(),
                user_id: "dev_user_123".to_string(),
                commit_sha: "7f3c2ab".to_string(),
                branch: "main".to_string(),
                duration_ms: 12_400,
                status: BuildStatus::Passed,
            },
        },
    };

    let bucket = stable_bucket(&request.operation.requested_by, &request.flag_key, 25);
    println!("{} -> {:?}", request.operation.requested_by, bucket);
}
