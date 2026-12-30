use std::collections::BTreeMap;
use std::fmt;

use crate::locale::Catalog;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Severity {
    Error,
    Warning,
}

impl Severity {
    pub fn name(self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Diagnostic {
    pub severity: Severity,
    pub code: String,
    pub key: String,
    #[serde(default)]
    pub args: BTreeMap<String, String>,
    #[serde(default)]
    pub field: Option<String>,
    #[serde(default)]
    pub line: Option<u32>,
    #[serde(default)]
    pub hint: Option<String>,
}

pub type Diagnostics = Vec<Diagnostic>;

impl Diagnostic {
    pub fn error(code: &str, key: &str, field: Option<String>, line: Option<u32>) -> Diagnostic {
        Diagnostic {
            severity: Severity::Error,
            code: code.to_string(),
            key: key.to_string(),
            args: BTreeMap::new(),
            field,
            line,
            hint: None,
        }
    }

    pub fn warning(code: &str, key: &str, field: Option<String>, line: Option<u32>) -> Diagnostic {
        Diagnostic {
            severity: Severity::Warning,
            ..Diagnostic::error(code, key, field, line)
        }
    }

    pub fn with(mut self, name: &str, value: impl std::fmt::Display) -> Diagnostic {
        self.args.insert(name.to_string(), value.to_string());
        self
    }

    pub fn hinted(mut self, hint: &str) -> Diagnostic {
        self.hint = Some(hint.to_string());
        self
    }

    pub fn message(&self, catalog: &Catalog) -> String {
        catalog.format(&self.key, &self.args)
    }

    pub fn render(&self, catalog: &Catalog, source: &str) -> String {
        let message = self.message(catalog);
        let place = match (&self.line, &self.field) {
            (Some(line), Some(field)) => format!("{source}:{line}: {field}: "),
            (Some(line), None) => format!("{source}:{line}: "),
            (None, Some(field)) => format!("{source}: {field}: "),
            (None, None) => format!("{source}: "),
        };
        let hint = match &self.hint {
            Some(hint) => format!(" {}", catalog.text(hint)),
            None => String::new(),
        };
        format!(
            "{place}{severity}: {message} [{code}]{hint}",
            severity = self.severity.name(),
            code = self.code
        )
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.severity.name(), self.key)?;
        if let Some(field) = &self.field {
            write!(f, " at {field}")?;
        }
        if let Some(line) = self.line {
            write!(f, " line {line}")?;
        }
        Ok(())
    }
}
