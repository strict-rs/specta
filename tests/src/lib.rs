//! Public commands reflected from the integration test crate.
//!
//! The two functions share a Rust name. A helper exported at the crate root would collide, and a crate-private helper would be inaccessible to the caller.

/// Synchronous account lookup.
pub mod accounts {
    /// Check whether the account ID is nonzero.
    #[specta::specta(rename = "account")]
    pub fn get(id: u32) -> bool {
        id != 0
    }
}

/// Asynchronous message lookup.
pub mod messages {
    /// Return the caller's message with its concrete type.
    #[specta::specta(rename = "message")]
    pub async fn get<T>(body: T) -> T {
        body
    }
}
