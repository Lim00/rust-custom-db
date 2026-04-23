use std::fmt;
use std::io;

/// DB 전용 에러 열거형
#[derive(Debug)]
pub enum DbError {
    Io(io::Error),
    CorruptLog(String),
    NotFound,
}

impl fmt::Display for DbError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DbError::Io(e) => write!(f, "IO error: {}", e),
            DbError::CorruptLog(s) => write!(f, "Corrupt WAL: {}", s),
            DbError::NotFound => write!(f, "Key not found"),
        }
    }
}

impl From<io::Error> for DbError {
    fn from(e: io::Error) -> Self {
        DbError::Io(e)
    }
}

impl std::error::Error for DbError {}
