use rust_devtools_ab_split_service::bucket_service::{router, AppState};
use rust_devtools_ab_split_service::infrai::InfraiClient;
use std::net::SocketAddr;
use std::sync::Arc;
use tracing::info;

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt::init();

    let infrai = Arc::new(InfraiClient::from_env().expect("INFRAI_API_KEY must be set"));
    let app = router(AppState { infrai });
    let addr = SocketAddr::from(([127, 0, 0, 1], 3000));

    info!(%addr, "listening");
    let listener = tokio::net::TcpListener::bind(addr).await.expect("bind listener");
    axum::serve(listener, app).await.expect("serve app");
}
