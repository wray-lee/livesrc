use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    UnsupportedInput,
    RoomNotFound,
    CredentialsRequired,
    CredentialsInvalid,
    NetworkUnreachable,
    RateLimited,
    PlatformChanged,
    RegionRestricted,
    NoMatch,
}

#[derive(Debug, Error)]
pub enum Error {
    #[error("unsupported input: {0}")]
    UnsupportedInput(String),
    #[error("room not found: {0}")]
    RoomNotFound(String),
    #[error("credentials required: {0}")]
    CredentialsRequired(String),
    #[error("credentials invalid: {0}")]
    CredentialsInvalid(String),
    #[error("network unreachable: {0}")]
    NetworkUnreachable(String),
    #[error("rate limited by platform: {0}")]
    RateLimited(String),
    #[error("platform changed at {step}: {detail}")]
    PlatformChanged { step: &'static str, detail: String },
    #[error("region restricted: {0}")]
    RegionRestricted(String),
    /// Selection filter matched no stream (e.g. requested quality/format absent).
    #[error("no matching stream: {0}")]
    NoMatch(String),
}

impl Error {
    pub fn category(&self) -> Category {
        match self {
            Error::UnsupportedInput(_) => Category::UnsupportedInput,
            Error::RoomNotFound(_) => Category::RoomNotFound,
            Error::CredentialsRequired(_) => Category::CredentialsRequired,
            Error::CredentialsInvalid(_) => Category::CredentialsInvalid,
            Error::NetworkUnreachable(_) => Category::NetworkUnreachable,
            Error::RateLimited(_) => Category::RateLimited,
            Error::PlatformChanged { .. } => Category::PlatformChanged,
            Error::RegionRestricted(_) => Category::RegionRestricted,
            Error::NoMatch(_) => Category::NoMatch,
        }
    }
    pub fn platform_changed(step: &'static str, detail: impl Into<String>) -> Self {
        Error::PlatformChanged {
            step,
            detail: detail.into(),
        }
    }
}
