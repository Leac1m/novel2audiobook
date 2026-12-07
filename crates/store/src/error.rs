use n2a_core::ErrorCode;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("database migration failed: {0}")]
    Migration(#[from] rusqlite_migration::Error),
    #[error("file error: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid stored data: {0}")]
    Json(#[from] serde_json::Error),
    #[error("{0} was not found")]
    NotFound(String),
    #[error("book {0} already has an active job")]
    ActiveJobExists(String),
    #[error("{0}")]
    InvalidData(String),
    #[error("the store lock was poisoned by a panic in another thread")]
    Poisoned,
}

impl StoreError {
    pub fn code(&self) -> ErrorCode {
        match self {
            StoreError::NotFound(_) => ErrorCode::BookNotFound,
            StoreError::ActiveJobExists(_) => ErrorCode::JobInvalidState,
            StoreError::Io(_) => ErrorCode::OutputNotWritable,
            _ => ErrorCode::DatabaseError,
        }
    }
}

pub type Result<T> = std::result::Result<T, StoreError>;
