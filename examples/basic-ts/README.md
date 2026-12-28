# example-basic-ts

Run `cargo run -p example-basic-ts` from the workspace root to print TypeScript declarations for a blog post, its author, and its status.

Compare [the Rust declarations](src/main.rs) with the output. The `email_address` field becomes `emailAddress`, and the `InReview` variant becomes `"inReview"`. The exporter applies these Serde names because the example passes `specta_serde::Format`.
