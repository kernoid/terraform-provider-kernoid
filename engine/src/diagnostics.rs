// SPDX-License-Identifier: MIT
//! What a provider tells the person: errors and warnings, and where in the configuration they belong.

use std::fmt;

use kernoid_codec::protobuf::Writer;

use crate::provider::State;

/// One step of a [`Path`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    Attribute(String),
    Key(String),
    Index(i64),
}

/// The way to an attribute. Elements of sets have none: a path ends at the set.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Path(pub Vec<Step>);

impl Path {
    pub fn attribute(name: impl Into<String>) -> Self {
        Path::default().then(Step::Attribute(name.into()))
    }

    pub fn then(&self, step: Step) -> Self {
        let mut steps = self.0.clone();
        steps.push(step);
        Path(steps)
    }

    pub(crate) fn write(&self, out: &mut Writer) {
        for step in &self.0 {
            out.message(1, |out| match step {
                Step::Attribute(name) => out.string(1, name),
                Step::Key(key) => out.string(2, key),
                Step::Index(index) => out.int(3, *index),
            });
        }
    }
}

/// An error or a warning. Its texts are shown and logged: never put a secret in them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub is_error: bool,
    pub summary: String,
    pub detail: String,
    pub path: Option<Path>,
}

impl Diagnostic {
    pub fn error(summary: impl Into<String>, detail: impl Into<String>) -> Self {
        Self { is_error: true, summary: summary.into(), detail: detail.into(), path: None }
    }

    pub fn warning(summary: impl Into<String>, detail: impl Into<String>) -> Self {
        Self { is_error: false, ..Self::error(summary, detail) }
    }

    /// Points at an attribute: OpenTofu shows its line.
    pub fn at(mut self, path: Path) -> Self {
        self.path = Some(path);
        self
    }

    pub(crate) fn write(&self, field: u32, out: &mut Writer) {
        out.message(field, |out| {
            out.uint(1, if self.is_error { 1 } else { 2 });
            out.string(2, &self.summary);
            out.string(3, &self.detail);
            if let Some(path) = &self.path {
                out.message(4, |out| path.write(out));
            }
        });
    }
}

/// Why an operation failed: one diagnostic or more, and what exists nevertheless.
#[derive(Debug, Clone, Default)]
pub struct Error {
    pub diagnostics: Vec<Diagnostic>,
    pub(crate) state: Option<Box<State>>,
}

impl Error {
    pub fn new(summary: impl Into<String>, detail: impl Into<String>) -> Self {
        Diagnostic::error(summary, detail).into()
    }

    /// The state to save although the operation failed – a `create` that made the object and then failed must hand it
    /// over, or nobody knows of it. OpenTofu marks a new object as tainted and replaces it next time. Without it, a
    /// failed `create` saves nothing and a failed `update` the state before.
    pub fn with_state(mut self, state: State) -> Self {
        self.state = Some(Box::new(state));
        self
    }
}

impl From<Diagnostic> for Error {
    fn from(diagnostic: Diagnostic) -> Self {
        vec![diagnostic].into()
    }
}

impl From<Vec<Diagnostic>> for Error {
    fn from(diagnostics: Vec<Diagnostic>) -> Self {
        Self { diagnostics, state: None }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut separator = "";
        for diagnostic in &self.diagnostics {
            write!(f, "{separator}{}: {}", diagnostic.summary, diagnostic.detail)?;
            separator = "; ";
        }
        Ok(())
    }
}

impl std::error::Error for Error {}
