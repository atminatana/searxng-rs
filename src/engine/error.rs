/// Errors an engine can raise. Port of `searx/exceptions.py`.
#[derive(Debug, Clone, thiserror::Error)]
pub enum EngineError {
    #[error("HTTP error {0}")]
    Http(u16),
    #[error("CAPTCHA required")]
    Captcha,
    #[error("Cloudflare CAPTCHA required")]
    CloudflareCaptcha,
    #[error("Access denied")]
    AccessDenied,
    #[error("Too many requests")]
    TooManyRequests,
    #[error("engine returned no results")]
    NoResults,
    #[error("pagination is not supported")]
    PaginationUnsupported,
    #[error("engine suspended: {reason}; {remaining_secs}s left")]
    Suspended { reason: String, remaining_secs: u64 },
    #[error("rate limited: next request to this engine allowed in {0:.1}s")]
    RateLimited(f32),
    #[error("request timeout")]
    Timeout,
    #[error("request error: {0}")]
    Request(String),
    #[error("parse error: {0}")]
    Parse(String),
}

impl EngineError {
    /// Match a HTTP status code to a typed error (like SearXNG's
    /// `raise_for_httperror`).
    pub fn from_status(status: u16) -> Option<EngineError> {
        match status {
            402 | 403 => Some(EngineError::AccessDenied),
            429 => Some(EngineError::TooManyRequests),
            401 => Some(EngineError::Http(401)),
            200..=399 => None,
            404 => Some(EngineError::NoResults),
            500..=599 => Some(EngineError::Http(status)),
            _ => Some(EngineError::Http(status)),
        }
    }
}
