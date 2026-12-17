//! Codex's catalog and version, kept as every agent's is
//! ([`crate::agent::catalogs`]): `codex debug models`, read off the caller's
//! thread and kept per executable and the file it runs.

pub use crate::agent::catalogs::RETRY_AFTER;

/// Codex's catalogs.
pub type Catalogs = crate::agent::catalogs::Catalogs<super::models::Catalog>;
