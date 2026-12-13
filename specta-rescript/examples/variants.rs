//! Map unit and data-carrying Rust variants to ReScript.

use specta::{Type, Types};

/// Example showcasing ReScript's enum/variant representation.
///
/// ReScript has two distinct enum representations:
/// - **Polymorphic variants** `[ #A | #B ]` — for all-unit enums (no data)
/// - **Regular variants** `| A | B(t)` — for enums with data-carrying variants
///
/// specta-rescript automatically picks the right representation.

// ── Polymorphic variants (all unit) ─────────────────────────────────────────

/// All unit variants -> `[ #Active | #Inactive | #Suspended ]`
/// Perfect for string-like status types.
#[derive(Type, serde::Serialize, serde::Deserialize)]
enum Status {
    Active,
    Inactive,
    Suspended,
}

/// HTTP methods
#[derive(Type, serde::Serialize, serde::Deserialize)]
enum HttpMethod {
    Get,
    Post,
    Put,
    Patch,
    Delete,
    Head,
    Options,
}

/// Log levels
#[derive(Type, serde::Serialize, serde::Deserialize)]
enum LogLevel {
    Trace,
    Debug,
    Info,
    Warn,
    Error,
    Fatal,
}

// ── Regular variants (data-carrying) ────────────────────────────────────────

/// Single unnamed field variants
#[derive(Type, serde::Serialize, serde::Deserialize)]
enum Notification {
    Email(String),
    Sms(String),
    Push(String),
}

/// Multi-field tuple variants
#[derive(Type, serde::Serialize, serde::Deserialize)]
enum Coordinate {
    TwoD(f64, f64),
    ThreeD(f64, f64, f64),
}

/// Named-field variants generate auxiliary record types
#[derive(Type, serde::Serialize, serde::Deserialize)]
enum Shape {
    /// Unit variant — no data
    None,
    /// Tuple variant — inline types
    Circle(f64),
    /// Tuple variant — multiple fields become a tuple payload
    Rect(f64, f64),
    /// Named fields — generates `shapeLineFields` record type
    Line { x1: f64, y1: f64, x2: f64, y2: f64 },
}

/// Mixed enum: unit + data variants
#[derive(Type, serde::Serialize, serde::Deserialize)]
enum ApiError {
    /// Simple variant — no payload
    NotFound,
    Unauthorized,
    /// Data variants with context
    BadRequest(String),
    InternalError {
        message: String,
        code: u32,
    },
    RateLimit {
        retry_after_secs: u32,
    },
}

/// Referencing other types in variants
#[derive(Type, serde::Serialize, serde::Deserialize)]
struct Point {
    x: f64,
    y: f64,
}

#[derive(Type, serde::Serialize, serde::Deserialize)]
enum DrawCommand {
    MoveTo(Point),
    LineTo(Point),
    CurveTo {
        control1: Point,
        control2: Point,
        end: Point,
    },
    Close,
}

/// Build the named declarations shared by the executable and its export test.
fn types() -> Types {
    Types::default()
        .register::<Status>()
        .register::<HttpMethod>()
        .register::<LogLevel>()
        .register::<Notification>()
        .register::<Coordinate>()
        .register::<Shape>()
        .register::<ApiError>()
        .register::<Point>()
        .register::<DrawCommand>()
}

#[cfg(test)]
mod tests;

/// The generated declarations checked by the ReScript compiler.
const OUTPUT: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/examples/generated/Variants.res"
);

/// Use the same exporter for generation and comparison.
fn exporter() -> specta_rescript::ReScript {
    specta_rescript::ReScript::default().without_serde()
}

#[cfg(not(test))]
fn main() -> Result<(), specta_rescript::Error> {
    println!("Variants Example - Enum patterns in ReScript");
    println!("{}", "=".repeat(60));

    let types = types();

    let rescript = exporter();
    let output = rescript.export(&types)?;

    println!("Generated ReScript code:\n");
    println!("{}", output);

    rescript.export_to(OUTPUT, &types)?;
    println!("Variants exported to Variants.res");

    println!("\nKey Features Demonstrated:");
    println!("• All-unit enums -> polymorphic variants [ #A | #B ]");
    println!("• Single-field variants -> VariantName(type)");
    println!("• Multi-field tuple variants -> VariantName(t1, t2)");
    println!("• Named-field variants -> auxiliary record types + VariantName(recordType)");
    println!("• Mixed enums -> regular variants throughout");
    println!("• References to other named types in variants");
    Ok(())
}
