//! What every backend's history reader shares: a conversation's title from
//! the prompts it recorded ([`title`]), and the instants transcripts write
//! ([`time`]). Pure: text in, values out.

mod time;
mod title;

pub use time::parse_instant;
pub use title::{SessionTitle, TITLE_MAX, session_title_from};
