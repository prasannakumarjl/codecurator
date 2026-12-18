//! Findings reported by Curator.

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    /// For information; never fails `check`.
    Info,
    /// Fails `check`.
    Warning,
    /// Fails `check` and `organise`.
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Finding {
    pub severity: Severity,
    /// Stable machine-readable code: `hoist`, `unsafe-move`, `cycle`, `flow`, `parse-error`, `verify-failed`.
    pub code: String,
    /// Component or hook the finding is about, when it is not about the whole file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub component: Option<String>,
    pub message: String,
}

impl Finding {
    pub fn file(severity: Severity, code: &str, message: impl Into<String>) -> Self {
        Finding {
            severity,
            code: code.into(),
            component: None,
            message: message.into(),
        }
    }

    pub fn component(name: &str, severity: Severity, code: &str, message: impl Into<String>) -> Self {
        Finding {
            severity,
            code: code.into(),
            component: Some(name.into()),
            message: message.into(),
        }
    }
}
