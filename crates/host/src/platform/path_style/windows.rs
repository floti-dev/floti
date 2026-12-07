//! Paths on Windows.

use super::PathSpelling;
use crate::agent::rules::PathStyle;

/// The Windows implementation.
#[derive(Debug, Clone, Copy, Default)]
pub struct Native;

impl PathSpelling for Native {
    fn style(&self) -> PathStyle {
        PathStyle::Windows
    }
}
