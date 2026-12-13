//! Collect user-facing types automatically while keeping internal metrics private.

use specta::Type;
use specta_typescript::Typescript;

/// Author of a post.
#[derive(Debug, Type)]
pub struct User {
    /// Stable user identifier.
    pub id: String,
    /// Display name.
    pub name: String,
}

/// Published post with its author and comments.
#[derive(Debug, Type)]
pub struct Post {
    /// Stable post identifier.
    pub id: String,
    /// Author of the post.
    pub author: User,
    /// Comments in display order.
    pub comments: Vec<Comment>,
}

/// A reader's comment.
#[derive(Debug, Type)]
pub struct Comment {
    /// Text left by the reader.
    pub body: String,
}

/// This type derives `Type` but opts out of `specta::collect()`.
#[derive(Debug, Clone, Copy, Type)]
#[specta(collect = false)]
pub struct InternalMetrics {
    /// Server latency in milliseconds.
    pub latency_ms: u64,
}

fn main() -> Result<(), specta_typescript::Error> {
    let output = Typescript::default().export(&specta::collect(), specta_serde::Format)?;

    println!("{output}");

    Ok(())
}
