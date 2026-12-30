use crate::{Types, datatype::DataType};

pub(crate) mod impls;
mod legacy_impls;
mod macros;

/// Provides runtime type information for a Rust type.
///
/// Exporters call this trait to build a [`DataType`] graph and collect any
/// referenced named types into [`Types`]. Prefer deriving this trait with
/// [`#[derive(Type)]`](derive@crate::Type); hand-written implementations must
/// preserve the same invariants as the derive macro.
///
/// # Invariants
///
/// Implementations should register every named dependency they reference in the
/// provided [`Types`] collection. Generic placeholders should only be emitted
/// inside the canonical [`NamedDataType`](crate::datatype::NamedDataType)
/// definition for the declaring type, not as arbitrary top-level results.
///
/// # Reflecting a lock's contents
///
/// With the `std` feature, a [`std::sync::Mutex<T>`] or [`std::sync::RwLock<T>`] has the same wire type as `T`. Reflection uses the type alone. It never constructs a lock, waits for a guard, or requires the `collect` feature.
///
/// ```rust
/// # #[cfg(all(feature = "std", feature = "derive"))]
/// # {
/// use std::sync::{Mutex, RwLock};
/// use specta::{Type, Types, datatype::{DataType, Fields, NamedReferenceType, Primitive, Reference}};
///
/// #[derive(Type)]
/// struct State {
///     count: Mutex<u32>,
///     ready: RwLock<bool>,
/// }
///
/// // Each inline reference keeps its Rust origin even when the wire type is a primitive.
/// fn payload(mut ty: &DataType) -> &DataType {
///     while let DataType::Reference(Reference::Named(reference)) = ty
///         && let NamedReferenceType::Inline { dt, .. } = &reference.inner
///     {
///         ty = dt;
///     }
///     ty
/// }
///
/// let mut types = Types::default();
/// let state = State::definition(&mut types);
/// let DataType::Reference(Reference::Named(handle)) = state else { return Err("missing State"); };
/// let Some(DataType::Struct(body)) = types.get(&handle).and_then(|ty| ty.ty.as_ref()) else {
///     return Err("missing State body");
/// };
/// let Fields::Named(fields) = &body.fields else { return Err("missing State fields"); };
/// let members: Vec<_> = fields.fields.iter().filter_map(|(name, field)| {
///     Some((name.as_ref(), payload(field.ty.as_ref()?).clone()))
/// }).collect();
/// assert_eq!(members, [("count", Primitive::u32.into()), ("ready", Primitive::bool.into())]);
///
/// // Both lock types also accept an unsized payload.
/// assert_eq!(payload(&Mutex::<str>::definition(&mut types)), &Primitive::str.into());
/// assert_eq!(payload(&RwLock::<str>::definition(&mut types)), &Primitive::str.into());
/// # }
/// # Ok::<(), &'static str>(())
/// ```
#[diagnostic::on_unimplemented(
    message = "the trait `specta::Type` is not implemented for `{Self}`",
    label = "`{Self}` must implement `Type`",
    note = "Depending on your use case, this can be fixed in multiple ways:
 - If your using an type defined in one of your own crates, ensure you have `#[derive(specta::Type)]` on it.
 - If your using a crate with official Specta support, enable the matching feature flag on the `specta` crate.
 - If your using an external crate without Specta support, you may need to wrap your type in a new-type wrapper.
"
)]
pub trait Type {
    /// Returns a [`DataType`] that represents `Self`.
    ///
    /// This may mutate `types` by registering `Self` and any named datatypes
    /// needed by the returned definition.
    fn definition(types: &mut Types) -> DataType;
}
