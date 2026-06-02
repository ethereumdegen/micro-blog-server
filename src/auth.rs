use axum::async_trait;
use axum::extract::FromRequestParts;
use axum::http::header::AUTHORIZATION;
use axum::http::request::Parts;

use crate::error::AppError;
use crate::AppState;

/// Extractor that succeeds only when the request carries a valid
/// `Authorization: Bearer <EXTERNAL_API_KEY>` header.
///
/// Add it as the first argument of any handler that should be protected:
/// `async fn create_post(_: RequireApiKey, ...)`.
pub struct RequireApiKey;

#[async_trait]
impl FromRequestParts<AppState> for RequireApiKey {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let token = parts
            .headers
            .get(AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
            .ok_or(AppError::Unauthorized)?;

        if constant_time_eq(token.as_bytes(), state.api_key.as_bytes()) {
            Ok(RequireApiKey)
        } else {
            Err(AppError::Unauthorized)
        }
    }
}

/// Compare two byte slices without short-circuiting, so that comparison time
/// does not leak how many leading bytes of the secret were guessed correctly.
fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}
