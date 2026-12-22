use serde_json::{json, Value};
use thiserror::Error;

/// CLI / API error with stable machine codes (docs/cli.md).
#[derive(Debug, Error)]
pub enum Error {
    #[error("No unique visible section for {entry}. Use placement.add with a section_id")]
    Placement {
        entry: String,
        sections: Vec<String>,
    },
    #[error("strict PDF fit failed: {pages} pages exceed target {target}")]
    Overflow {
        pages: usize,
        target: usize,
        protected: Vec<String>,
    },
    #[error("unsupported schema_version: {0}. Use schema_version 3 and the current Ablebase CLI")]
    UnsupportedSchema(i64),

    #[error("unknown command: {0}")]
    UnknownCommand(String),

    #[error("invalid params: {0}")]
    InvalidParams(String),

    #[error("not found: {0}")]
    NotFound(String),

    #[error("conflict: {0}")]
    Conflict(String),

    #[error("database error: {0}")]
    Db(#[from] rusqlite::Error),

    #[error("render error: {0}")]
    Render(String),

    #[error("pack error: {0}")]
    Pack(String),

    #[error("{0}")]
    Internal(String),
}

impl Error {
    pub fn code(&self) -> &'static str {
        match self {
            Self::UnsupportedSchema(_) => "unsupported_schema",
            Self::UnknownCommand(_) => "unknown_command",
            Self::InvalidParams(_) | Self::Placement { .. } => "invalid_params",
            Self::NotFound(_) => "not_found",
            Self::Conflict(_) => "conflict",
            Self::Db(_) => "db_error",
            Self::Render(_) => "render_error",
            Self::Overflow { .. } => "page_overflow",
            Self::Pack(_) => "pack_error",
            Self::Internal(_) => "internal",
        }
    }

    pub fn exit_code(&self) -> i32 {
        match self {
            Self::InvalidParams(_)
            | Self::Placement { .. }
            | Self::UnsupportedSchema(_)
            | Self::UnknownCommand(_) => 2,
            Self::NotFound(_) => 3,
            _ => 1,
        }
    }

    /// Prefix the message of caller-facing errors (`InvalidParams` / `NotFound` / `Conflict`)
    /// with `ctx` (e.g. `listings[3]`), preserving the error code. Other errors pass through.
    pub fn with_context(self, ctx: &str) -> Self {
        match self {
            Self::InvalidParams(m) => Self::InvalidParams(format!("{ctx}: {m}")),
            Self::NotFound(m) => Self::NotFound(format!("{ctx}: {m}")),
            Self::Conflict(m) => Self::Conflict(format!("{ctx}: {m}")),
            other => other,
        }
    }

    pub fn details(&self) -> Value {
        if let Self::Placement { entry, sections } = self {
            return json!({"entry_id":entry,"candidate_section_ids":sections});
        }
        if let Self::Overflow {
            pages,
            target,
            protected,
        } = self
        {
            return json!({"page_count":pages,"page_target":target,"overflow_pages":pages.saturating_sub(*target),"protected":protected,"remedy":"Refit or reduce protected content before export."});
        }
        json!({})
    }
}

pub type Result<T> = std::result::Result<T, Error>;

impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Self::Internal(e.to_string())
    }
}
