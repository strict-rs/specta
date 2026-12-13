//! Export parameterized Rust records and variants to ReScript.

use specta::{Type, Types};

/// Example showcasing generic types in ReScript.
///
/// ReScript generic type parameters use apostrophe-prefixed lowercase names:
/// `type myType<'a, 'b> = ...`
/// Rust's `T`, `E`, `K`, `V` become `'t`, `'e`, `'k`, `'v`.

/// Single type parameter
#[derive(Type, serde::Serialize, serde::Deserialize)]
struct Wrapper<T> {
    value: T,
}

/// Multiple type parameters
#[derive(Type, serde::Serialize, serde::Deserialize)]
struct Pair<A, B> {
    first: A,
    second: B,
}

/// Generic with multiple type parameters — common API response pattern
#[derive(Type, serde::Serialize, serde::Deserialize)]
struct ApiResponse<T, E> {
    data: Option<T>,
    error: Option<E>,
    status_code: u32,
    request_id: String,
}

/// Paginated response — common pattern in APIs
#[derive(Type, serde::Serialize, serde::Deserialize)]
struct Page<T> {
    items: Vec<T>,
    total: u32,
    page: u32,
    page_size: u32,
    has_next: bool,
    has_prev: bool,
}

/// Generic enum (non-Result shape)
#[derive(Type, serde::Serialize, serde::Deserialize)]
enum Container<T> {
    Empty,
    Single(T),
    Multiple(Vec<T>),
}

/// Generic struct referencing another generic struct
#[derive(Type, serde::Serialize, serde::Deserialize)]
struct CachedValue<T> {
    inner: Wrapper<T>,
    cached_at: String,
    ttl_secs: Option<u32>,
}

/// Concrete types used with generics
#[derive(Type, serde::Serialize, serde::Deserialize)]
struct Article {
    id: u32,
    title: String,
    content: String,
    author_id: u32,
}

#[derive(Type, serde::Serialize, serde::Deserialize)]
struct ValidationError {
    field: String,
    message: String,
}

/// Build the named declarations shared by the executable and its export test.
fn types() -> Types {
    // Register with concrete type arguments so all referenced types are included
    Types::default()
        .register::<Wrapper<String>>()
        .register::<Pair<String, i32>>()
        .register::<ApiResponse<Article, ValidationError>>()
        .register::<Page<Article>>()
        .register::<Container<String>>()
        .register::<CachedValue<Article>>()
        .register::<Article>()
        .register::<ValidationError>()
}

#[cfg(test)]
mod tests;

/// The generated declarations checked by the ReScript compiler.
const OUTPUT: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/examples/generated/Generics.res"
);

/// Use the same exporter for generation and comparison.
fn exporter() -> specta_rescript::ReScript {
    specta_rescript::ReScript::default().without_serde()
}

#[cfg(not(test))]
fn main() -> Result<(), specta_rescript::Error> {
    println!("Generics Example - Generic types in ReScript");
    println!("{}", "=".repeat(60));

    let types = types();

    let rescript = exporter();
    let output = rescript.export(&types)?;

    println!("Generated ReScript code:\n");
    println!("{}", output);

    rescript.export_to(OUTPUT, &types)?;
    println!("Generics exported to Generics.res");

    println!("\nKey Features Demonstrated:");
    println!("• Generic type parameters: Rust T -> ReScript 'a");
    println!("• Multiple type parameters: <A, B> -> <'a, 'b>");
    println!("• Generic structs with option<'a> and array<'a> fields");
    println!("• Generic enums with data variants");
    println!("• Nested generic types (CachedValue<T> wrapping Wrapper<T>)");
    println!("• Common API patterns (Page<T>, ApiResponse<T, E>)");
    Ok(())
}
