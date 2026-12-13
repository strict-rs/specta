//! Consumer-owned registry for `just x <name>` commands.

/// Build this repository's intentionally empty extension registry.
///
/// # Errors
///
/// Returns a typed registration error if the controlled `x` router metadata
/// is invalid.
#[allow(clippy::single_call_fn, reason = "Keep the repository extension catalog separate from the guarded process entry point.")]
pub fn commands() -> template_stask::RegistryResult<()> {
    template_stask::empty_registry("rust-template extensions")
}
