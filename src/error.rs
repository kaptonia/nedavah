//! What an endpoint answers when it does not answer 200.
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::json;

#[derive(Debug)]
pub struct ApiError {
    pub status: StatusCode,
    pub code: &'static str,
    pub message: String,
}

pub type Api<T> = Result<T, ApiError>;

impl ApiError {
    pub fn new(status: u16, code: &'static str, message: impl Into<String>) -> ApiError {
        ApiError { status: StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR), code, message: message.into() }
    }
}

pub fn form(m: impl Into<String>) -> ApiError { ApiError::new(400, "E_FORM", m) }
pub fn auth() -> ApiError { ApiError::new(401, "E_AUTH", "sign in first") }
pub fn forbidden(m: impl Into<String>) -> ApiError { ApiError::new(403, "E_FORBIDDEN", m) }
pub fn missing(m: impl Into<String>) -> ApiError { ApiError::new(404, "E_NOT_FOUND", m) }
pub fn taken(m: impl Into<String>) -> ApiError { ApiError::new(409, "E_TAKEN", m) }
/// A page or a chain that could not be read now. Never means that something is absent.
pub fn unread(m: impl Into<String>) -> ApiError { ApiError::new(503, "E_UNREAD", m) }
pub fn coded(status: u16, code: &'static str) -> ApiError { ApiError::new(status, code, code) }

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.status, Json(json!({"error": {"code": self.code, "message": self.message}}))).into_response()
    }
}

impl From<anyhow::Error> for ApiError {
    fn from(e: anyhow::Error) -> ApiError {
        tracing::error!("{e:#}");
        ApiError::new(500, "E_SERVER", "internal error")
    }
}
impl From<rusqlite::Error> for ApiError {
    fn from(e: rusqlite::Error) -> ApiError { anyhow::Error::from(e).into() }
}
