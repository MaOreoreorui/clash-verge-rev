#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("traffic stats storage I/O failed: {0}")]
    Io(#[from] std::io::Error),
    #[error("traffic stats serialization failed: {0}")]
    Serde(#[from] serde_json::Error),
}

pub type Result<T> = std::result::Result<T, Error>;
