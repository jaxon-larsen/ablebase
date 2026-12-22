use crate::Error;
use serde::{Deserialize, Serialize};
use serde_json::Value;
pub const SCHEMA_VERSION: i64 = 3;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub schema_version: i64,
    #[serde(default)]
    pub id: Option<String>,
    pub command: String,
    #[serde(default)]
    pub params: Value,
}

#[derive(Debug, Serialize)]
pub struct Response {
    pub schema_version: i64,
    pub id: Option<String>,
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<ErrorBody>,
}

#[derive(Debug, Serialize)]
pub struct ErrorBody {
    pub code: String,
    pub message: String,
    pub details: Value,
}

impl Response {
    pub fn ok(id: Option<String>, result: Value) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            id,
            ok: true,
            result: Some(result),
            error: None,
        }
    }

    pub fn err(id: Option<String>, e: &Error) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            id,
            ok: false,
            result: None,
            error: Some(ErrorBody {
                code: e.code().into(),
                message: e.to_string(),
                details: e.details(),
            }),
        }
    }

    /// Shared envelope + process exit code for CLI / JSON hosts.
    pub fn from_result(id: Option<String>, res: std::result::Result<Value, Error>) -> (Self, i32) {
        match res {
            Ok(v) => (Self::ok(id, v), 0),
            Err(e) => {
                let code = e.exit_code();
                (Self::err(id, &e), code)
            }
        }
    }
}
