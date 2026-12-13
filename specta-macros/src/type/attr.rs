//! Interpret derive attributes at the container, variant, and field boundaries.

pub(super) use container::ContainerAttr;
pub(super) use field::FieldAttr;
pub(super) use legacy::Scope;
pub(crate) use rustc::{RustCAttr, deprecated_as_tokens};
pub(super) use variant::VariantAttr;

use crate::utils::{AttrExtract as _, Attribute, AttributeValue};
use legacy::migration_hint;

mod container;
mod field;
mod legacy;
mod rustc;
mod variant;

/// Preserve the difference between a missing flag and an explicit opt-out.
fn flag(attribute: Option<Attribute>) -> syn::Result<Option<bool>> {
    attribute
        .as_ref()
        .map(Attribute::parse_bool_or_true)
        .transpose()
}

/// A newtype can ignore a Serde skip while still honoring an explicit Specta skip.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SkipSource {
    /// The reflection model explicitly omits the payload.
    Specta,
    /// Serde would omit the payload in both directions.
    Serde,
}

/// Resolve a skip before generating type bounds, since a skipped payload may
/// have no reflection implementation. Explicit Specta settings take priority.
fn skip_source(attrs: &mut Vec<Attribute>) -> syn::Result<Option<SkipSource>> {
    if let Some(skip) = flag(attrs.extract("specta", "skip"))? {
        return Ok(skip.then_some(SkipSource::Specta));
    }
    Ok(flag(attrs.extract("serde", "skip"))?
        .unwrap_or_default()
        .then_some(SkipSource::Serde))
}

/// Report unknown keys on their source spans, including available migration hints.
pub(super) fn reject_unknown_specta_attrs(attrs: &[Attribute], scope: Scope) -> syn::Result<()> {
    let Some(attr) = attrs.iter().find(|attr| attr.source == "specta") else {
        return Ok(());
    };

    let inner = match attr.value.as_ref() {
        Some(AttributeValue::Attribute { attr: nested, .. }) => nested.first(),
        None | Some(AttributeValue::Lit(_) | AttributeValue::Path(_) | AttributeValue::Expr(_)) => {
            None
        }
    }
    .ok_or_else(|| syn::Error::new(attr.key.span(), "specta: invalid formatted attribute"))?;
    let message = migration_hint(scope, &inner.key.to_string()).unwrap_or_else(|| {
        format!(
            "specta: Found unsupported {} attribute '{}'",
            scope.as_str(),
            inner.key
        )
    });
    Err(syn::Error::new(inner.key.span(), message))
}
