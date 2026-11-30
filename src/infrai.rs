use reqwest::{header, Method, StatusCode};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::env;
use std::time::Duration;
use thiserror::Error;
use tokio::time::sleep;

const BASE_URL: &str = "https://api.infrai.cc";
const MAX_RETRIES: usize = 3;

#[derive(Debug, Clone)]
pub struct InfraiClient {
    http: reqwest::Client,
    api_key: String,
}

#[derive(Debug, Deserialize)]
struct Envelope<T> {
    ok: bool,
    data: Option<T>,
    error: Option<InfraiErrorBody>,
    metadata: Option<Value>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct InfraiErrorBody {
    pub code: String,
    #[serde(flatten)]
    pub extra: Value,
}

#[derive(Debug, Error)]
pub enum InfraiError {
    #[error("missing INFRAI_API_KEY")]
    MissingApiKey,
    #[error("http error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("api error {code} (status {status})")]
    Api { code: String, status: u16, body: InfraiErrorBody },
    #[error("invalid response envelope")]
    InvalidEnvelope,
}

#[derive(Debug, Deserialize)]
pub struct FlagValueData {
    #[serde(default)]
    pub value: Option<Value>,
    #[serde(default)]
    pub default_value: Option<Value>,
}

#[derive(Debug, Deserialize)]
pub struct AuthUserData {
    pub id: String,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub metadata: Option<Value>,
}

impl InfraiClient {
    pub fn from_env() -> Result<Self, InfraiError> {
        let api_key = env::var("INFRAI_API_KEY").map_err(|_| InfraiError::MissingApiKey)?;
        Ok(Self::new(api_key))
    }

    pub fn new(api_key: String) -> Self {
        Self {
            http: reqwest::Client::builder()
                .timeout(Duration::from_secs(20))
                .build()
                .expect("reqwest client"),
            api_key,
        }
    }

    async fn call<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> Result<T, InfraiError> {
        let url = format!("{BASE_URL}{path}");
        let mut attempt = 0usize;

        loop {
            let mut request = self
                .http
                .request(method.clone(), &url)
                .header(header::AUTHORIZATION, format!("Bearer {}", self.api_key));

            if let Some(payload) = &body {
                request = request.json(payload);
            }

            let response = request.send().await?;
            let status = response.status();
            let retry_after = response
                .headers()
                .get(header::RETRY_AFTER)
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.parse::<u64>().ok());

            let envelope: Envelope<T> = response.json().await?;

            if !envelope.ok {
                let error = envelope.error.ok_or(InfraiError::InvalidEnvelope)?;
                if status == StatusCode::TOO_MANY_REQUESTS && attempt < MAX_RETRIES {
                    let wait_secs = retry_after.unwrap_or_else(|| 1u64 << attempt);
                    attempt += 1;
                    sleep(Duration::from_secs(wait_secs)).await;
                    continue;
                }

                return Err(InfraiError::Api {
                    code: error.code.clone(),
                    status: status.as_u16(),
                    body: error,
                });
            }

            return envelope.data.ok_or(InfraiError::InvalidEnvelope);
        }
    }

    pub async fn flag_value(&self, key: &str) -> Result<FlagValueData, InfraiError> {
        self.call(Method::GET, &format!("/v1/flags/get_value/{key}"), None)
            .await
    }

    pub async fn user_get(&self, user_id: &str) -> Result<AuthUserData, InfraiError> {
        self.call(Method::GET, &format!("/v1/auth/user/get/{user_id}"), None)
            .await
    }

    pub async fn error_message(&self, message: ErrorMessage<'_>) -> Result<Value, InfraiError> {
        self.call(Method::POST, "/v1/errors/message", Some(serde_json::to_value(message).expect("serialize")))
            .await
    }
}

#[derive(Debug, Serialize)]
pub struct ErrorMessage<'a> {
    #[serde(rename = "text")]
    pub message: &'a str,
}

#[cfg(test)]
mod tests {
    use super::ErrorMessage;

    #[test]
    fn error_message_serializes_required_text_field() {
        let payload = serde_json::to_value(ErrorMessage { message: "build failed" }).unwrap();
        assert_eq!(payload, serde_json::json!({"text": "build failed"}));
    }
}

pub struct FlagsApi<'a> {
    client: &'a InfraiClient,
}

impl<'a> FlagsApi<'a> {
    pub async fn get_value(&self, key: &str) -> Result<FlagValueData, InfraiError> {
        self.client.flag_value(key).await
    }
}

pub struct AuthUserApi<'a> {
    client: &'a InfraiClient,
}

impl<'a> AuthUserApi<'a> {
    pub async fn get(&self, user_id: &str) -> Result<AuthUserData, InfraiError> {
        self.client.user_get(user_id).await
    }
}

pub struct ErrorsApi<'a> {
    client: &'a InfraiClient,
}

impl<'a> ErrorsApi<'a> {
    pub async fn message(&self, message: ErrorMessage<'_>) -> Result<Value, InfraiError> {
        self.client.error_message(message).await
    }
}

pub struct InfraiFacade<'a> {
    pub flags: FlagsApi<'a>,
    pub auth_user: AuthUserApi<'a>,
    pub errors: ErrorsApi<'a>,
}

impl InfraiClient {
    pub fn facade(&self) -> InfraiFacade<'_> {
        InfraiFacade {
            flags: FlagsApi { client: self },
            auth_user: AuthUserApi { client: self },
            errors: ErrorsApi { client: self },
        }
    }
}

pub async fn demo_flag_call(client: &InfraiClient, key: &str) -> Result<FlagValueData, InfraiError> {
    let infrai = client.facade();
    infrai.flags.get_value(key).await
}
