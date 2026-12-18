//! What the widget decides, apart from what it draws. A port of the non-WPF files in src/,
//! checked against recordings of the original in rust/app-cases.

pub mod chat_tab;
mod date;
pub mod files;
pub mod json;
pub mod sessions;
pub mod settings;
pub mod state;
pub mod text;
pub mod transitions;
pub mod ui;
pub mod usage;
pub mod verbs;
pub mod windows;

/// Input the original refuses with an exception.
#[derive(Debug, PartialEq, Eq)]
pub struct Invalid;

impl From<std::io::Error> for Invalid {
    fn from(_: std::io::Error) -> Self {
        Invalid
    }
}
