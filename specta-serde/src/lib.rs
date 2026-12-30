//! [Serde](https://serde.rs) support for Specta.
//!
//! # Choosing a mode
//!
//! - Use [`Format`] when serde behavior is symmetric and a single exported shape
//!   should work for both serialization and deserialization.
//! - Use [`PhasesFormat`] when serde behavior differs by direction (for example
//!   deserialize-widening enums, asymmetric conversion attributes, or explicit
//!   [`Phased`] overrides).
//! - Pass [`Phase::Serialize`] or [`Phase::Deserialize`] directly to an exporter when the entire module describes one direction. This also selects the wire types of generic bounds and defaults before rendering.
//!
//! # Inspecting a projection
//!
//! Pass the formatter directly to an exporter when you only need the generated output. To inspect the graph or handle a Serde failure yourself, call [`Format::resolve_types`], [`PhasesFormat::resolve_types`], or [`Phase::resolve_types`]. The [`specta::Format`] implementations use the same operations. The direct methods return [`Error`] so you can match [`Error::kind`] without downcasting. [`Error::declaration`] identifies the source declaration and [`Error::path`] preserves each step within it. Two declarations expanded at one macro invocation can share a name and source location.
//!
//! For example, a service might accept `Request` and send `Response` for the same Rust type. A shared declaration cannot have both names. Inspect the two names in the error, then use the original registry to build separate declarations.
//!
//! ```rust
//! use serde::{Deserialize, Serialize};
//! use specta::{Type, Types};
//! use specta_serde::{ErrorKind, Format, PhasesFormat};
//!
//! #[derive(Type, Serialize, Deserialize)]
//! #[serde(rename(serialize = "Response", deserialize = "Request"))]
//! struct Message {
//!     body: String,
//! }
//!
//! let types = Types::default().register::<Message>();
//! let error = Format.resolve_types(&types).unwrap_err();
//! assert!(matches!(error.kind(), ErrorKind::IncompatibleRename {
//!     serialize: Some(sent), deserialize: Some(received), ..
//! } if sent == "Response" && received == "Request"));
//!
//! let projected = PhasesFormat.resolve_types(&types)?;
//! assert!(projected.iter_unsorted().any(|ty| ty.name == "Request"));
//! assert!(projected.iter_unsorted().any(|ty| ty.name == "Response"));
//! # Ok::<(), specta_serde::Error>(())
//! ```
//!
//! To follow a reference in one direction, use [`select_phase_datatype`] with the projected registry. Its example follows the same root type through both phases.
//!
//! For a failure with several possible causes, inspect [`Error::issue`]. For example, [`ProjectionIssue::NonTrailingOmission`] identifies both the tuple element that can disappear and the one that would shift into its place. [`Error::subject`] borrows the rejected input even when projection had already renamed fields in its working copy.
//!
//! A wire validator checks values before Rust constructs a domain value. For example, a set can read `["a", "a"]` and store one element. Its serialized array contains unique elements. The input graph therefore permits repeated values, while the output graph retains [`specta::datatype::List::unique`]. Use [`specta::datatype::Refinement::Unique`] to require unique scalar values on input as well. In that case the Rust decoder must enforce the same rule.
//!
//! # Field aliases and unknown keys
//!
//! A field named `name` with `#[serde(alias = "display")]` accepts either spelling on input. Supplying both counts as a duplicate field, even if the values agree. If the field also has `#[serde(default)]`, the input may omit both keys.
//!
//! [`Format`] includes the accepted spellings in one shared shape. Use [`PhasesFormat`] when a consumer must distinguish input from output. Only the deserialization shape includes `display`. Serialization still writes `name`.
//!
//! With `#[serde(deny_unknown_fields)]`, the set of permitted keys belongs to the whole object. For example, a record with fields `id` and `name` accepts `{"id":1,"display":"Ada"}`. The alias for `name` must allow its sibling `id`, even though `id` would be unknown to that field alone.
//!
//! # Formatting a single datatype
//!
//! Both formats leave a container's children to the caller: `map_type` returns
//! a primitive, `List`, `Map`, `Nullable`, tuple, intersection or plain named
//! reference unchanged, because this crate has nothing of its own to change at
//! that node. That matches [`specta::Format::map_type`]: [`specta::Types::format`]
//! and the exporters' single-datatype walks descend into a result equal to the
//! node they passed, so those children are still formatted and validated. A
//! caller that formats one datatype *without* descending gets the container back
//! unchanged and must walk its children itself.
//!
//! `Struct`, `Enum`, `Phased` overrides and references with generic arguments
//! do carry rewrites of their own and are always formatted in full.
//!
//! # `serde_with` and `#[serde(with = ...)]`
//!
//! `serde_with` is supported through the same mechanism as raw serde codec
//! attributes because it expands to serde metadata (`with`, `serialize_with`,
//! `deserialize_with`).
//!
//! When codecs change the wire type, add an explicit Specta override:
//!
//! ```rust,ignore
//! use serde::{Deserialize, Serialize};
//! use specta::Type;
//!
//! #[derive(Type, Serialize, Deserialize)]
//! struct Digest {
//!     #[serde(with = "hex_bytes")]
//!     #[specta(type = String)]
//!     value: Vec<u8>,
//! }
//! ```
//!
//! If serialize and deserialize shapes are different, use [`Phased`] and
//! [`PhasesFormat`].
//!
//! This is required because a single unified type graph cannot represent two
//! different directional wire shapes at once.
//!
//! In the example below, `PreferMany` makes a single tag serialize as `["rust"]`. The decoder also accepts `"rust"`, so the input type needs both forms.
//!
//! ```rust,ignore
//! use serde::{Deserialize, Serialize};
//! use serde_with::{OneOrMany, formats::PreferMany, serde_as};
//! use specta::{Type, Types};
//!
//! #[derive(Type, Serialize, Deserialize)]
//! #[serde(untagged)]
//! enum OneOrManyString {
//!     One(String),
//!     Many(Vec<String>),
//! }
//!
//! #[serde_as]
//! #[derive(Type, Serialize, Deserialize)]
//! struct Filters {
//!     #[serde_as(as = "OneOrMany<_, PreferMany>")]
//!     #[specta(type = specta_serde::Phased<Vec<String>, OneOrManyString>)]
//!     tags: Vec<String>,
//! }
//!
//! let types = Types::default().register::<Filters>();
//! let phased_types = specta_typescript::Typescript::default()
//!     .export(&types, specta_serde::PhasesFormat)?;
//! ```
//!
//! As an alternative to codec attributes, `#[serde(into = ...)]`,
//! `#[serde(from = ...)]`, and `#[serde(try_from = ...)]` often produce better
//! type inference because the wire type is modeled as an explicit Rust type:
//!
//! ```rust,ignore
//! use serde::{Deserialize, Serialize};
//! use specta::Type;
//!
//! #[derive(Type, Serialize, Deserialize)]
//! struct UserWire {
//!     id: String,
//! }
//!
//! #[derive(Type, Clone, Serialize, Deserialize)]
//! #[serde(into = "UserWire")]
//! struct UserInto {
//!     id: String,
//! }
//!
//! #[derive(Type, Clone, Serialize, Deserialize)]
//! #[serde(from = "UserWire")]
//! struct UserFrom {
//!     id: String,
//! }
//!
//! #[derive(Type, Clone, Serialize, Deserialize)]
//! #[serde(try_from = "UserWire")]
//! struct UserTryFrom {
//!     id: String,
//! }
//! ```
//!
//! See `examples/basic-ts/src/main.rs` for a complete exporter example using
//! [`Format`] and [`PhasesFormat`].
#![cfg_attr(docsrs, feature(doc_cfg))]
#![doc(
    html_logo_url = "https://github.com/specta-rs/specta/raw/main/.github/logo-128.png",
    html_favicon_url = "https://github.com/specta-rs/specta/raw/main/.github/logo-128.png"
)]

use std::{
    borrow::Cow,
    collections::{HashMap, HashSet, VecDeque},
};

use specta::{
    FormatError, Types,
    datatype::{
        DataType, Enum, Field, Fields, NamedDataType, NamedReference, NamedReferenceType,
        Primitive, Reference, Struct, Tuple, UnnamedFields, Variant,
    },
};

mod error;
mod inflection;
mod issue;
mod keys;
mod parser;
mod phased;
mod repr;
mod validate;

use inflection::RenameRule;
use parser::{SerdeContainerAttrs, SerdeFieldAttrs, SerdeVariantAttrs};
use phased::PhasedTy;
use repr::EnumRepr;

pub use error::{Conversion, Error, ErrorKind, ProjectionStep};
pub use issue::ProjectionIssue;
pub use keys::{DeserializeKey, DeserializeKeys, OpenReason, ValueKind, deserialize_keys};
pub use phased::{Phased, phased};

/// The direction of the Rust operation at the wire boundary.
///
/// Use a `Phase` directly as a [`specta::Format`] when the entire export serves one direction. This keeps one declaration per Rust type, including recursion and generic defaults. Use [`PhasesFormat`] to emit both directions in one graph, then [`select_phase_datatype`] to select a use site.
///
/// ```rust
/// use serde::{Deserialize, Serialize};
/// use specta::{Type, Types};
/// use specta_serde::Phase;
///
/// #[derive(Type, Serialize, Deserialize)]
/// #[serde(rename(serialize = "Sent", deserialize = "Received"))]
/// struct Message {
///     body: String,
/// }
///
/// let types = Types::default().register::<Message>();
/// let sent = Phase::Serialize.resolve_types(&types)?;
/// let received = Phase::Deserialize.resolve_types(&types)?;
/// assert!(sent.iter_unsorted().any(|ty| ty.name == "Sent"));
/// assert!(received.iter_unsorted().any(|ty| ty.name == "Received"));
/// assert!(types.iter_unsorted().any(|ty| ty.name == "Message"));
/// # Ok::<(), specta_serde::Error>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// The shape used when Rust serializes data to the wire.
    Serialize,
    /// The shape used when Rust deserializes data from the wire.
    Deserialize,
}

// Both entry points must validate the same graph. Keep the concrete Serde error until an exporter requests the format-independent trait's error type.
macro_rules! impl_format {
    ($formatter:ty) => {
        impl specta::Format for $formatter {
            fn map_types<'a>(&'a self, types: &'a Types) -> Result<Cow<'a, Types>, FormatError> {
                self.resolve_types(types).map_err(Into::into)
            }

            fn map_types_formats_declarations(&self) -> bool {
                true
            }

            fn map_type<'a>(
                &'a self,
                types: &'a Types,
                dt: &'a DataType,
            ) -> Result<Cow<'a, DataType>, FormatError> {
                self.resolve_type(types, dt).map_err(Into::into)
            }
        }
    };
}

impl_format!(Format);
impl_format!(PhasesFormat);
impl_format!(Phase);

/// Applies serde-aware rewrites to a single shared type graph.
///
/// Use this when the serialized and deserialized wire shape can be represented
/// by the same exported schema. Exporters should pass this formatter to Specta's
/// formatting hook, for example
/// `specta_typescript::Typescript::default().export(&types, specta_serde::Format)`.
///
/// This formatter validates the graph for unified export and applies serde
/// container, variant, and field behavior that affects the exported shape, such
/// as renames, tagging, defaults, flattening, and compatible conversion attrs.
/// As [`specta::Format::map_type`] requires, `map_type` expects the graph that
/// [`map_types`](specta::Format::map_types) returned, and skips the
/// declarations `map_types` already validated. It returns a container or a
/// plain named reference unchanged and leaves its children to the calling walk
/// (see [the crate docs](crate#formatting-a-single-datatype)).
///
/// When a single safe type can contain both directions, this formatter widens
/// the shared shape. For example, conditional serialization makes a field
/// optional and aliases add accepted names. Use [`PhasesFormat`] when consumers
/// need exact directional shapes or when the two directions cannot be safely
/// unified.
pub struct Format;

impl Format {
    /// Validate the declarations and build a graph shared by serialization and deserialization.
    ///
    /// Pass the returned graph to [`Self::resolve_type`] when rendering individual nodes. The input stays unchanged, including when one declaration fails validation.
    ///
    /// # Errors
    ///
    /// Returns an [`Error`] if the attributes are invalid or the two directions require incompatible declarations. For directional differences, see [the projection example](crate#inspecting-a-projection) and [`PhasesFormat`].
    pub fn resolve_types(&self, types: &Types) -> Result<Cow<'_, Types>, Error> {
        validate::validate_for_mode(types, validate::ApplyMode::Unified)?;
        resolve_unsplit_graph(types, PhaseRewrite::Unified).map(Cow::Owned)
    }

    /// Apply unified Serde rules to a single node using the registry returned by [`Self::resolve_types`]. That registry supplies the validated definitions for named references.
    ///
    /// A container or a plain reference is returned as it is: this formatter
    /// has nothing of its own to change there (see [the crate
    /// docs](crate#formatting-a-single-datatype)), and
    /// the caller descends into an unchanged result. A single-datatype caller
    /// that does not descend gets the node back unchanged and must walk it
    /// itself, exactly as it must when the result happens to equal its input.
    pub fn resolve_type<'a>(
        &'a self,
        types: &'a Types,
        dt: &'a DataType,
    ) -> Result<Cow<'a, DataType>, Error> {
        if unchanged_by_map_type(dt, types) || types.is_declaration_body(dt) {
            return Ok(Cow::Borrowed(dt));
        }

        let mapped = prefer_registered_definition(types, dt, || {
            validate::validate_datatype_in_validated_graph(
                dt,
                types,
                validate::ApplyMode::Unified,
            )?;

            let mut projected = dt.clone();
            rewrite_datatype_for_phase(
                &mut projected,
                PhaseRewrite::Unified,
                types,
                &HashMap::new(),
                None,
            )
            .map_err(|error| error.with_rewrite_input(dt))?;
            specialise_optional_flattened_reference(&mut projected, types, &mut HashSet::new());
            Ok(projected)
        })?;

        Ok(Cow::Owned(mapped))
    }
}

/// Applies serde-aware rewrites while preserving separate serialize and
/// deserialize shapes.
///
/// Use this when serde metadata makes the wire format directional, such as
/// asymmetric renames, directional skips, `#[serde(default)]` (fields may be
/// omitted on deserialize but are always emitted on serialize),
/// `#[serde(with = ...)]`-style codecs, `#[serde(into = ...)]`/`#[serde(from = ...)]`,
/// or explicit [`Phased`] overrides.
///
/// Exporters should pass this formatter to Specta's formatting hook, for
/// example
/// `specta_typescript::Typescript::default().export(&types, specta_serde::PhasesFormat)`.
///
/// The transformed type graph includes `*_Serialize` and `*_Deserialize` named
/// types for definitions that need to diverge, while unchanged definitions stay
/// shared. Inline datatype rendering uses the serialize-facing shape; use
/// [`select_phase_datatype`] to inspect either direction explicitly.
///
/// [`map_type`](specta::Format::map_type) renders one node the way an inline
/// datatype is rendered: it returns a container or a plain named reference
/// unchanged and leaves its children to the calling walk (see [the crate
/// docs](crate#formatting-a-single-datatype)).
pub struct PhasesFormat;

impl PhasesFormat {
    /// Build both wire directions in a single registry, leaving `types` unchanged.
    ///
    /// A declaration that differs by direction gets two definitions. A parent that refers to it may also need to split, even when the parent has no Serde attributes. Shared definitions retain their original references.
    ///
    /// Use [`select_phase_datatype`] to follow a root into the desired direction. Use [`Self::resolve_type`] to format an individual node for inline output.
    ///
    /// # Errors
    ///
    /// Returns an [`Error`] when either direction has an invalid representation. A split can express different field names, but it cannot supply a missing wire type for a custom codec.
    pub fn resolve_types(&self, types: &Types) -> Result<Cow<'_, Types>, Error> {
        validate::validate_for_mode(types, validate::ApplyMode::Phases)?;

        // A declaration does not carry its identity, so pair each one with the
        // reference that identifies it.
        let originals = types.iter_references().collect::<Vec<_>>();

        // A declaration splits when its own shapes differ by direction. The
        // split then spreads to everything that references it, so the rest of
        // this only runs for a graph that has at least one such declaration.
        let mut split = vec![false; originals.len()];
        let mut splits_locally = false;
        for (position, (key, ndt)) in originals.iter().enumerate() {
            // An overridden type keeps its container attributes on the
            // declaration, so a per-phase container rename splits it even when
            // the replacement body is phase-symmetric.
            let mut body_differs = false;
            for ty in declaration_types(ndt) {
                if has_local_phase_difference(ty).map_err(|err| err.in_reference(types, key))? {
                    body_differs = true;
                    break;
                }
            }
            let (serialize_name, deserialize_name) =
                phase_container_names(ndt).map_err(|err| err.in_reference(types, key))?;
            split[position] = body_differs || serialize_name != deserialize_name;
            splits_locally |= split[position];
        }

        if splits_locally {
            // Only the reverse edges are kept. Positions stand in for the
            // references in that graph: an edge, a queue entry and a flag are
            // then indices, so building it hashes a reference once per edge
            // rather than cloning it into two maps and hashing it again for
            // every dependent.
            let mut index = HashMap::<&NamedReference, usize>::with_capacity(originals.len());
            for (position, (key, _)) in originals.iter().enumerate() {
                index.insert(key, position);
            }

            let mut dependents = vec![Vec::new(); originals.len()];
            let mut deps = HashSet::new();
            for (position, (key, original)) in originals.iter().enumerate() {
                deps.clear();
                for ty in declaration_types(original) {
                    collect_dependencies(ty, types, &mut deps)
                        .map_err(|err| err.in_reference(types, key))?;
                }
                for dep in &deps {
                    if let Some(&target) = index.get(dep) {
                        dependents[target].push(position);
                    }
                }
            }

            let mut queue = VecDeque::from_iter(
                split
                    .iter()
                    .enumerate()
                    .filter(|(_, split)| **split)
                    .map(|(position, _)| position),
            );
            while let Some(position) = queue.pop_front() {
                for &dependent in &dependents[position] {
                    if !split[dependent] {
                        split[dependent] = true;
                        queue.push_back(dependent);
                    }
                }
            }
        }

        let mut out = types.clone();
        let mut generated = HashMap::<NamedReference, SplitGeneratedTypes>::new();
        let mut registered = HashMap::<NamedReference, SplitHandles>::new();

        for (position, (key, original)) in originals.iter().enumerate() {
            if split[position] {
                // The graph clone already copied this body, and a split
                // declaration never keeps it: the phase wrapper replaces it.
                // Take that copy and clone only the declaration's metadata
                // instead of deeply cloning the body again.
                let mut serialize = match out.get_mut(key) {
                    Some(ndt) => {
                        let body = ndt.ty.take();
                        let mut metadata = ndt.clone();
                        metadata.ty = body;
                        metadata
                    }
                    None => build_from_original(original, PhaseRewrite::Serialize)?,
                };
                serialize.name = Cow::Owned(split_type_name(original, PhaseRewrite::Serialize)?);

                let deserialize = build_from_original(original, PhaseRewrite::Deserialize)?;

                generated.insert(
                    key.clone(),
                    SplitGeneratedTypes {
                        serialize,
                        deserialize: Box::new(deserialize),
                    },
                );
            }
        }

        // Nothing is registered yet, so references to split types keep
        // resolving to the original declarations in this pass.
        for (key, original) in &originals {
            let Some(generated_types_for_phase) = generated.get_mut(key) else {
                continue;
            };

            for (ndt, phase) in [
                (
                    &mut generated_types_for_phase.serialize,
                    PhaseRewrite::Serialize,
                ),
                (
                    generated_types_for_phase.deserialize.as_mut(),
                    PhaseRewrite::Deserialize,
                ),
            ] {
                rewrite_declaration(ndt, original, types, &registered, phase)
                    .map_err(|err| err.in_reference(types, key))?;
            }
        }

        // The twins are declared without a body: the pass below only needs
        // their handles, and each body is moved in once it is final rather than
        // cloned here and again afterwards.
        let declare_shell = |out: &mut Types, ndt: &mut NamedDataType| {
            let ty = ndt.ty.take();
            let reference = out.declare(ndt.clone());
            ndt.ty = ty;
            reference
        };
        for (key, generated_types_for_phase) in &mut generated {
            let serialize = declare_shell(&mut out, &mut generated_types_for_phase.serialize);
            let deserialize = declare_shell(&mut out, &mut generated_types_for_phase.deserialize);

            registered.insert(
                key.clone(),
                SplitHandles {
                    serialize,
                    deserialize,
                },
            );
        }

        // Only the references are left. The structural rewrites above run
        // before the twins exist because they derive a container's shape from
        // the *referenced* declarations' original bodies — an internally
        // tagged variant refuses to merge a payload that is already a phase
        // wrapper — so nothing repeats once the handles exist.
        for generated_types_for_phase in generated.values_mut() {
            let remap = |phase, ndt: &mut NamedDataType| {
                let remap = SplitReferenceRemap {
                    phase,
                    original_types: types,
                    registered: &registered,
                };
                for ty in declaration_types_mut(ndt) {
                    remap.datatype(ty);
                    defer_fully_optional_alias_unions(ty);
                }
            };
            remap(Phase::Serialize, &mut generated_types_for_phase.serialize);
            remap(
                Phase::Deserialize,
                &mut generated_types_for_phase.deserialize,
            );
        }

        // Update the registered generated entries by identity. Matching their
        // display names previously copied one module's body into every type
        // that happened to share the generated phase name.
        for (key, generated_types_for_phase) in generated {
            let SplitHandles {
                serialize,
                deserialize,
            } = &registered[&key];
            let SplitGeneratedTypes {
                serialize: serialize_ndt,
                deserialize: deserialize_ndt,
            } = generated_types_for_phase;
            for (reference, generated) in
                [(serialize, serialize_ndt), (deserialize, *deserialize_ndt)]
            {
                if let Some(registered) = out.get_mut(reference) {
                    registered.ty = generated.ty;
                    registered.generics = generated.generics;
                }
            }
        }

        for (position, (key, original)) in originals.iter().enumerate() {
            if split[position] {
                continue;
            }
            let Some(ndt) = out.get_mut(key) else {
                continue;
            };

            rewrite_unsplit_declaration(ndt, original, types, &registered, PhaseRewrite::Unified)
                .map_err(|err| err.in_reference(types, key))?;
        }

        for (key, original) in &originals {
            let Some(SplitHandles {
                serialize,
                deserialize,
            }) = registered.get(key)
            else {
                continue;
            };
            let Some(ndt) = out.get_mut(key) else {
                continue;
            };

            // The wrapper is the split type's public name, so a *symmetric*
            // (effective) container rename must apply to it too. The body was
            // moved to the serialize twin above, so the rename is read from
            // the untouched original; authored-distinct per-phase renames keep
            // the Rust name because there is no single user-authored name to
            // give the wrapper.
            let wrapper_rename =
                symmetric_container_rename(original).map_err(|err| err.in_reference(types, key))?;

            let generic_args = ndt
                .generics
                .iter()
                .map(|generic| {
                    let generic = specta::datatype::Generic::new(generic.name.clone());
                    (generic.clone(), generic.into())
                })
                .collect::<Vec<_>>();

            let serialize_variant = unnamed_variant(vec![Field::new(
                serialize.reference(generic_args.clone()).into(),
            )]);
            let deserialize_variant =
                unnamed_variant(vec![Field::new(deserialize.reference(generic_args).into())]);

            let mut wrapper = Enum::default();
            wrapper.attributes.insert("specta:phase_wrapper", true);
            wrapper.variants = vec![
                (Cow::Borrowed("Serialize"), serialize_variant),
                (Cow::Borrowed("Deserialize"), deserialize_variant),
            ];

            ndt.ty = Some(DataType::Enum(wrapper));
            if let Some(rename) = wrapper_rename {
                ndt.name = Cow::Owned(rename);
            }
        }

        specialise_optional_flattened_references(&mut out);
        Ok(Cow::Owned(out))
    }

    /// Format an inline node against the registry returned by [`Self::resolve_types`]. Inline rewrites use the serialization shape. To select a request type for deserialization, use [`select_phase_datatype`] with [`Phase::Deserialize`].
    ///
    /// A container or a plain reference is returned as it is: this formatter
    /// has nothing of its own to change there (see [the crate
    /// docs](crate#formatting-a-single-datatype)), and
    /// the caller descends into an unchanged result. A single-datatype caller
    /// that does not descend gets the node back unchanged and must walk it
    /// itself, exactly as it must when the result happens to equal its input.
    pub fn resolve_type<'a>(
        &'a self,
        types: &'a Types,
        dt: &'a DataType,
    ) -> Result<Cow<'a, DataType>, Error> {
        Phase::Serialize.resolve_type(types, dt)
    }
}

impl Phase {
    /// Build the selected wire graph, preserving the original declaration handles.
    ///
    /// A default or bound can itself be a [`Phased`] type. Choosing the direction before rendering gives the parameter a single meaning throughout the graph. A container's directional rename still applies. No synthetic phase suffix is added.
    ///
    /// # Errors
    ///
    /// Returns the native projection error for an invalid declaration or a missing wire representation. Every registered declaration is an export root.
    pub fn resolve_types(&self, types: &Types) -> Result<Cow<'_, Types>, Error> {
        validate::validate_for_mode(types, validate::ApplyMode::Single(*self))?;
        resolve_unsplit_graph(types, self.rewrite()).map(Cow::Owned)
    }

    const fn rewrite(self) -> PhaseRewrite {
        match self {
            Self::Serialize => PhaseRewrite::Serialize,
            Self::Deserialize => PhaseRewrite::Deserialize,
        }
    }

    /// Resolve a single node using the graph returned by [`Self::resolve_types`].
    ///
    /// As with [`PhasesFormat::resolve_type`], the caller descends into unchanged nodes. [`Types::format`] performs that walk for registered roots.
    ///
    /// # Errors
    ///
    /// Returns the rejected node's projection failure in the selected direction.
    pub fn resolve_type<'a>(
        &self,
        types: &'a Types,
        dt: &'a DataType,
    ) -> Result<Cow<'a, DataType>, Error> {
        // A primitive, container or plain reference is unchanged, and the
        // caller descends into it. Answering that first keeps the body index
        // below out of the walk's hot path, which visits far more of those
        // nodes than containers.
        if unchanged_by_map_type(dt, types)
            && !matches!(dt, DataType::List(list) if *self == Self::Deserialize && list.unique)
        {
            return Ok(Cow::Borrowed(dt));
        }

        // A declaration body in a graph from `map_types` is already formatted,
        // which `prefer_registered_definition` would conclude only after
        // running the whole pipeline on it and discarding the result.
        if types.is_declaration_body(dt) {
            return Ok(Cow::Borrowed(dt));
        }

        // Phase wrappers only exist as split declaration bodies built by
        // `map_types`, so under the `Format` contract one reaching here is
        // registered and `prefer_registered_definition` would return it as is.
        if let DataType::Enum(wrapper) = dt
            && is_phase_wrapper(wrapper)
        {
            return Ok(Cow::Owned(dt.clone()));
        }

        let map = || {
            let mut selected = select_phase_datatype(dt, types, *self);

            // A field such as `#[serde(flatten, skip_serializing)]` participates only in deserialization. Validate its shape only in the direction that can reach it.
            validate::validate_datatype_for_phase_shallow(&selected, types, *self)?;

            rewrite_datatype_for_phase(&mut selected, self.rewrite(), types, &HashMap::new(), None)
                .map_err(|error| error.with_rewrite_input(dt))?;
            specialise_optional_flattened_reference(&mut selected, types, &mut HashSet::new());
            Ok(selected)
        };

        // A plain reference that reaches here targets a phase wrapper (see
        // `unchanged_by_map_type`), and no declaration body is one: a body that
        // is not split references only declarations that are not split, a twin
        // references twins, and a wrapper is an enum. The body scan in
        // `prefer_registered_definition` therefore cannot match. Each root an
        // app registers is such a reference once its type splits, so skipping
        // the scan keeps a root from being compared with every body.
        if let DataType::Reference(Reference::Named(reference)) = dt
            && matches!(reference.inner, NamedReferenceType::Reference { .. })
        {
            return Ok(Cow::Owned(map()?));
        }

        Ok(Cow::Owned(prefer_registered_definition(types, dt, map)?))
    }
}

/// Runs `map` on `dt`, but returns `dt` unchanged when it matches a
/// declaration in `types`, which in a graph from `map_types` is already
/// formatted.
///
/// Finding a match compares `dt` with every declaration, so it only happens
/// when the answer can change the result: when `map` failed or changed `dt`.
/// That means `map` also runs on already-formatted declaration bodies, and its
/// result is discarded for them, so it must not panic on one.
///
/// A changed result does not prove that `dt` is not a body. `map_types` gives a
/// declaration whose shapes differ by direction one twin per direction, and the
/// direction that does not take a conversion keeps the declared shape with the
/// other direction's conversion attribute still on it. Mapping that twin's body
/// again - `map_type` selects the serialize shape - changes it, so the check is
/// what preserves the twin's own shape and cannot be skipped for a changed
/// result.
///
/// Callers return the result as `Cow::Owned`, never `Cow::Borrowed`: exporters
/// read `Borrowed` as "unchanged, so format the children too".
fn prefer_registered_definition(
    types: &Types,
    dt: &DataType,
    map: impl FnOnce() -> Result<DataType, Error>,
) -> Result<DataType, Error> {
    match map() {
        Ok(mapped) if mapped == *dt => Ok(mapped),
        _ if datatype_is_registered_definition(types, dt) => Ok(dt.clone()),
        mapped => mapped,
    }
}

/// Whether `map_type` has nothing of its own to change in `dt`.
///
/// [`Types::format`] and every exporter's single-datatype walk descend into a
/// result equal to the node they passed, so a node whose rewrite lives entirely
/// in its children can be returned unchanged and left to them. That is what
/// keeps a deep declaration body from running the whole pipeline — a clone, a
/// validation walk and a rewrite walk — once per structural child.
///
/// A container carries no attributes: [`rewrite_datatype_for_phase`] only
/// recurses into it, and `defer_fully_optional_alias_unions` only marks enums
/// underneath. A plain named reference with no arguments is rewritten only when
/// its declaration's body is a phase wrapper.
///
/// Deliberately not covered, because each is rewritten at this node:
/// - `Struct` and `Enum` carry container attributes, conversions and the field
///   rewrites (the attributes live on [`Field`], not on the field's datatype);
/// - a `Phased` override is resolved at an opaque reference;
/// - an inline reference's payload is selected here: a wrapper payload becomes
///   its variant reference, which the generic walk cannot do;
/// - a recursive reference can also resolve to a split twin;
/// - a reference with generic arguments owns those arguments (children) and is
///   itself the node the split rewrite replaces, or the site where a nullable
///   flattened generic argument is specialised.
pub(crate) fn unchanged_by_map_type(dt: &DataType, types: &Types) -> bool {
    match dt {
        DataType::Primitive(_)
        | DataType::Nullable(_)
        | DataType::List(_)
        | DataType::Map(_)
        | DataType::Tuple(_)
        | DataType::Intersection(_) => true,
        DataType::Reference(Reference::Named(reference)) => {
            let NamedReferenceType::Reference { generics, .. } = &reference.inner else {
                return false;
            };
            generics.is_empty()
                && types.get(reference).is_none_or(|ndt| {
                    !ndt.ty.as_ref().is_some_and(
                        |ty| matches!(ty, DataType::Enum(wrapper) if is_phase_wrapper(wrapper)),
                    )
                })
        }
        DataType::Struct(_)
        | DataType::Enum(_)
        | DataType::Reference(Reference::Opaque(_))
        | DataType::Generic(_) => false,
    }
}
/// Whether `dt` is one of the declarations' bodies.
///
/// Exporters usually pass a declaration's body straight out of `types`, which
/// the indexed address check answers in constant time; the value comparison
/// only runs when it misses, for a body that was copied.
///
/// This runs only for a node whose mapping *changed* or failed and that is not
/// a body by address, so a whole-graph export does not reach it. It is reached
/// for a single-datatype fragment whose top-level node is a body copy. A root
/// referencing a split type never reaches it: `PhasesFormat::map_type` maps a
/// plain reference without the scan.
fn datatype_is_registered_definition(types: &Types, dt: &DataType) -> bool {
    types.is_declaration_body(dt)
        || types
            .iter_unsorted()
            .filter_map(|ndt| ndt.ty.as_ref())
            .any(|ty| ty == dt)
}
/// Rewrites a [`DataType`] to the requested directional shape for [`PhasesFormat`].
///
/// This is useful for exporter integrations that need deserialize-specific input
/// types and serialize-specific output types while still exporting against the
/// resolved type graph produced by the `map_types` callback from
/// [`PhasesFormat`].
///
/// # Examples
///
/// ```rust
/// use serde::{Deserialize, Serialize};
/// use specta::{Format as _, Type, Types, datatype::{DataType, Reference}};
/// use specta_serde::{Phase, Phased, PhasesFormat, select_phase_datatype};
///
/// #[derive(Type, Serialize, Deserialize)]
/// #[serde(untagged)]
/// enum OneOrManyString {
///     One(String),
///     Many(Vec<String>),
/// }
///
/// #[derive(Type, Serialize, Deserialize)]
/// struct Filters {
///     #[specta(type = Phased<Vec<String>, OneOrManyString>)]
///     tags: Vec<String>,
/// }
///
/// let mut types = Types::default();
/// let dt = Filters::definition(&mut types);
/// let format = PhasesFormat;
/// let resolved = format.map_types(&types)
///     .expect("PhasesFormat should succeed")
///     .into_owned();
///
/// let serialize = select_phase_datatype(&dt, &resolved, Phase::Serialize);
/// let deserialize = select_phase_datatype(&dt, &resolved, Phase::Deserialize);
///
/// let DataType::Reference(Reference::Named(serialize_reference)) = &serialize else {
///     panic!("expected named serialize reference");
/// };
/// let DataType::Reference(Reference::Named(deserialize_reference)) = &deserialize else {
///     panic!("expected named deserialize reference");
/// };
///
/// assert_eq!(
///     resolved.get(serialize_reference).unwrap().name,
///     "Filters_Serialize"
/// );
/// assert_eq!(
///     resolved.get(deserialize_reference).unwrap().name,
///     "Filters_Deserialize"
/// );
/// # Ok::<(), specta_serde::Error>(())
/// ```
pub fn select_phase_datatype(dt: &DataType, types: &Types, phase: Phase) -> DataType {
    let mut dt = dt.clone();
    select_phase_datatype_inner(&mut dt, types, phase);
    dt
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PhaseRewrite {
    Unified,
    Serialize,
    Deserialize,
}

fn select_phase_datatype_inner(ty: &mut DataType, types: &Types, phase: Phase) {
    if let Some(resolved) = select_split_wrapper_variant(ty, phase) {
        *ty = resolved;
        select_phase_datatype_inner(ty, types, phase);
        return;
    }

    if let Some(resolved) = select_explicit_phased_type(ty, phase) {
        *ty = resolved;
        select_phase_datatype_inner(ty, types, phase);
        return;
    }

    match ty {
        DataType::Struct(s) => select_phase_fields(&mut s.fields, types, phase),
        DataType::Enum(e) => {
            for (_, variant) in &mut e.variants {
                select_phase_fields(&mut variant.fields, types, phase);
            }
        }
        DataType::Tuple(tuple) => {
            for ty in &mut tuple.elements {
                select_phase_datatype_inner(ty, types, phase);
            }
        }
        DataType::List(list) => {
            project_set(list, phase);
            select_phase_datatype_inner(&mut list.ty, types, phase);
        }
        DataType::Map(map) => {
            select_phase_datatype_inner(map.key_ty_mut(), types, phase);
            select_phase_datatype_inner(map.value_ty_mut(), types, phase);
        }
        DataType::Intersection(types_) => {
            for ty in types_ {
                select_phase_datatype_inner(ty, types, phase);
            }
        }
        DataType::Nullable(inner) => select_phase_datatype_inner(inner, types, phase),
        DataType::Reference(Reference::Named(reference)) => {
            if let NamedReferenceType::Inline { dt, .. } = &mut reference.inner {
                select_phase_datatype_inner(dt, types, phase);
                return;
            }

            let Some(referenced_ndt) = types.get(reference) else {
                return;
            };
            if let Some(mut selected) = referenced_ndt
                .ty
                .as_ref()
                .and_then(|ty| select_split_wrapper_variant(ty, phase))
            {
                // A wrapper refers to the twins with symbolic arguments. Keep exactly the arguments the caller supplied, including those on a recursive edge. Omitted arguments use the selected twin's defaults. Leaving a symbolic slot there would introduce a free parameter.
                if let DataType::Reference(Reference::Named(target)) = &mut selected {
                    *target = target.with_generics(reference.generics().to_vec());
                }
                select_phase_datatype_inner(&mut selected, types, phase);
                *ty = selected;
            } else {
                for dt in reference.arguments_mut() {
                    select_phase_datatype_inner(dt, types, phase);
                }
            }
        }
        DataType::Reference(Reference::Opaque(_))
        | DataType::Generic(_)
        | DataType::Primitive(_) => {}
    }
}

/// A set inserts each decoded item, so repeated input is valid even though the encoder visits each value only once. An explicit `Refinement::Unique` lives on the surrounding newtype and still rejects repeated inputs.
fn project_set(list: &mut specta::datatype::List, phase: Phase) {
    if phase == Phase::Deserialize {
        list.unique = false;
    }
}

fn select_phase_fields(fields: &mut Fields, types: &Types, phase: Phase) {
    match fields {
        Fields::Unit => {}
        Fields::Unnamed(fields) => {
            for field in &mut fields.fields {
                if let Some(ty) = field.ty.as_mut() {
                    select_phase_datatype_inner(ty, types, phase);
                }
            }
        }
        Fields::Named(fields) => {
            for (_, field) in &mut fields.fields {
                if let Some(ty) = field.ty.as_mut() {
                    select_phase_datatype_inner(ty, types, phase);
                }
            }
        }
    }
}

fn select_explicit_phased_type(ty: &DataType, phase: Phase) -> Option<DataType> {
    let DataType::Reference(Reference::Opaque(reference)) = ty else {
        return None;
    };
    let phased = reference.downcast_ref::<PhasedTy>()?;

    Some(match phase {
        Phase::Serialize => phased.serialize.clone(),
        Phase::Deserialize => phased.deserialize.clone(),
    })
}

fn is_phase_wrapper(wrapper: &Enum) -> bool {
    wrapper.attributes.contains_key("specta:phase_wrapper")
}

fn select_split_wrapper_variant(ty: &DataType, phase: Phase) -> Option<DataType> {
    let DataType::Enum(wrapper) = ty else {
        return None;
    };

    if !is_phase_wrapper(wrapper) || wrapper.variants.len() != 2 {
        return None;
    }

    let variant_name = match phase {
        Phase::Serialize => "Serialize",
        Phase::Deserialize => "Deserialize",
    };

    let (_, variant) = wrapper
        .variants
        .iter()
        .find(|(name, _)| name == variant_name)?;
    let Fields::Unnamed(fields) = &variant.fields else {
        return None;
    };

    let [field] = &fields.fields[..] else {
        return None;
    };

    field.ty.clone()
}

#[derive(Debug, Clone)]
struct SplitGeneratedTypes {
    serialize: NamedDataType,
    deserialize: Box<NamedDataType>,
}

/// Registered declarations of the two phases a split type generated.
#[derive(Debug, Clone)]
struct SplitHandles {
    serialize: NamedReference,
    deserialize: NamedReference,
}

impl SplitHandles {
    /// Redirect one use of a split declaration without losing its type arguments.
    ///
    /// For `Tree<Leaf>`, the choice of `Tree` and the choice of `Leaf` are separate. The caller still has to walk the arguments after choosing the direction for `Tree`. A recursive reference stores those arguments on the cycle, so copy them before walking them. An inline generic stores its substitutions only in its body and must keep that body.
    fn retarget(&self, reference: &mut NamedReference, declaration: &NamedDataType, phase: Phase) {
        let generics = match &mut reference.inner {
            NamedReferenceType::Reference { generics, .. } => std::mem::take(generics),
            NamedReferenceType::Recursive(cycle) => cycle.generics().to_vec(),
            // Only the inline body retains the instantiation of a generic declaration.
            NamedReferenceType::Inline { .. } if !declaration.generics.is_empty() => return,
            NamedReferenceType::Inline { .. } => Vec::new(),
        };
        let target = match phase {
            Phase::Serialize => &self.serialize,
            Phase::Deserialize => &self.deserialize,
        };
        *reference = target.with_generics(generics);
    }
}

/// Identity of the declaration `reference` points at.
///
/// The use site's generic arguments are dropped, so every reference to one
/// declaration yields the same key. That distinguishes declarations that share
/// a name, module and source location and survives cloning a graph.
fn declaration_key(reference: &NamedReference) -> NamedReference {
    reference.with_generics(Vec::new())
}

#[derive(Default)]
struct FlattenedKeys {
    exact: HashSet<String>,
    any: bool,
}

impl FlattenedKeys {
    fn contains(&self, key: &str) -> bool {
        self.any || self.exact.contains(key)
    }
}

// Bounds and defaults can be the only edges to a declaration with two wire shapes. Discover those edges and rewrite them in the same order as the body.
fn declaration_types(ndt: &NamedDataType) -> impl Iterator<Item = &DataType> {
    ndt.ty
        .iter()
        .chain(ndt.generics.iter().flat_map(|g| g.datatypes()))
}

fn declaration_types_mut(ndt: &mut NamedDataType) -> impl Iterator<Item = &mut DataType> {
    // Keep shared static parameter lists borrowed when there is no datatype to rewrite.
    let parameters = ndt
        .generics
        .iter()
        .any(|g| g.datatypes().next().is_some())
        .then(|| ndt.generics.to_mut());
    ndt.ty.iter_mut().chain(
        parameters
            .into_iter()
            .flatten()
            .flat_map(|g| g.datatypes_mut()),
    )
}

fn resolve_unsplit_graph(types: &Types, mode: PhaseRewrite) -> Result<Types, Error> {
    let mut out = types.clone();
    let registered = HashMap::new();
    for (key, original) in types.iter_references() {
        if let Some(ndt) = out.get_mut(&key) {
            rewrite_unsplit_declaration(ndt, original, types, &registered, mode)
                .map_err(|err| err.in_reference(types, &key))?;
        }
    }
    specialise_optional_flattened_references(&mut out);
    Ok(out)
}

fn rewrite_unsplit_declaration(
    ndt: &mut NamedDataType,
    original: &NamedDataType,
    types: &Types,
    registered: &HashMap<NamedReference, SplitHandles>,
    mode: PhaseRewrite,
) -> Result<(), Error> {
    // Read the container rename before `rewrite_datatype_for_phase` runs. Enum lowering clears the Serde attributes after applying them, and the original name still selects the container tag in both directions.
    rewrite_named_type_for_phase(ndt, mode)?;
    rewrite_declaration(ndt, original, types, registered, mode)
}

fn rewrite_declaration(
    ndt: &mut NamedDataType,
    original: &NamedDataType,
    types: &Types,
    registered: &HashMap<NamedReference, SplitHandles>,
    phase: PhaseRewrite,
) -> Result<(), Error> {
    if let Some(ty) = &mut ndt.ty {
        rewrite_datatype_for_phase(ty, phase, types, registered, Some(&original.name))?;
    }
    // Most declarations borrow a static parameter list. Only copy it when a bound or default actually needs a wire representation.
    if ndt
        .generics
        .iter()
        .any(|parameter| parameter.datatypes().next().is_some())
    {
        for parameter in ndt.generics.to_mut() {
            let name = &parameter.name;
            for (ty, step) in [
                (
                    parameter.bound.as_deref_mut(),
                    ProjectionStep::Bound as fn(_) -> _,
                ),
                (parameter.default.as_mut(), ProjectionStep::Default),
            ] {
                if let Some(ty) = ty {
                    rewrite_datatype_for_phase(ty, phase, types, registered, None).map_err(
                        |error| error.at(step(specta::datatype::Generic::new(name.clone()))),
                    )?;
                }
            }
        }
    }
    Ok(())
}

fn rewrite_datatype_for_phase(
    ty: &mut DataType,
    mode: PhaseRewrite,
    original_types: &Types,
    registered: &HashMap<NamedReference, SplitHandles>,
    container_name: Option<&str>,
) -> Result<(), Error> {
    rewrite_datatype_for_phase_inner(
        ty,
        mode,
        original_types,
        registered,
        container_name,
        &mut HashSet::new(),
    )?;
    defer_fully_optional_alias_unions(ty);
    Ok(())
}

/// Points every reference to a split declaration at the generated twin.
///
/// The structural rewrites run before the twins exist because they derive a
/// container's shape from the *referenced* declarations' original bodies — an
/// internally tagged variant refuses to merge a payload that is already a
/// phase wrapper — so a reference is all that is left once the handles exist.
/// Walking for that alone skips the attribute parsing and container rewriting
/// a second pass over the same bodies would repeat.
struct SplitReferenceRemap<'a> {
    phase: Phase,
    original_types: &'a Types,
    registered: &'a HashMap<NamedReference, SplitHandles>,
}

impl SplitReferenceRemap<'_> {
    fn datatype(&self, ty: &mut DataType) {
        let fields = |fields: &mut Fields| self.fields(fields);

        match ty {
            DataType::Struct(strct) => fields(&mut strct.fields),
            DataType::Enum(enm) => enm
                .variants
                .iter_mut()
                .for_each(|(_, variant)| fields(&mut variant.fields)),
            DataType::Tuple(tuple) => tuple.elements.iter_mut().for_each(|ty| self.datatype(ty)),
            DataType::List(list) => self.datatype(&mut list.ty),
            DataType::Map(map) => {
                self.datatype(map.key_ty_mut());
                self.datatype(map.value_ty_mut());
            }
            DataType::Intersection(types) => types.iter_mut().for_each(|ty| self.datatype(ty)),
            DataType::Nullable(inner) => self.datatype(inner),
            DataType::Reference(Reference::Named(reference)) => {
                if let NamedReferenceType::Inline { dt, .. } = &mut reference.inner {
                    self.datatype(dt);
                }

                let Some(declaration) = self.original_types.get(reference) else {
                    return;
                };
                if let Some(handles) = self.registered.get(&declaration_key(reference)) {
                    handles.retarget(reference, declaration, self.phase);
                }
                for dt in reference.arguments_mut() {
                    self.datatype(dt);
                }
            }
            DataType::Reference(Reference::Opaque(_))
            | DataType::Generic(_)
            | DataType::Primitive(_) => {}
        }
    }

    fn fields(&self, fields: &mut Fields) {
        let walk = |field: &mut Field| {
            if let Some(ty) = field.ty.as_mut() {
                self.datatype(ty);
            }
        };

        match fields {
            Fields::Unit => {}
            Fields::Unnamed(unnamed) => unnamed.fields.iter_mut().for_each(walk),
            Fields::Named(named) => named.fields.iter_mut().for_each(|(_, field)| walk(field)),
        }
    }
}

fn rewrite_datatype_for_phase_inner(
    ty: &mut DataType,
    mode: PhaseRewrite,
    original_types: &Types,
    registered: &HashMap<NamedReference, SplitHandles>,
    container_name: Option<&str>,
    expanding_flattened: &mut HashSet<(NamedReference, String)>,
) -> Result<(), Error> {
    // Follow each wire override before lowering fields. Its step identifies which part of the original input failed even after the working copy has been replaced.
    let selected = match resolve_phased_type(ty, mode, "type")? {
        Some((phase, resolved)) => Some((ProjectionStep::Phase(phase), resolved)),
        None => select_conversion_target(ty, mode)?
            .filter(|(_, converted)| converted != ty)
            .map(|(conversion, converted)| (ProjectionStep::Conversion(conversion), converted)),
    };
    if let Some((step, converted)) = selected {
        *ty = converted;
        return rewrite_datatype_for_phase_inner(
            ty,
            mode,
            original_types,
            registered,
            container_name,
            expanding_flattened,
        )
        .map_err(|error| error.at(step));
    }

    match ty {
        DataType::Struct(s) => {
            let container_attrs = SerdeContainerAttrs::from_attributes(&s.attributes)?;
            let container_default = container_attrs.as_ref().is_some_and(|attrs| attrs.default);
            let container_tag = container_attrs
                .as_ref()
                .and_then(|attrs| attrs.tag.as_ref())
                .cloned();
            let container_transparent = container_attrs.is_some_and(|attrs| attrs.transparent);
            let container_rename_all = container_rename_all_rule(
                &s.attributes,
                mode,
                "struct rename_all",
                container_name.unwrap_or("<anonymous struct>"),
            )?;

            // A `#[serde(transparent)]` struct serializes as its sole live
            // field's bare value regardless of declared arity, so it is
            // exempt from the declared-arity tuple rewrite below.
            let original_unnamed_arity = match &s.fields {
                Fields::Unnamed(unnamed) if !container_transparent => Some(unnamed.fields.len()),
                Fields::Unit | Fields::Named(_) | Fields::Unnamed(_) => None,
            };
            let conditional_omission_applies = !container_transparent
                && !matches!(&s.fields, Fields::Unnamed(unnamed) if unnamed.fields.len() == 1);

            rewrite_fields_for_phase(
                &mut s.fields,
                mode,
                original_types,
                registered,
                container_rename_all,
                container_default,
                // Generated arity-preserving payloads keep their skipped
                // `ty: None` slots across later passes; see
                // `specta_serde:preserved_arity_payload`.
                s.attributes
                    .contains_key("specta_serde:preserved_arity_payload"),
                conditional_omission_applies,
            )?;

            // A declared-multi-field tuple struct stays an array even when
            // `#[serde(skip)]` reduces it to exactly one live field: serde
            // still serializes it as `[value]`, not a bare `value`. The
            // latter is only correct for a *genuine* single-field (newtype)
            // struct, which `Fields::Unnamed` already renders bare by
            // design. Rewriting the live field(s) into a `DataType::Tuple`
            // forces array rendering regardless of the live count.
            // (Exporters must render named `Tuple` definitions -- see
            // specta-swift's `export_type`, which treats them as tuple
            // structs.)
            let live_unnamed_types = match (original_unnamed_arity, &s.fields) {
                (Some(arity), Fields::Unnamed(unnamed))
                    if arity > 1 && unnamed.fields.len() == 1 =>
                {
                    Some(
                        unnamed
                            .fields
                            .iter()
                            .filter_map(|f| f.ty.clone())
                            .collect::<Vec<_>>(),
                    )
                }
                _ => None,
            };
            if let Some(live_unnamed_types) = live_unnamed_types {
                *ty = DataType::Tuple(Tuple::new(live_unnamed_types));
                return Ok(());
            }

            rewrite_struct_repr_for_phase(s, mode, container_name)?;
            normalize_container_attrs_for_phase(&mut s.attributes, mode)?;
            if let Some(intersection) = lower_flattened_struct_inner(
                s,
                mode,
                original_types,
                registered,
                expanding_flattened,
            )? {
                *ty = intersection;
                return Ok(());
            }
            let relaxed_names = container_tag.map(|tag| FlattenedKeys {
                exact: HashSet::from([tag]),
                any: false,
            });
            if let Some(intersection) = lower_record_aliases(s, mode, relaxed_names.as_ref())? {
                *ty = intersection;
            }
        }
        DataType::Enum(e) => {
            filter_enum_variants_for_phase(e, mode)?;
            let container_attrs = SerdeContainerAttrs::from_attributes(&e.attributes)?;
            let repr = EnumRepr::from_attrs(&e.attributes)?;

            for (variant_name, variant) in &mut e.variants {
                let rename_rule =
                    enum_variant_field_rename_rule(&container_attrs, variant, mode, variant_name)?;
                let conditional_omission_applies = !matches!(
                    &variant.fields,
                    Fields::Unnamed(unnamed) if unnamed.fields.len() == 1
                );

                rewrite_fields_for_phase(
                    &mut variant.fields,
                    mode,
                    original_types,
                    registered,
                    rename_rule,
                    false,
                    true,
                    conditional_omission_applies,
                )
                .map_err(|error| error.at(ProjectionStep::Variant(variant_name.to_string())))?;

                // A named variant payload with `#[serde(flatten)]` merges the
                // flattened field's keys into the payload object, exactly like
                // a named struct. Lower it through the same struct pipeline
                // (flatten plus field aliases) here, once, before the
                // representation-specific transform wraps it. Doing it here -
                // rather than inside `variant_payload_field` - keeps every
                // representation (external, adjacent, untagged, and
                // per-variant `#[serde(untagged)]`) on one shared routine and
                // never depends on a later rewrite pass visiting the generated
                // payload. A plain internally tagged variant is excluded
                // because `transform_internal_variant` lowers flatten itself,
                // in context with the container's tag key; a variant-level
                // `#[serde(untagged)]` drops that tag, so it is lowered here.
                let has_flattened = matches!(&variant.fields, Fields::Named(named)
                    if named.fields.iter().any(|(_, field)| field_is_flattened(field)));
                let internal_variant = matches!(&repr, EnumRepr::Internal { .. });
                let variant_is_untagged = SerdeVariantAttrs::from_attributes(&variant.attributes)?
                    .is_some_and(|attrs| attrs.untagged);

                let lowered = if has_flattened && (!internal_variant || variant_is_untagged) {
                    let mut strct = Struct::unit();
                    std::mem::swap(&mut strct.fields, &mut variant.fields);
                    lower_flattened_struct_inner(
                        &mut strct,
                        mode,
                        original_types,
                        registered,
                        expanding_flattened,
                    )?
                } else if has_flattened {
                    // A plain internally tagged variant: `transform_internal_variant`
                    // lowers flatten (and its aliases) itself, in context with
                    // the tag key, so lowering again here would double-apply it.
                    None
                } else {
                    lower_field_aliases_for_phase(&mut variant.fields, mode, true)?
                };

                if let Some(mut lowered) = lowered {
                    if (!internal_variant || variant_is_untagged)
                        && container_attrs
                            .as_ref()
                            .is_some_and(|attrs| attrs.deny_unknown_fields)
                    {
                        close_object(&mut lowered);
                    }
                    variant.fields = unnamed_variant(vec![Field::new(lowered)]).fields;
                }
            }

            if rewrite_identifier_enum_for_phase(e, mode, original_types, registered)? {
                return Ok(());
            }

            rewrite_enum_repr_for_phase(e, mode, original_types)?;
            normalize_enum_attrs_for_phase(e, mode)?;
        }
        DataType::Tuple(tuple) => {
            for (index, ty) in tuple.elements.iter_mut().enumerate() {
                rewrite_datatype_for_phase_inner(
                    ty,
                    mode,
                    original_types,
                    registered,
                    None,
                    expanding_flattened,
                )
                .map_err(|error| error.at(ProjectionStep::Index(index)))?;
            }
        }
        DataType::List(list) => {
            if mode == PhaseRewrite::Deserialize {
                project_set(list, Phase::Deserialize);
            }
            rewrite_datatype_for_phase_inner(
                &mut list.ty,
                mode,
                original_types,
                registered,
                None,
                expanding_flattened,
            )
            .map_err(|error| error.at(ProjectionStep::ListItem))?;
        }
        DataType::Map(map) => {
            rewrite_datatype_for_phase_inner(
                map.key_ty_mut(),
                mode,
                original_types,
                registered,
                None,
                expanding_flattened,
            )
            .map_err(|error| error.at(ProjectionStep::MapKey))?;
            rewrite_datatype_for_phase_inner(
                map.value_ty_mut(),
                mode,
                original_types,
                registered,
                None,
                expanding_flattened,
            )
            .map_err(|error| error.at(ProjectionStep::MapValue))?;
        }
        DataType::Intersection(types_) => {
            for (index, ty) in types_.iter_mut().enumerate() {
                rewrite_datatype_for_phase_inner(
                    ty,
                    mode,
                    original_types,
                    registered,
                    None,
                    expanding_flattened,
                )
                .map_err(|error| error.at(ProjectionStep::Intersection(index)))?;
            }
        }
        DataType::Nullable(inner) => rewrite_datatype_for_phase_inner(
            inner,
            mode,
            original_types,
            registered,
            None,
            expanding_flattened,
        )
        .map_err(|error| error.at(ProjectionStep::Nullable))?,
        DataType::Reference(Reference::Named(reference)) => {
            if let NamedReferenceType::Inline { dt, .. } = &mut reference.inner {
                rewrite_datatype_for_phase_inner(
                    dt,
                    mode,
                    original_types,
                    registered,
                    None,
                    expanding_flattened,
                )?;
            }

            let Some(declaration) = original_types.get(reference) else {
                return Ok(());
            };
            // Before the two directional declarations are registered, the reference still resolves to its original target. Its arguments can need their own rewrites in either pass.
            if !registered.is_empty()
                && let Some(handles) = registered.get(&declaration_key(reference))
            {
                let phase = match mode {
                    PhaseRewrite::Serialize => Phase::Serialize,
                    PhaseRewrite::Deserialize => Phase::Deserialize,
                    PhaseRewrite::Unified => {
                        return Err(Error::invalid_phased_type_usage(
                            declaration.name.to_string(),
                            ProjectionIssue::SplitReference(reference.clone()),
                        ));
                    }
                };
                handles.retarget(reference, declaration, phase);
            }
            let rewritten = reference
                .arguments_mut()
                .enumerate()
                .try_for_each(|(index, dt)| {
                    rewrite_datatype_for_phase_inner(
                        dt,
                        mode,
                        original_types,
                        registered,
                        None,
                        expanding_flattened,
                    )
                    .map_err(|error| (index, error))
                });
            if let Err((index, error)) = rewritten {
                // The callback can edit a datatype but cannot change its slot. Borrow the parameter only on failure, after the mutable iterator releases the reference.
                let Some((parameter, _)) = reference.generics().get(index) else {
                    return Err(error);
                };
                return Err(error.at(ProjectionStep::Generic(parameter.clone())));
            }
        }
        DataType::Reference(Reference::Opaque(_))
        | DataType::Generic(_)
        | DataType::Primitive(_) => {}
    }

    Ok(())
}

fn lower_flattened_struct(
    strct: &mut Struct,
    mode: PhaseRewrite,
    original_types: &Types,
    registered: &HashMap<NamedReference, SplitHandles>,
) -> Result<Option<DataType>, Error> {
    lower_flattened_struct_inner(strct, mode, original_types, registered, &mut HashSet::new())
}

fn lower_flattened_struct_inner(
    strct: &mut Struct,
    mode: PhaseRewrite,
    original_types: &Types,
    registered: &HashMap<NamedReference, SplitHandles>,
    expanding_flattened: &mut HashSet<(NamedReference, String)>,
) -> Result<Option<DataType>, Error> {
    let Fields::Named(named) = &mut strct.fields else {
        return Ok(None);
    };

    let has_flattened = named
        .fields
        .iter()
        .any(|(_, field)| field_is_flattened(field));
    if !has_flattened {
        return Ok(None);
    }

    let mut surrounding_keys = FlattenedKeys::default();
    let mut flattened_key_counts = HashMap::<String, usize>::new();
    for (name, field) in &named.fields {
        let Some(ty) = &field.ty else {
            continue;
        };
        if field_is_flattened(field) {
            let mut keys = FlattenedKeys::default();
            collect_flattened_keys(
                ty,
                mode,
                original_types,
                &mut FlattenedAliasVisits::default(),
                &mut keys,
            );
            for key in keys.exact {
                *flattened_key_counts.entry(key).or_default() += 1;
            }
            surrounding_keys.any |= keys.any;
        } else {
            surrounding_keys.exact.insert(name.to_string());
        }
    }
    // Keep the original fields for the error before moving them into the intersection. A record made entirely of flattened fields has no base to carry the policy. An open map has no finite set of keys to check against it.
    if strct
        .attributes
        .contains_key("serde:container:deny_unknown_fields")
        && !strct
            .attributes
            .contains_key("specta_serde:flattened_payload")
        && (surrounding_keys.exact.is_empty() || surrounding_keys.any)
    {
        return Err(Error::unsupported_strict_flatten(
            named.clone(),
            surrounding_keys.exact.is_empty(),
            surrounding_keys.any,
        ));
    }
    surrounding_keys.exact.extend(
        flattened_key_counts
            .into_iter()
            .filter_map(|(key, count)| (count > 1).then_some(key)),
    );

    let fields = std::mem::take(&mut named.fields);
    let mut base = Struct::named();
    let mut mandatory = Vec::new();
    let mut optional = Vec::new();

    for (name, field) in fields {
        if field_is_flattened(&field) {
            if let Some(ty) = field.ty {
                // `#[serde(flatten)]` on an `Option<T>` (or `Option<Option<T>>`,
                // which serde flattens identically) contributes nothing when
                // `None` and `T`'s fields when `Some`. Track it separately so
                // it can become a union branch instead of being merged
                // unconditionally into the intersection - see
                // `flatten_intersection_with_optionals` for why.
                let (ty, was_nullable) = strip_nullable(ty);
                let optional_payload =
                    was_nullable || flattened_payload_is_optional(&ty, original_types, mode)?;
                let mut ty = flattened_payload_datatype_inner(
                    ty,
                    mode,
                    original_types,
                    registered,
                    expanding_flattened,
                )?;
                if matches!(mode, PhaseRewrite::Unified) {
                    relax_alias_exclusions(&mut ty, &surrounding_keys);
                }
                if field
                    .attributes
                    .contains_key("specta_serde:conditional_omission")
                    || optional_payload
                {
                    optional.push(ty);
                } else {
                    mandatory.push(ty);
                }
            }
        } else {
            base.field_mut(name, field);
        }
    }

    let mut base = base.build_struct();
    if matches!(&base.fields, Fields::Named(named) if !named.fields.is_empty()) {
        base.attributes = strct.attributes.clone();
        let mut flattened_keys = FlattenedKeys::default();
        for ty in mandatory.iter().chain(&optional) {
            collect_flattened_keys(
                ty,
                mode,
                original_types,
                &mut FlattenedAliasVisits::default(),
                &mut flattened_keys,
            );
        }
        let base = lower_record_aliases(
            &mut base,
            mode,
            matches!(mode, PhaseRewrite::Unified).then_some(&flattened_keys),
        )?
        .unwrap_or(DataType::Struct(base));
        // A record with aliases already has an intersection. Keep its parts beside the flattened fields so exporters check unknown keys against the entire record.
        match base {
            DataType::Intersection(mut parts) => {
                parts.append(&mut mandatory);
                mandatory = parts;
            }
            other => mandatory.insert(0, other),
        }
    }

    Ok(Some(flatten_intersection_with_optionals(
        mandatory, optional,
    )))
}

/// The contextual map-shaped representation of a flattened value, when the
/// value is (or wraps) an externally tagged enum whose standalone rendering
/// cannot be merged into the surrounding object.
///
/// A newtype struct or `#[serde(transparent)]` container is invisible to
/// serde's `FlatMapSerializer`, and an `Option` only decides whether anything
/// is contributed, so all of them are followed here to find the enum that
/// actually produces the entries.
fn flatten_contextual_external_enum(
    ty: &DataType,
    types: &Types,
    mode: PhaseRewrite,
) -> Result<Option<DataType>, Error> {
    fn walk(
        ty: &DataType,
        types: &Types,
        mode: PhaseRewrite,
        seen: &mut HashSet<Reference>,
    ) -> Result<Option<DataType>, Error> {
        match ty {
            DataType::Nullable(payload) => walk(payload, types, mode, seen),
            DataType::Enum(enm) => {
                if !enm
                    .attributes
                    .contains_key("specta_serde:enum_repr_rewritten")
                    && matches!(EnumRepr::from_attrs(&enm.attributes)?, EnumRepr::External)
                    && external_enum_requires_contextual_rewrite(enm, mode)?
                {
                    return external_enum_tagged_payload_datatype(enm, types, mode, false)
                        .map(Some);
                }
                Ok(None)
            }
            DataType::Struct(strct) => match transparent_struct_payload(strct, mode)? {
                Some(payload) => walk(payload, types, mode, seen),
                None => Ok(None),
            },
            DataType::Reference(Reference::Named(reference)) => {
                let key = Reference::Named(reference.clone());
                if !seen.insert(key.clone()) {
                    return Ok(None);
                }

                let body = match &reference.inner {
                    NamedReferenceType::Inline { dt, .. } => Some((**dt).clone()),
                    NamedReferenceType::Reference { .. } | NamedReferenceType::Recursive(_) => {
                        types.get(reference).and_then(|ndt| ndt.ty.clone())
                    }
                };
                let result = match body {
                    Some(mut body) => {
                        substitute_generics(&mut body, reference.generics());
                        walk(&body, types, mode, seen)
                    }
                    None => Ok(None),
                };
                seen.remove(&key);
                result
            }
            DataType::Intersection(_)
            | DataType::Tuple(_)
            | DataType::Map(_)
            | DataType::List(_)
            | DataType::Primitive(_)
            | DataType::Generic(_)
            | DataType::Reference(Reference::Opaque(_)) => Ok(None),
        }
    }

    walk(ty, types, mode, &mut HashSet::new())
}

fn flattened_payload_datatype(
    ty: DataType,
    mode: PhaseRewrite,
    original_types: &Types,
    registered: &HashMap<NamedReference, SplitHandles>,
) -> Result<DataType, Error> {
    flattened_payload_datatype_inner(ty, mode, original_types, registered, &mut HashSet::new())
}

fn flattened_payload_datatype_inner(
    ty: DataType,
    mode: PhaseRewrite,
    original_types: &Types,
    registered: &HashMap<NamedReference, SplitHandles>,
    expanding_flattened: &mut HashSet<(NamedReference, String)>,
) -> Result<DataType, Error> {
    let DataType::Reference(Reference::Named(reference)) = &ty else {
        return Ok(ty);
    };
    let Some(mut referenced) = original_types.get(reference) else {
        return Ok(ty);
    };
    let mut key = declaration_key(reference);
    let Some(mut payload) = referenced.ty.clone() else {
        return Ok(ty);
    };
    substitute_generics(&mut payload, reference.generics());
    if let Some(converted) = conversion_datatype_for_mode(&payload, mode)? {
        payload = converted;
        if let DataType::Reference(Reference::Named(reference)) = &payload
            && let Some(converted) = original_types.get(reference)
            && let Some(mut converted_payload) = converted.ty.clone()
        {
            substitute_generics(&mut converted_payload, reference.generics());
            referenced = converted;
            key = declaration_key(reference);
            payload = converted_payload;
        }
    }
    // A flattened externally tagged enum is a map on the wire: serde's
    // `FlatMapSerializer` writes each variant's discriminant as an object key,
    // including a unit variant (`{"V":null}`), instead of the bare string the
    // enum renders as on its own. Whenever that contextual representation
    // differs (unit, `other`, `untagged` or hidden-payload variants), the
    // named reference cannot be intersected as-is.
    //
    // An inline reference carries its own already-instantiated body, which
    // the declaration lookup above cannot see (it returns the generic
    // declaration), so prefer it when present.
    let contextual_payload = match &reference.inner {
        NamedReferenceType::Inline { dt, .. } => dt.as_ref(),
        NamedReferenceType::Reference { .. } | NamedReferenceType::Recursive(_) => &payload,
    };
    if let Some(contextual) =
        flatten_contextual_external_enum(contextual_payload, original_types, mode)?
    {
        return Ok(contextual);
    }
    if !datatype_has_flattened_aliases(
        &payload,
        mode,
        original_types,
        &mut FlattenedAliasVisits::default(),
    ) {
        return Ok(ty);
    }
    match &mut payload {
        DataType::Struct(strct) => {
            strct
                .attributes
                .insert("specta_serde:flattened_payload", true);
        }
        DataType::Enum(enm) => {
            enm.attributes
                .insert("specta_serde:flattened_payload", true);
        }
        _ => return Ok(ty),
    }

    let identity = (key, format!("{payload:?}"));
    if !expanding_flattened.insert(identity.clone()) {
        return Ok(ty);
    }
    let result = rewrite_datatype_for_phase_inner(
        &mut payload,
        mode,
        original_types,
        registered,
        Some(referenced.name.as_ref()),
        expanding_flattened,
    );
    expanding_flattened.remove(&identity);
    result?;
    Ok(payload)
}

/// A flattened payload whose aliases are still to be checked, and the guard
/// entry that must be released once the payload and everything it reaches are
/// done.
///
/// The guard is taken when a payload is reached, not when it is queued, so a
/// queued sibling never looks like an ancestor and the walk sees the same
/// active chain the recursive version did.
enum FlattenedAliasWork {
    Payload(DataType, (NamedReference, Vec<DataType>)),
    Exit((NamedReference, Vec<DataType>)),
}

fn datatype_has_flattened_aliases(
    ty: &DataType,
    mode: PhaseRewrite,
    types: &Types,
    visited: &mut FlattenedAliasVisits,
) -> bool {
    let mut work = Vec::new();
    let mut found = datatype_has_flattened_aliases_inner(ty, mode, types, &mut work);

    // A chain of flattened declarations used to nest once per link here.
    while let Some(item) = work.pop() {
        match item {
            FlattenedAliasWork::Exit(identity) => visited.exit(&identity),
            // Nothing was entered for a payload that is never walked.
            FlattenedAliasWork::Payload(..) if found => {}
            FlattenedAliasWork::Payload(payload, identity) => {
                if !visited.enter(identity.clone()) {
                    continue;
                }
                work.push(FlattenedAliasWork::Exit(identity));
                if datatype_has_flattened_aliases_inner(&payload, mode, types, &mut work) {
                    found = true;
                }
            }
        }
    }

    found
}

fn datatype_has_flattened_aliases_inner(
    ty: &DataType,
    mode: PhaseRewrite,
    types: &Types,
    work: &mut Vec<FlattenedAliasWork>,
) -> bool {
    match ty {
        DataType::Struct(strct) => fields_have_flattened_aliases(&strct.fields, mode, types, work),
        DataType::Enum(enm) => {
            let representation_flattens_payloads = matches!(
                EnumRepr::from_attrs(&enm.attributes),
                Ok(EnumRepr::Untagged | EnumRepr::Internal { .. })
            );
            enm.variants.iter().any(|(_, variant)| {
                let variant_is_untagged = SerdeVariantAttrs::from_attributes(&variant.attributes)
                    .ok()
                    .flatten()
                    .is_some_and(|attrs| attrs.untagged);
                if !representation_flattens_payloads && !variant_is_untagged {
                    return false;
                }

                match &variant.fields {
                    Fields::Named(_) => {
                        fields_have_flattened_aliases(&variant.fields, mode, types, work)
                    }
                    Fields::Unnamed(fields) => fields.fields.iter().any(|field| {
                        field.ty.as_ref().is_some_and(|ty| {
                            datatype_has_flattened_aliases_inner(ty, mode, types, work)
                        })
                    }),
                    Fields::Unit => false,
                }
            })
        }
        DataType::Nullable(inner) => datatype_has_flattened_aliases_inner(inner, mode, types, work),
        DataType::Reference(Reference::Named(reference)) => {
            if let NamedReferenceType::Inline { dt, .. } = &reference.inner {
                return datatype_has_flattened_aliases_inner(dt, mode, types, work);
            }
            let Some(referenced) = types.get(reference) else {
                return false;
            };
            let identity = (
                declaration_key(reference),
                reference
                    .generics()
                    .iter()
                    .map(|(_, ty)| ty.clone())
                    .collect(),
            );
            let Some(body) = referenced.ty.as_ref() else {
                return false;
            };
            let mut body = body.clone();
            substitute_generics(&mut body, reference.generics());
            if let Ok(Some(converted)) = conversion_datatype_for_mode(&body, mode) {
                body = converted;
            }
            work.push(FlattenedAliasWork::Payload(body, identity));
            false
        }
        _ => false,
    }
}

fn fields_have_flattened_aliases(
    fields: &Fields,
    mode: PhaseRewrite,
    types: &Types,
    work: &mut Vec<FlattenedAliasWork>,
) -> bool {
    let Fields::Named(fields) = fields else {
        return false;
    };

    fields.fields.iter().any(|(_, field)| {
        if field.ty.is_some() && field_has_aliases(field) {
            return true;
        }
        if !field_is_flattened(field) {
            return false;
        }

        let Some(ty) = field.ty.as_ref() else {
            return false;
        };
        let (ty, _) = strip_nullable(ty.clone());
        let DataType::Reference(Reference::Named(reference)) = ty else {
            return false;
        };
        let Some(referenced) = types.get(&reference) else {
            return false;
        };
        let identity = (
            declaration_key(&reference),
            reference
                .generics()
                .iter()
                .map(|(_, ty)| ty.clone())
                .collect(),
        );
        let Some(mut payload) = referenced.ty.clone() else {
            return false;
        };
        substitute_generics(&mut payload, reference.generics());
        if let Ok(Some(converted)) = conversion_datatype_for_mode(&payload, mode) {
            payload = converted;
            if let DataType::Reference(Reference::Named(reference)) = &payload
                && let Some(converted) = types.get(reference)
                && let Some(mut converted_payload) = converted.ty.clone()
            {
                substitute_generics(&mut converted_payload, reference.generics());
                payload = converted_payload;
            }
        }
        work.push(FlattenedAliasWork::Payload(payload, identity));
        false
    })
}
#[derive(Default)]
struct FlattenedAliasVisits {
    active: Vec<(NamedReference, Vec<DataType>)>,
}

impl FlattenedAliasVisits {
    fn enter(&mut self, identity: (NamedReference, Vec<DataType>)) -> bool {
        if self.active.iter().any(|active| active == &identity)
            || self.active.iter().any(|(base, previous)| {
                base == &identity.0
                    && previous.len() == identity.1.len()
                    && previous
                        .iter()
                        .zip(&identity.1)
                        .all(|(previous, current)| datatype_contains(current, previous))
                    && previous
                        .iter()
                        .zip(&identity.1)
                        .any(|(previous, current)| previous != current)
            })
        {
            return false;
        }
        self.active.push(identity);
        true
    }

    fn exit(&mut self, identity: &(NamedReference, Vec<DataType>)) {
        let popped = self.active.pop();
        debug_assert_eq!(popped.as_ref(), Some(identity));
    }
}

fn datatype_contains(haystack: &DataType, needle: &DataType) -> bool {
    if haystack == needle {
        return true;
    }
    match haystack {
        DataType::Struct(strct) => fields_contain(&strct.fields, needle),
        DataType::Enum(enm) => enm
            .variants
            .iter()
            .any(|(_, variant)| fields_contain(&variant.fields, needle)),
        DataType::Tuple(tuple) => tuple
            .elements
            .iter()
            .any(|ty| datatype_contains(ty, needle)),
        DataType::List(list) => datatype_contains(&list.ty, needle),
        DataType::Map(map) => {
            datatype_contains(map.key_ty(), needle) || datatype_contains(map.value_ty(), needle)
        }
        DataType::Intersection(types) => types.iter().any(|ty| datatype_contains(ty, needle)),
        DataType::Nullable(inner) => datatype_contains(inner, needle),
        DataType::Reference(Reference::Named(reference)) => {
            reference
                .generics()
                .iter()
                .any(|(_, ty)| datatype_contains(ty, needle))
                || matches!(&reference.inner, NamedReferenceType::Inline { dt, .. } if datatype_contains(dt, needle))
        }
        DataType::Primitive(_)
        | DataType::Generic(_)
        | DataType::Reference(Reference::Opaque(_)) => false,
    }
}

fn fields_contain(fields: &Fields, needle: &DataType) -> bool {
    let contains = |field: &Field| {
        field
            .ty
            .as_ref()
            .is_some_and(|ty| datatype_contains(ty, needle))
    };
    match fields {
        Fields::Named(fields) => fields.fields.iter().any(|(_, field)| contains(field)),
        Fields::Unnamed(fields) => fields.fields.iter().any(contains),
        Fields::Unit => false,
    }
}

/// Strips zero or more layers of `Nullable` (i.e. `Option`) off a `DataType`,
/// reporting whether at least one layer was present. `Option<Option<T>>`
/// flattens the same way `Option<T>` does, so nested `Nullable`s all collapse
/// to a single "this part is optional" flag.
fn strip_nullable(mut ty: DataType) -> (DataType, bool) {
    let mut was_nullable = false;
    while let DataType::Nullable(inner) = ty {
        was_nullable = true;
        ty = *inner;
    }
    (ty, was_nullable)
}

/// The payload a newtype or `#[serde(transparent)]` struct delegates its
/// serialization to, when it has exactly one live field.
///
/// serde's `FlatMapSerializer` forwards through both shapes, so they are
/// invisible when a value is flattened.
fn transparent_struct_payload(
    strct: &Struct,
    mode: PhaseRewrite,
) -> Result<Option<&DataType>, Error> {
    let transparent = SerdeContainerAttrs::from_attributes(&strct.attributes)?
        .is_some_and(|attrs| attrs.transparent);
    let newtype = matches!(&strct.fields, Fields::Unnamed(unnamed) if unnamed.fields.len() == 1);
    if !transparent && !newtype {
        return Ok(None);
    }

    let mut live = Vec::new();
    match &strct.fields {
        Fields::Unit => {}
        Fields::Unnamed(unnamed) => {
            for field in &unnamed.fields {
                if should_skip_field_for_mode(field, mode)? {
                    continue;
                }
                let Some(ty) = &field.ty else {
                    return Ok(None);
                };
                live.push(ty);
            }
        }
        Fields::Named(named) => {
            for (_, field) in &named.fields {
                if should_skip_field_for_mode(field, mode)? {
                    continue;
                }
                let Some(ty) = &field.ty else {
                    return Ok(None);
                };
                live.push(ty);
            }
        }
    }

    Ok(match live.as_slice() {
        [ty] => Some(*ty),
        _ => None,
    })
}

/// Whether a flattened payload can contribute nothing to the surrounding
/// object: an `Option` visible at the top of the value after delegating
/// through newtype and `#[serde(transparent)]` wrappers.
///
/// Only a top-level [`DataType::Nullable`] is visible directly, but serde's
/// `FlatMapSerializer` also forwards through those wrappers. A field like
/// `Wrapper(Option<T>)` therefore behaves exactly like `Option<T>` when
/// flattened (`None` adds no fields), and treating it as mandatory would reject
/// serde's own `None` output.
fn flattened_payload_is_optional(
    ty: &DataType,
    types: &Types,
    mode: PhaseRewrite,
) -> Result<bool, Error> {
    fn inner(
        ty: &DataType,
        types: &Types,
        mode: PhaseRewrite,
        seen: &mut HashSet<Reference>,
    ) -> Result<bool, Error> {
        match ty {
            DataType::Nullable(_) => Ok(true),
            DataType::Struct(strct) => match transparent_struct_payload(strct, mode)? {
                Some(payload) => inner(payload, types, mode, seen),
                None => Ok(false),
            },
            DataType::Reference(Reference::Named(reference)) => {
                let key = Reference::Named(reference.clone());
                if !seen.insert(key.clone()) {
                    return Ok(false);
                }

                let body = match &reference.inner {
                    NamedReferenceType::Inline { dt, .. } => Some((**dt).clone()),
                    NamedReferenceType::Reference { .. } | NamedReferenceType::Recursive(_) => {
                        types.get(reference).and_then(|ndt| ndt.ty.clone())
                    }
                };
                let result = match body {
                    Some(mut body) => {
                        substitute_generics(&mut body, reference.generics());
                        inner(&body, types, mode, seen)
                    }
                    None => Ok(false),
                };
                seen.remove(&key);
                result
            }
            DataType::Enum(_)
            | DataType::Intersection(_)
            | DataType::Tuple(_)
            | DataType::Map(_)
            | DataType::List(_)
            | DataType::Primitive(_)
            | DataType::Generic(_)
            | DataType::Reference(Reference::Opaque(_)) => Ok(false),
        }
    }

    inner(ty, types, mode, &mut HashSet::new())
}

/// How many optional flattened parts may be expanded into explicit subset
/// branches. Four parts already need sixteen branches and the count doubles
/// from there, so past this point the factored form below is used instead.
const MAX_EXPANDED_OPTIONAL_PARTS: usize = 4;

/// Builds the `DataType` for a flattened intersection where some parts can be
/// absent because they are `Option<T>` or use `skip_serializing_if`.
///
/// Serde contributes nothing for a flattened `Option<T>` field when it's
/// `None`, and merges `T`'s fields when it's `Some`. Naively intersecting the
/// field's `Nullable(T)` type (i.e. `Base & T | null`) is wrong in both
/// directions: the wire value is never bare `null`, and legitimate `None`
/// output (base fields only) wouldn't satisfy `T`'s required fields.
///
/// Instead, every optional part becomes a branch in a union: for each subset
/// of the optional parts we emit `mandatory & <subset>` (an empty subset with
/// no mandatory parts becomes an empty struct), so the result is exactly the
/// set of shapes serde can actually produce. With no optional parts this
/// degrades to the plain intersection that existed before this function was
/// introduced.
///
/// The union stays the *outermost* type (`(Base & Inner) | Base`):
/// TypeScript's `&` binds tighter than `|`, so an intersection nested inside
/// a union never needs parens. The factored form below is the mirror image,
/// and relies on the TypeScript exporter parenthesising a union operand inside
/// an intersection.
///
/// Past [`MAX_EXPANDED_OPTIONAL_PARTS`] the subset expansion is replaced by
/// [`flatten_intersection_factored`], which describes the same set in output
/// that grows linearly rather than with `2^n`.
///
/// The branch without an optional part leans on TypeScript's structural
/// typing when *deserializing*: a value carrying only a strict subset of a
/// part's required fields still satisfies the part-less branch, even though
/// serde would reject it. Guarding against that would need `field?: never`
/// markers for each of the part's fields (like the untagged-enum lowering
/// emits), but the part is usually an unresolved [`Reference`] whose fields
/// aren't known here.
fn flatten_intersection_with_optionals(
    mandatory: Vec<DataType>,
    optional: Vec<DataType>,
) -> DataType {
    if optional.is_empty() {
        return DataType::Intersection(mandatory);
    }

    if optional.len() > MAX_EXPANDED_OPTIONAL_PARTS {
        return flatten_intersection_factored(mandatory, optional);
    }

    let branch_count = 1usize << optional.len();
    let mut branches = Vec::with_capacity(branch_count);
    for mask in (0..branch_count).rev() {
        let mut parts = mandatory.clone();
        for (idx, part) in optional.iter().enumerate() {
            if mask & (1 << idx) != 0 {
                parts.push(part.clone());
            }
        }

        branches.push(collapse_intersection(parts));
    }

    optional_flatten_union(branches)
}

/// The same set of shapes as the subset expansion, written as a product.
///
/// `(Base & T1 | Base) & (Base & T2 | Base) & ...` distributes to exactly the
/// branches above, in `n` factors instead of `2^n`. The absent branch has to
/// be the mandatory part itself: an empty struct renders as
/// `Record<string, never>`, which forbids *every* key, so
/// `Base & (T1 | {})` would drop the branch where `T1` is absent.
///
/// Each factor keeps the "present" branch a complete object (mandatory plus
/// the part) so that exporters which annotate a present/absent union - see
/// `specta_serde:optional_flatten_union` - still see one key set per branch
/// and can mark the absent part's keys as forbidden.
///
/// With no mandatory part there is nothing to reuse as the absent branch, and
/// the data model has no top object type to stand in for one. The empty
/// struct then only covers the all-absent case, so a value carrying exactly
/// one part would fall outside the product; those values are listed
/// explicitly alongside it.
fn flatten_intersection_factored(mandatory: Vec<DataType>, optional: Vec<DataType>) -> DataType {
    let absent = if mandatory.is_empty() {
        Struct::named().build()
    } else {
        collapse_intersection(mandatory.clone())
    };

    let factors = optional
        .iter()
        .map(|part| {
            let present = if mandatory.is_empty() {
                part.clone()
            } else {
                let mut parts = mandatory.clone();
                parts.push(part.clone());
                DataType::Intersection(parts)
            };
            optional_flatten_union(vec![present, absent.clone()])
        })
        .collect::<Vec<_>>();

    if !mandatory.is_empty() {
        return DataType::Intersection(factors);
    }

    let mut branches = Vec::with_capacity(optional.len() + 2);
    branches.push(absent);
    branches.extend(optional);
    branches.push(DataType::Intersection(factors));
    optional_flatten_union(branches)
}

/// Collapses intersection parts into the narrowest node that renders the same:
/// no parts is the empty object, a single part needs no intersection wrapper.
fn collapse_intersection(mut parts: Vec<DataType>) -> DataType {
    match parts.len() {
        0 => Struct::named().build(),
        1 => parts.remove(0),
        _ => DataType::Intersection(parts),
    }
}

/// Wraps branches in the synthetic present/absent union the exporters
/// understand.
fn optional_flatten_union(branches: Vec<DataType>) -> DataType {
    let mut union = Enum::default();
    union.variants = branches
        .into_iter()
        .map(|branch| (Cow::Borrowed(""), unnamed_variant(vec![Field::new(branch)])))
        .collect();
    // This synthetic present/absent union is already in its final exported
    // shape; see `specta_serde:enum_repr_rewritten`. Without this, a later rewrite
    // pass (e.g. walking into this enum while it is nested inside another
    // variant's payload, or `PhasesFormat`'s unchanged-declaration pass) would
    // treat this union as an unrewritten user-authored enum and externally tag
    // it, double-wrapping (or, for unnamed/empty variant names as here,
    // erroring on export).
    union
        .attributes
        .insert("specta_serde:enum_repr_rewritten", true);
    union
        .attributes
        .insert("specta_serde:optional_flatten_union", true);
    DataType::Enum(union)
}

/// Replaces a reference to a declaration whose flattened generic parameter is
/// instantiated with an optional type with the declaration body specialised for
/// that instantiation.
///
/// The declaration keeps `Base & T`, which is correct for every non-optional
/// `T`, so references with a concrete non-optional argument stay named. When
/// `T` is an `Option`, however, substituting it into the intersection gives
/// `Base & (X | null)`. Serde contributes nothing for a flattened `None`, so
/// the correct shape is `(Base & X) | Base`; intersecting the nullable lets
/// TypeScript's precedence rules produce `(Base & X) | null`, which rejects
/// serde's own `None` output. This inlines the body only for that instantiation,
/// leaving non-optional uses (and the declaration itself) untouched.
fn specialise_optional_flattened_reference(
    ty: &mut DataType,
    types: &Types,
    expanding: &mut HashSet<Reference>,
) -> bool {
    let DataType::Reference(Reference::Named(reference)) = ty else {
        return false;
    };
    let NamedReferenceType::Reference { generics, .. } = &reference.inner else {
        return false;
    };
    // Only an `Option` argument can make a flattened payload disappear. Every
    // other argument keeps the declaration's `Base & T` correct, so an
    // expression this crate already formats is not expanded for nothing.
    if !generics
        .iter()
        .any(|(_, argument)| matches!(argument, DataType::Nullable(_)))
    {
        return false;
    }
    let Some(body) = types.get(reference).and_then(|ndt| ndt.ty.clone()) else {
        return false;
    };
    let key = Reference::Named(reference.clone());
    if !expanding.insert(key.clone()) {
        return false;
    }
    let mut specialised = body;
    substitute_generics(&mut specialised, generics);
    let changed = normalise_optional_flatten_payloads(&mut specialised, types, expanding);
    expanding.remove(&key);
    if changed {
        *ty = specialised;
    }
    changed
}

/// Applies [`specialise_optional_flattened_reference`] throughout every
/// declaration body, generic bound, and default of a graph `map_types` produced.
///
/// `map_type` specialises the reference it is given, which is how a node
/// inside a declaration used to get it: [`Types::format`] offered each one
/// to `map_type`. The formats now finish declarations in `map_types` and
/// opt out of that walk, so this does the same at every reference, reading
/// the bodies from the unchanged graph just as the walk did. Only a reference
/// with a nullable generic argument can be specialised, so a graph without one
/// is scanned and never cloned.
fn specialise_optional_flattened_references(types: &mut Types) {
    let mut changes = Vec::new();
    for (reference, ndt) in types.iter_references() {
        let mut edits = Vec::new();
        for (index, ty) in declaration_types(ndt).enumerate() {
            if has_nullable_generic_argument(ty) {
                let mut ty = ty.clone();
                if specialise_nested_optional_flattened_references(&mut ty, types) {
                    edits.push((index, ty));
                }
            }
        }
        if !edits.is_empty() {
            changes.push((reference, edits));
        }
    }

    // Read all original bodies before applying any edits. Both iterators visit the body, bounds, and defaults in the same order, even when a parameter has just one of the two.
    for (reference, edits) in changes {
        let Some(ndt) = types.get_mut(&reference) else {
            continue;
        };
        let mut edits = edits.into_iter().peekable();
        for (index, ty) in declaration_types_mut(ndt).enumerate() {
            if let Some((_, replacement)) = edits.next_if(|(position, _)| *position == index) {
                *ty = replacement;
            }
        }
    }
}

/// Specialises `ty` if it is a candidate reference, and otherwise its children,
/// in the order [`Types::format`] visits them: a node that changed owns its
/// subtree, so nothing below it is visited again.
fn specialise_nested_optional_flattened_references(ty: &mut DataType, types: &Types) -> bool {
    if specialise_optional_flattened_reference(ty, types, &mut HashSet::new()) {
        return true;
    }

    let mut changed = false;
    let mut walk = |ty: &mut DataType| {
        changed |= specialise_nested_optional_flattened_references(ty, types);
    };
    match ty {
        DataType::Primitive(_)
        | DataType::Generic(_)
        | DataType::Reference(Reference::Opaque(_)) => {}
        DataType::List(list) => walk(&mut list.ty),
        DataType::Map(map) => {
            walk(map.key_ty_mut());
            walk(map.value_ty_mut());
        }
        DataType::Nullable(inner) => walk(inner),
        DataType::Tuple(tuple) => tuple.elements.iter_mut().for_each(walk),
        DataType::Intersection(parts) => parts.iter_mut().for_each(walk),
        DataType::Struct(strct) => field_types_mut(&mut strct.fields).for_each(walk),
        DataType::Enum(enm) => enm
            .variants
            .iter_mut()
            .flat_map(|(_, variant)| field_types_mut(&mut variant.fields))
            .for_each(walk),
        DataType::Reference(Reference::Named(reference)) => match &mut reference.inner {
            NamedReferenceType::Inline { dt, .. } => walk(dt),
            NamedReferenceType::Reference { generics, .. } => {
                generics.iter_mut().for_each(|(_, ty)| walk(ty));
            }
            NamedReferenceType::Recursive(_) => {}
        },
    }
    changed
}

/// The types of the fields in `fields` that are not skipped.
fn field_types_mut(fields: &mut Fields) -> Box<dyn Iterator<Item = &mut DataType> + '_> {
    match fields {
        Fields::Unit => Box::new(std::iter::empty()),
        Fields::Unnamed(unnamed) => Box::new(
            unnamed
                .fields
                .iter_mut()
                .filter_map(|field| field.ty.as_mut()),
        ),
        Fields::Named(named) => Box::new(
            named
                .fields
                .iter_mut()
                .filter_map(|(_, field)| field.ty.as_mut()),
        ),
    }
}

/// Whether `ty` holds a named reference with a nullable generic argument, the
/// only shape [`specialise_optional_flattened_reference`] rewrites.
fn has_nullable_generic_argument(ty: &DataType) -> bool {
    let fields_have = |fields: &Fields| match fields {
        Fields::Unit => false,
        Fields::Unnamed(unnamed) => unnamed
            .fields
            .iter()
            .filter_map(|field| field.ty.as_ref())
            .any(has_nullable_generic_argument),
        Fields::Named(named) => named
            .fields
            .iter()
            .filter_map(|(_, field)| field.ty.as_ref())
            .any(has_nullable_generic_argument),
    };

    match ty {
        DataType::Primitive(_)
        | DataType::Generic(_)
        | DataType::Reference(Reference::Opaque(_)) => false,
        DataType::List(list) => has_nullable_generic_argument(&list.ty),
        DataType::Map(map) => {
            has_nullable_generic_argument(map.key_ty())
                || has_nullable_generic_argument(map.value_ty())
        }
        DataType::Nullable(inner) => has_nullable_generic_argument(inner),
        DataType::Tuple(tuple) => tuple.elements.iter().any(has_nullable_generic_argument),
        DataType::Intersection(parts) => parts.iter().any(has_nullable_generic_argument),
        DataType::Struct(strct) => fields_have(&strct.fields),
        DataType::Enum(enm) => enm
            .variants
            .iter()
            .any(|(_, variant)| fields_have(&variant.fields)),
        DataType::Reference(Reference::Named(reference)) => match &reference.inner {
            NamedReferenceType::Inline { dt, .. } => has_nullable_generic_argument(dt),
            NamedReferenceType::Reference { generics, .. } => {
                generics.iter().any(|(_, argument)| {
                    matches!(argument, DataType::Nullable(_))
                        || has_nullable_generic_argument(argument)
                })
            }
            NamedReferenceType::Recursive(_) => false,
        },
    }
}

/// Moves a `Nullable` that a generic substitution dropped into a flattened
/// intersection into the present/absent union the declaration would have
/// produced for an `Option` field.
///
/// This runs on an already resolved declaration body, so it only rewrites
/// shapes this crate itself generates: an intersection carrying a nullable part
/// can only come from substituting a generic parameter into a flattened
/// payload. The absent branch reuses
/// [`flatten_intersection_with_optionals`] so the specialised reference renders
/// exactly like a declaration whose field was declared `Option<T>`.
fn normalise_optional_flatten_payloads(
    ty: &mut DataType,
    types: &Types,
    expanding: &mut HashSet<Reference>,
) -> bool {
    match ty {
        DataType::Struct(strct) => {
            normalise_optional_flatten_payloads_in_fields(&mut strct.fields, types, expanding)
        }
        DataType::Enum(enm) => {
            let optional_union = enm
                .attributes
                .contains_key("specta_serde:optional_flatten_union");
            let mut changed = false;
            for (_, variant) in &mut enm.variants {
                changed |= normalise_optional_flatten_payloads_in_fields(
                    &mut variant.fields,
                    types,
                    expanding,
                );
            }
            if optional_union {
                changed |= absorb_optional_flatten_branches(enm);
            }
            changed
        }
        DataType::Tuple(tuple) => {
            let mut changed = false;
            for element in &mut tuple.elements {
                changed |= normalise_optional_flatten_payloads(element, types, expanding);
            }
            changed
        }
        DataType::List(list) => normalise_optional_flatten_payloads(&mut list.ty, types, expanding),
        DataType::Map(map) => {
            let key = normalise_optional_flatten_payloads(map.key_ty_mut(), types, expanding);
            let value = normalise_optional_flatten_payloads(map.value_ty_mut(), types, expanding);
            key || value
        }
        DataType::Nullable(inner) => normalise_optional_flatten_payloads(inner, types, expanding),
        DataType::Intersection(parts) => {
            let mut changed = false;
            for part in parts.iter_mut() {
                changed |= normalise_optional_flatten_payloads(part, types, expanding);
            }

            // A nullable part is a generic argument that this substitution
            // made optional; declaration lowering never emits one otherwise.
            let mut mandatory = Vec::with_capacity(parts.len());
            let mut optional = Vec::new();
            for part in std::mem::take(parts) {
                let (part, was_nullable) = strip_nullable(part);
                if was_nullable {
                    optional.push(part);
                } else {
                    mandatory.push(part);
                }
            }

            if optional.is_empty() {
                *parts = mandatory;
                changed
            } else {
                *ty = flatten_intersection_with_optionals(mandatory, optional);
                true
            }
        }
        DataType::Reference(Reference::Named(reference)) => {
            let mut changed = false;
            match &mut reference.inner {
                NamedReferenceType::Inline { dt, .. } => {
                    changed |= normalise_optional_flatten_payloads(dt, types, expanding);
                }
                NamedReferenceType::Reference { generics, .. } => {
                    for (_, argument) in generics {
                        changed |= normalise_optional_flatten_payloads(argument, types, expanding);
                    }
                }
                NamedReferenceType::Recursive(_) => {}
            }
            changed | specialise_optional_flattened_reference(ty, types, expanding)
        }
        DataType::Reference(Reference::Opaque(_))
        | DataType::Generic(_)
        | DataType::Primitive(_) => false,
    }
}

fn normalise_optional_flatten_payloads_in_fields(
    fields: &mut Fields,
    types: &Types,
    expanding: &mut HashSet<Reference>,
) -> bool {
    let mut changed = false;
    let mut walk = |ty: &mut Option<DataType>| {
        if let Some(ty) = ty {
            changed |= normalise_optional_flatten_payloads(ty, types, expanding);
        }
    };
    match fields {
        Fields::Unit => {}
        Fields::Unnamed(unnamed) => {
            for field in &mut unnamed.fields {
                walk(&mut field.ty);
            }
        }
        Fields::Named(named) => {
            for (_, field) in &mut named.fields {
                walk(&mut field.ty);
            }
        }
    }
    changed
}

fn variant_union_payload(variant: &Variant) -> Option<&DataType> {
    match &variant.fields {
        Fields::Unnamed(fields) if fields.fields.len() == 1 => fields.fields[0].ty.as_ref(),
        Fields::Unit | Fields::Unnamed(_) | Fields::Named(_) => None,
    }
}

/// Collapses an optional flattened generic argument into the surrounding
/// present/absent union.
///
/// A declaration with an `Option<T>` flattened field already lowers to a union
/// of branches. Substituting a nullable argument makes the present branch
/// nullable too (`T | null`), but a flattened value never serialises as bare
/// `null`: the `None` case is the branch without it. The nullable layer is
/// therefore stripped, and a nested present/absent union produced by a
/// specialised generic argument is spliced into this one so the result stays a
/// flat union instead of a union of unions.
fn absorb_optional_flatten_branches(enm: &mut Enum) -> bool {
    let mut changed = false;
    let mut branches = Vec::with_capacity(enm.variants.len());
    for (name, variant) in std::mem::take(&mut enm.variants) {
        let Some(payload) = variant_union_payload(&variant).cloned() else {
            branches.push((name, variant));
            continue;
        };
        let (payload, was_nullable) = strip_nullable(payload);
        changed |= was_nullable;
        match payload {
            DataType::Enum(inner)
                if inner
                    .attributes
                    .contains_key("specta_serde:optional_flatten_union") =>
            {
                changed = true;
                for (_, inner_variant) in inner.variants {
                    if let Some(payload) = variant_union_payload(&inner_variant).cloned() {
                        push_optional_flatten_branch(&mut branches, payload);
                    }
                }
            }
            payload => push_optional_flatten_branch(&mut branches, payload),
        }
    }
    enm.variants = branches;
    changed
}

fn push_optional_flatten_branch(branches: &mut Vec<(Cow<'static, str>, Variant)>, ty: DataType) {
    let duplicate = branches
        .iter()
        .any(|(_, variant)| variant_union_payload(variant).is_some_and(|existing| *existing == ty));
    if !duplicate {
        branches.push((Cow::Borrowed(""), unnamed_variant(vec![Field::new(ty)])));
    }
}

fn lower_field_aliases_for_phase(
    fields: &mut Fields,
    mode: PhaseRewrite,
    exclude_other_names: bool,
) -> Result<Option<DataType>, Error> {
    lower_field_aliases_for_phase_with_relaxed_names(fields, mode, exclude_other_names, None)
}

/// A declaration body whose flattened keys are still to be collected, and the
/// guard entry that must be released once it and everything it reaches are done.
///
/// The guard is taken when a body is reached, not when it is queued, so a queued
/// sibling never looks like an ancestor and the walk sees the same active chain
/// the recursive version did.
enum FlattenedKeyWork {
    Body(DataType, (NamedReference, Vec<DataType>)),
    Exit((NamedReference, Vec<DataType>)),
}

fn collect_flattened_keys(
    ty: &DataType,
    mode: PhaseRewrite,
    types: &Types,
    visited: &mut FlattenedAliasVisits,
    keys: &mut FlattenedKeys,
) {
    let mut work = Vec::new();
    collect_flattened_keys_inner(ty, mode, types, visited, keys, &mut work);
    drain_flattened_key_work(work, mode, types, visited, keys);
}

fn collect_field_keys(
    fields: &Fields,
    rename_all_rule: Option<RenameRule>,
    mode: PhaseRewrite,
    types: &Types,
    visited: &mut FlattenedAliasVisits,
    keys: &mut FlattenedKeys,
) {
    let mut work = Vec::new();
    collect_field_keys_inner(
        fields,
        rename_all_rule,
        mode,
        types,
        visited,
        keys,
        &mut work,
    );
    drain_flattened_key_work(work, mode, types, visited, keys);
}

/// Walks the bodies queued by [`collect_flattened_keys_inner`].
///
/// A chain of flattened declarations used to nest once per link here.
fn drain_flattened_key_work(
    mut work: Vec<FlattenedKeyWork>,
    mode: PhaseRewrite,
    types: &Types,
    visited: &mut FlattenedAliasVisits,
    keys: &mut FlattenedKeys,
) {
    while let Some(item) = work.pop() {
        match item {
            FlattenedKeyWork::Exit(identity) => visited.exit(&identity),
            FlattenedKeyWork::Body(body, identity) => {
                if !visited.enter(identity.clone()) {
                    continue;
                }
                work.push(FlattenedKeyWork::Exit(identity));
                collect_flattened_keys_inner(&body, mode, types, visited, keys, &mut work);
            }
        }
    }
}

fn collect_flattened_keys_inner(
    ty: &DataType,
    mode: PhaseRewrite,
    types: &Types,
    visited: &mut FlattenedAliasVisits,
    keys: &mut FlattenedKeys,
    work: &mut Vec<FlattenedKeyWork>,
) {
    if let Ok(Some(converted)) = conversion_datatype_for_mode(ty, mode)
        && converted != *ty
    {
        collect_flattened_keys_inner(&converted, mode, types, visited, keys, work);
        return;
    }
    match ty {
        DataType::Struct(strct) => {
            let container_attrs = SerdeContainerAttrs::from_attributes(&strct.attributes)
                .ok()
                .flatten();
            if container_attrs
                .as_ref()
                .is_some_and(|attrs| attrs.transparent)
            {
                let fields: Vec<_> = match &strct.fields {
                    Fields::Named(fields) => fields.fields.iter().map(|(_, field)| field).collect(),
                    Fields::Unnamed(fields) => fields.fields.iter().collect(),
                    Fields::Unit => Vec::new(),
                };
                let mut live = fields
                    .into_iter()
                    .filter(|field| !should_skip_field_for_mode(field, mode).unwrap_or(false));
                if let (Some(field), None) = (live.next(), live.next())
                    && let Some(ty) = &field.ty
                {
                    collect_flattened_keys_inner(ty, mode, types, visited, keys, work);
                }
                return;
            }

            if let Some(tag) = container_attrs
                .as_ref()
                .and_then(|attrs| attrs.tag.as_ref())
                && matches!(strct.fields, Fields::Named(_))
            {
                keys.exact.insert(tag.to_string());
            }

            if let Fields::Unnamed(fields) = &strct.fields {
                if let [field] = fields.fields.as_slice()
                    && !should_skip_field_for_mode(field, mode).unwrap_or(false)
                    && let Some(ty) = &field.ty
                {
                    collect_flattened_keys_inner(ty, mode, types, visited, keys, work);
                }
                return;
            }

            let rename_rule = container_rename_all_rule(
                &strct.attributes,
                mode,
                "flattened struct rename_all",
                "<flattened struct>",
            )
            .ok()
            .flatten();
            collect_field_keys_inner(&strct.fields, rename_rule, mode, types, visited, keys, work);
        }
        DataType::Enum(enm) => {
            let container_attrs = SerdeContainerAttrs::from_attributes(&enm.attributes)
                .ok()
                .flatten();
            match (!enm
                .attributes
                .contains_key("specta_serde:enum_repr_rewritten"))
            .then(|| EnumRepr::from_attrs(&enm.attributes).ok())
            .flatten()
            {
                Some(EnumRepr::External) => {
                    for (name, variant) in &enm.variants {
                        let attrs = SerdeVariantAttrs::from_attributes(&variant.attributes)
                            .ok()
                            .flatten();
                        let skipped = variant.skip
                            || attrs
                                .as_ref()
                                .is_some_and(|attrs| variant_is_skipped_for_mode(attrs, mode));
                        if !skipped {
                            if attrs.as_ref().is_some_and(|attrs| attrs.untagged) {
                                let rename_rule = enum_variant_field_rename_rule(
                                    &container_attrs,
                                    variant,
                                    mode,
                                    name,
                                )
                                .ok()
                                .flatten();
                                match &variant.fields {
                                    Fields::Named(_) => collect_field_keys_inner(
                                        &variant.fields,
                                        rename_rule,
                                        mode,
                                        types,
                                        visited,
                                        keys,
                                        work,
                                    ),
                                    Fields::Unnamed(fields) => {
                                        for field in &fields.fields {
                                            if let Some(ty) = &field.ty {
                                                collect_flattened_keys_inner(
                                                    ty, mode, types, visited, keys, work,
                                                );
                                            }
                                        }
                                    }
                                    Fields::Unit => {}
                                }
                            } else {
                                keys.exact.insert(
                                    serialized_variant_name(name, variant, &container_attrs, mode)
                                        .unwrap_or_else(|_| name.to_string()),
                                );
                            }
                        }
                    }
                    return;
                }
                Some(EnumRepr::Adjacent { tag, content }) => {
                    keys.exact.insert(tag.into_owned());
                    if enm.variants.iter().any(|(_, variant)| {
                        let skipped = variant.skip
                            || SerdeVariantAttrs::from_attributes(&variant.attributes)
                                .ok()
                                .flatten()
                                .as_ref()
                                .is_some_and(|attrs| variant_is_skipped_for_mode(attrs, mode));
                        let hidden = variant_payload_is_hidden(variant, mode).unwrap_or(true);
                        let skipped_newtype =
                            sole_field_is_serde_skipped(variant, mode).unwrap_or(false);
                        !skipped
                            && !hidden
                            && !matches!(variant.fields, Fields::Unit)
                            && (!skipped_newtype || !matches!(mode, PhaseRewrite::Serialize))
                    }) {
                        keys.exact.insert(content.into_owned());
                    }
                    return;
                }
                Some(EnumRepr::Internal { tag }) => {
                    keys.exact.insert(tag.into_owned());
                }
                Some(EnumRepr::Untagged) | None => {}
            }
            for (name, variant) in &enm.variants {
                let skipped = variant.skip
                    || SerdeVariantAttrs::from_attributes(&variant.attributes)
                        .ok()
                        .flatten()
                        .as_ref()
                        .is_some_and(|attrs| variant_is_skipped_for_mode(attrs, mode));
                if skipped {
                    continue;
                }
                let rename_rule =
                    enum_variant_field_rename_rule(&container_attrs, variant, mode, name)
                        .ok()
                        .flatten();
                match &variant.fields {
                    Fields::Named(_) => collect_field_keys_inner(
                        &variant.fields,
                        rename_rule,
                        mode,
                        types,
                        visited,
                        keys,
                        work,
                    ),
                    Fields::Unnamed(fields) => {
                        for field in &fields.fields {
                            if let Some(ty) = &field.ty {
                                collect_flattened_keys_inner(ty, mode, types, visited, keys, work);
                            }
                        }
                    }
                    Fields::Unit => {}
                }
            }
        }
        DataType::Intersection(elements) => {
            for element in elements {
                collect_flattened_keys_inner(element, mode, types, visited, keys, work);
            }
        }
        DataType::Nullable(inner) => {
            collect_flattened_keys_inner(inner, mode, types, visited, keys, work)
        }
        DataType::Map(_) => {
            keys.any = true;
        }
        DataType::Reference(Reference::Named(reference)) => {
            if let NamedReferenceType::Inline { dt, .. } = &reference.inner {
                collect_flattened_keys_inner(dt, mode, types, visited, keys, work);
                return;
            }
            let Some(ndt) = types.get(reference) else {
                return;
            };
            let Some(body) = ndt.ty.as_ref() else {
                return;
            };
            let identity = (
                declaration_key(reference),
                reference
                    .generics()
                    .iter()
                    .map(|(_, ty)| ty.clone())
                    .collect(),
            );
            let mut body = body.clone();
            substitute_generics(&mut body, reference.generics());
            work.push(FlattenedKeyWork::Body(body, identity));
        }
        _ => {}
    }
}

fn collect_field_keys_inner(
    fields: &Fields,
    rename_all_rule: Option<RenameRule>,
    mode: PhaseRewrite,
    types: &Types,
    visited: &mut FlattenedAliasVisits,
    keys: &mut FlattenedKeys,
    work: &mut Vec<FlattenedKeyWork>,
) {
    let Fields::Named(named) = fields else {
        return;
    };
    for (name, field) in &named.fields {
        if field.ty.is_none() || should_skip_field_for_mode(field, mode).unwrap_or(false) {
            continue;
        }
        if field_is_flattened(field) {
            collect_flattened_keys_inner(
                field.ty.as_ref().expect("checked above"),
                mode,
                types,
                visited,
                keys,
                work,
            );
        } else {
            let attrs = SerdeFieldAttrs::from_attributes(&field.attributes)
                .ok()
                .flatten();
            keys.exact.insert(
                phase_field_key(name, attrs.as_ref(), rename_all_rule, mode)
                    .map_or_else(|_| name.to_string(), Cow::into_owned),
            );
        }
    }
}
fn relax_alias_exclusions(ty: &mut DataType, keys: &FlattenedKeys) {
    relax_alias_exclusions_inner(ty, keys);
}

fn relax_alias_exclusions_inner(ty: &mut DataType, keys: &FlattenedKeys) -> bool {
    match ty {
        DataType::Struct(strct) => {
            if let Fields::Named(named) = &mut strct.fields {
                let previous_len = named.fields.len();
                named.fields.retain(|(name, field)| {
                    !(keys.contains(name.as_ref())
                        && field.attributes.contains_key("specta_serde:alias_exclusion")
                        && matches!(field.ty.as_ref(), Some(DataType::Enum(enm)) if enm.variants.is_empty()))
                });
                previous_len != named.fields.len()
            } else {
                false
            }
        }
        DataType::Enum(enm) => {
            let mut relaxed = false;
            for (_, variant) in &mut enm.variants {
                match &mut variant.fields {
                    Fields::Named(fields) => {
                        let previous_len = fields.fields.len();
                        fields.fields.retain(|(name, field)| {
                            !(keys.contains(name.as_ref())
                                && field.attributes.contains_key("specta_serde:alias_exclusion")
                                && matches!(field.ty.as_ref(), Some(DataType::Enum(enm)) if enm.variants.is_empty()))
                        });
                        relaxed |= previous_len != fields.fields.len();
                    }
                    Fields::Unnamed(fields) => {
                        for field in &mut fields.fields {
                            if let Some(ty) = &mut field.ty {
                                relaxed |= relax_alias_exclusions_inner(ty, keys);
                            }
                        }
                    }
                    Fields::Unit => {}
                }
            }
            if relaxed {
                enm.attributes.remove("specta_serde:deferred_alias_union");
            }
            relaxed
        }
        DataType::Intersection(elements) => {
            let mut relaxed = false;
            for element in elements {
                relaxed |= relax_alias_exclusions_inner(element, keys);
            }
            relaxed
        }
        DataType::Nullable(inner) => relax_alias_exclusions_inner(inner, keys),
        _ => false,
    }
}

fn suppress_alias_branches_for_reserved_keys(ty: &mut DataType, keys: &FlattenedKeys) {
    match ty {
        DataType::Enum(enm) if enm.attributes.contains_key("specta_serde:alias_union") => {
            enm.variants.retain(|(_, variant)| {
                let Fields::Unnamed(fields) = &variant.fields else {
                    return true;
                };
                let [field] = fields.fields.as_slice() else {
                    return true;
                };
                let Some(DataType::Struct(strct)) = &field.ty else {
                    return true;
                };
                let Fields::Named(fields) = &strct.fields else {
                    return true;
                };
                !fields.fields.iter().any(|(name, field)| {
                    keys.contains(name.as_ref())
                        && !field
                            .attributes
                            .contains_key("specta_serde:alias_exclusion")
                })
            });
        }
        DataType::Enum(enm)
            if matches!(
                EnumRepr::from_attrs(&enm.attributes),
                Ok(EnumRepr::Untagged)
            ) =>
        {
            for (_, variant) in &mut enm.variants {
                match &mut variant.fields {
                    Fields::Named(_) => {}
                    Fields::Unnamed(fields) => {
                        for field in &mut fields.fields {
                            if let Some(ty) = &mut field.ty {
                                suppress_alias_branches_for_reserved_keys(ty, keys);
                            }
                        }
                    }
                    Fields::Unit => {}
                }
            }
        }
        DataType::Intersection(elements) => {
            for element in elements {
                suppress_alias_branches_for_reserved_keys(element, keys);
            }
        }
        DataType::Nullable(inner) => suppress_alias_branches_for_reserved_keys(inner, keys),
        _ => {}
    }
}

/// Replace a record that accepts aliases with an intersection of its ordinary fields and one union per aliased field.
///
/// A record containing only aliased fields has no base struct left to carry `deny_unknown_fields`. Transfer the attribute to the replacement before discarding the record. A flattened payload shares its enclosing object's keys, so the enclosing record supplies that policy.
fn lower_record_aliases(
    record: &mut Struct,
    mode: PhaseRewrite,
    relaxed_names: Option<&FlattenedKeys>,
) -> Result<Option<DataType>, Error> {
    let mut lowered = lower_field_aliases_for_phase_with_relaxed_names(
        &mut record.fields,
        mode,
        true,
        relaxed_names,
    )?;
    if let Some(shape) = &mut lowered
        && record
            .attributes
            .contains_key("serde:container:deny_unknown_fields")
        && !record
            .attributes
            .contains_key("specta_serde:flattened_payload")
    {
        close_object(shape);
    }
    Ok(lowered)
}

fn lower_field_aliases_for_phase_with_relaxed_names(
    fields: &mut Fields,
    mode: PhaseRewrite,
    exclude_other_names: bool,
    relaxed_names: Option<&FlattenedKeys>,
) -> Result<Option<DataType>, Error> {
    if !matches!(mode, PhaseRewrite::Unified | PhaseRewrite::Deserialize) {
        return Ok(None);
    }

    let Fields::Named(named) = fields else {
        return Ok(None);
    };

    if !named
        .fields
        .iter()
        .any(|(_, field)| field.ty.is_some() && field_has_aliases(field))
    {
        return Ok(None);
    }

    let mut base = Struct::named();
    let mut parts = Vec::new();

    for (name, field) in std::mem::take(&mut named.fields) {
        if field.ty.is_none() {
            continue;
        }

        let Some(attrs) = SerdeFieldAttrs::from_attributes(&field.attributes)? else {
            base.field_mut(name, field);
            continue;
        };

        if attrs.aliases.is_empty() {
            base.field_mut(name, field);
            continue;
        }

        let mut accepted_names = Vec::with_capacity(attrs.aliases.len() + 1);
        accepted_names.push(name);
        // A rename can make an alias identical to the canonical spelling. Create one branch per distinct input key, in declaration order.
        for alias in attrs.aliases.into_iter().map(Cow::Owned) {
            if !accepted_names.contains(&alias) {
                accepted_names.push(alias);
            }
        }
        parts.push(alias_field_union(
            accepted_names,
            field,
            exclude_other_names
                && matches!(mode, PhaseRewrite::Unified | PhaseRewrite::Deserialize),
            relaxed_names,
        ));
    }

    let base = base.build_struct();

    if matches!(&base.fields, Fields::Named(named) if !named.fields.is_empty()) {
        parts.insert(0, DataType::Struct(base));
    }

    let alias_union_count = parts
        .iter()
        .filter(|part| {
            matches!(part, DataType::Enum(enm) if enm.attributes.contains_key("specta_serde:alias_union"))
        })
        .count();
    if alias_union_count > 1 {
        for part in &mut parts {
            if let DataType::Enum(enm) = part
                && enm.attributes.contains_key("specta_serde:alias_union")
                && alias_union_is_fully_exclusive(enm)
            {
                enm.attributes
                    .insert("specta_serde:deferred_alias_union", true);
            }
        }
    }

    Ok(Some(DataType::Intersection(parts)))
}

fn alias_union_is_fully_exclusive(enm: &Enum) -> bool {
    let spelling_count = enm.variants.len();
    spelling_count > 1
        && enm.variants.iter().all(|(_, variant)| {
            let Fields::Unnamed(fields) = &variant.fields else {
                return false;
            };
            let [field] = fields.fields.as_slice() else {
                return false;
            };
            let Some(DataType::Struct(strct)) = &field.ty else {
                return false;
            };
            let Fields::Named(fields) = &strct.fields else {
                return false;
            };

            fields.fields.len() == spelling_count
                && fields
                    .fields
                    .iter()
                    .filter(|(_, field)| {
                        field
                            .attributes
                            .contains_key("specta_serde:alias_exclusion")
                    })
                    .count()
                    == spelling_count - 1
        })
}

/// Restores symbolic lowering for optional aliases after every enclosing serde
/// rewrite has finished. Flatten and enum lowering can move alias unions into
/// newly synthesized intersections after the local field pass that normally
/// marks independent alias groups, so this must walk the final graph.
fn defer_fully_optional_alias_unions(ty: &mut DataType) {
    match ty {
        DataType::Struct(strct) => {
            if let Fields::Named(fields) = &mut strct.fields {
                for (_, field) in &mut fields.fields {
                    if let Some(ty) = &mut field.ty {
                        defer_fully_optional_alias_unions(ty);
                    }
                }
            } else if let Fields::Unnamed(fields) = &mut strct.fields {
                for field in &mut fields.fields {
                    if let Some(ty) = &mut field.ty {
                        defer_fully_optional_alias_unions(ty);
                    }
                }
            }
        }
        DataType::Enum(enm) => {
            for (_, variant) in &mut enm.variants {
                match &mut variant.fields {
                    Fields::Named(fields) => {
                        for (_, field) in &mut fields.fields {
                            if let Some(ty) = &mut field.ty {
                                defer_fully_optional_alias_unions(ty);
                            }
                        }
                    }
                    Fields::Unnamed(fields) => {
                        for field in &mut fields.fields {
                            if let Some(ty) = &mut field.ty {
                                defer_fully_optional_alias_unions(ty);
                            }
                        }
                    }
                    Fields::Unit => {}
                }
            }

            if enm.attributes.contains_key("specta_serde:alias_union")
                && alias_union_is_fully_optional(enm)
                && (alias_union_is_fully_exclusive(enm) || alias_union_has_no_exclusions(enm))
            {
                enm.attributes
                    .insert("specta_serde:deferred_alias_union", true);
            }
        }
        DataType::Tuple(tuple) => {
            for ty in &mut tuple.elements {
                defer_fully_optional_alias_unions(ty);
            }
        }
        DataType::List(list) => defer_fully_optional_alias_unions(&mut list.ty),
        DataType::Map(map) => {
            defer_fully_optional_alias_unions(map.key_ty_mut());
            defer_fully_optional_alias_unions(map.value_ty_mut());
        }
        DataType::Intersection(types) => {
            for ty in types {
                defer_fully_optional_alias_unions(ty);
            }
        }
        DataType::Nullable(inner) => defer_fully_optional_alias_unions(inner),
        DataType::Reference(Reference::Named(reference)) => {
            if let NamedReferenceType::Inline { dt, .. } = &mut reference.inner {
                defer_fully_optional_alias_unions(dt);
            }
            for ty in reference.arguments_mut() {
                defer_fully_optional_alias_unions(ty);
            }
        }
        DataType::Reference(Reference::Opaque(_))
        | DataType::Generic(_)
        | DataType::Primitive(_) => {}
    }
}

fn alias_union_is_fully_optional(enm: &Enum) -> bool {
    !enm.variants.is_empty()
        && enm.variants.iter().all(|(_, variant)| {
            let Fields::Unnamed(fields) = &variant.fields else {
                return false;
            };
            let [field] = fields.fields.as_slice() else {
                return false;
            };
            let Some(DataType::Struct(strct)) = &field.ty else {
                return false;
            };
            let Fields::Named(fields) = &strct.fields else {
                return false;
            };

            fields.fields.iter().any(|(_, field)| {
                !field
                    .attributes
                    .contains_key("specta_serde:alias_exclusion")
            }) && fields.fields.iter().all(|(_, field)| {
                field
                    .attributes
                    .contains_key("specta_serde:alias_exclusion")
                    || field.optional
            })
        })
}

fn alias_union_has_no_exclusions(enm: &Enum) -> bool {
    enm.variants.iter().all(|(_, variant)| {
        let Fields::Unnamed(fields) = &variant.fields else {
            return false;
        };
        let [field] = fields.fields.as_slice() else {
            return false;
        };
        let Some(DataType::Struct(strct)) = &field.ty else {
            return false;
        };
        let Fields::Named(fields) = &strct.fields else {
            return false;
        };

        fields.fields.iter().all(|(_, field)| {
            !field
                .attributes
                .contains_key("specta_serde:alias_exclusion")
        })
    })
}

fn field_has_aliases(field: &Field) -> bool {
    SerdeFieldAttrs::from_attributes(&field.attributes)
        .ok()
        .flatten()
        .is_some_and(|attrs| !attrs.aliases.is_empty())
}

/// Each branch accepts one spelling and excludes the others with optional fields of type `never`. For example, the `name` branch rejects a second value under `display`.
///
/// A flattened sibling or an internal tag can own one of those keys. Excluding that key would reject an object that the sibling needs, so the caller passes those exceptions in `relaxed_names`.
fn alias_field_union(
    names: Vec<Cow<'static, str>>,
    field: Field,
    exclude_other_names: bool,
    relaxed_names: Option<&FlattenedKeys>,
) -> DataType {
    let mut aliases = Enum::default();
    let empty_variant = Variant::unnamed().build();

    for name in &names {
        let mut field = field.clone();
        field.attributes.remove("serde:field:aliases");

        let mut fields = vec![(name.clone(), field)];
        if exclude_other_names {
            fields.extend(
                names
                    .iter()
                    .filter(|other| *other != name)
                    .filter(|other| {
                        !relaxed_names.is_some_and(|relaxed| relaxed.contains(other.as_ref()))
                    })
                    .map(|other| {
                        let mut excluded = Field::new(never_datatype());
                        excluded.optional = true;
                        excluded
                            .attributes
                            .insert("specta_serde:alias_exclusion", true);
                        (other.clone(), excluded)
                    }),
            );
        }

        aliases.variants.push((
            Cow::Borrowed(""),
            clone_variant_with_unnamed_fields(
                &empty_variant,
                vec![Field::new(named_struct(fields).into())],
            ),
        ));
    }

    // This synthetic union is already in its final exported shape; see
    // `specta_serde:enum_repr_rewritten`.
    aliases
        .attributes
        .insert("specta_serde:enum_repr_rewritten", true);
    aliases.attributes.insert("specta_serde:alias_union", true);

    DataType::Enum(aliases)
}

fn never_datatype() -> DataType {
    let mut never = Enum::default();
    never
        .attributes
        .insert("specta_serde:enum_repr_rewritten", true);
    DataType::Enum(never)
}

fn field_is_flattened(field: &Field) -> bool {
    SerdeFieldAttrs::from_attributes(&field.attributes)
        .ok()
        .flatten()
        .is_some_and(|attrs| attrs.flatten)
}

fn rewrite_fields_for_phase(
    fields: &mut Fields,
    mode: PhaseRewrite,
    original_types: &Types,
    registered: &HashMap<NamedReference, SplitHandles>,
    rename_all_rule: Option<RenameRule>,
    container_default: bool,
    preserve_skipped_unnamed_fields: bool,
    conditional_omission_applies: bool,
) -> Result<(), Error> {
    match fields {
        Fields::Unit => {}
        Fields::Unnamed(unnamed) => {
            // Compute this before rewriting consumes `skip_serializing_if`.
            // If skipped slots collapse a declared tuple to one live field,
            // retaining the markers is what lets the renderer keep both the
            // sequence shape and that field's trailing optional marker.
            let preserve_conditional_skip_slots =
                unnamed_conditional_skip_slots_need_preserving(unnamed, mode)?;

            for (index, field) in unnamed.fields.iter_mut().enumerate() {
                if should_skip_field_for_mode(field, mode)? {
                    // Always demote to a `ty: None` marker: an explicit
                    // `skip_serializing, skip_deserializing` pair keeps
                    // `field.ty` populated (unlike bare `#[serde(skip)]`,
                    // which the macro erases), and the retain below keys on
                    // `ty`, so a populated skipped field would otherwise
                    // stay in the exported tuple even though serde never
                    // puts it on the wire.
                    *field = skipped_field_marker(field);
                    continue;
                }

                apply_field_attrs(field, mode, container_default)?;
                let serde_attrs = SerdeFieldAttrs::from_attributes(&field.attributes)?;
                rewrite_field_for_phase(
                    field,
                    mode,
                    serde_attrs.as_ref(),
                    original_types,
                    registered,
                    conditional_omission_applies,
                )
                .map_err(|error| error.at(ProjectionStep::Index(index)))?;
            }

            if !preserve_skipped_unnamed_fields
                && !preserve_conditional_skip_slots
                && !unnamed_skip_slots_need_preserving(unnamed, container_default)?
            {
                unnamed.fields.retain(|field| field.ty.as_ref().is_some());
            }
        }
        Fields::Named(named) => {
            let mut skip_err = None;
            named
                .fields
                .retain(|(_, field)| match should_skip_field_for_mode(field, mode) {
                    Ok(skip) => !skip,
                    Err(err) => {
                        skip_err = Some(err);
                        true
                    }
                });
            if let Some(err) = skip_err {
                return Err(err);
            }

            for (name, field) in &mut named.fields {
                apply_field_attrs(field, mode, container_default)?;

                let serde_attrs = SerdeFieldAttrs::from_attributes(&field.attributes)?;
                // Serde writes a None as null on serialize but accepts a missing
                // key on deserialize, so a unified shape that accepts both must
                // mark the field optional. Only the serialize half keeps it
                // required.
                if mode != PhaseRewrite::Serialize
                    && field.attributes.contains_key("specta:nullable")
                    && !field
                        .attributes
                        .contains_key("specta_serde:variant_payload_key")
                    && !serde_attrs
                        .as_ref()
                        .is_some_and(|attrs| attrs.has_deserialize_with || attrs.has_with)
                {
                    field.optional = true;
                }
                let key =
                    phase_field_key(name.as_ref(), serde_attrs.as_ref(), rename_all_rule, mode)?;
                rewrite_field_for_phase(
                    field,
                    mode,
                    serde_attrs.as_ref(),
                    original_types,
                    registered,
                    conditional_omission_applies,
                )
                .map_err(|error| error.at(ProjectionStep::Field(name.to_string())))?;
                // Until the field succeeds, a rejection must still identify the original declaration's field, even when the wire name contains a dot.
                if key != name.as_ref() {
                    *name = Cow::Owned(key.into_owned());
                }
            }
        }
    }

    Ok(())
}

/// The effective wire key of a named field for `mode`: the explicit
/// directional `rename` if set, else the phase's `rename_all` /
/// `rename_all_fields` rule applied to the default name, else the default
/// name. This is the single source of truth for field keys — unified-mode
/// validation compares the `Serialize` and `Deserialize` results of this
/// same function, so validation and rewriting cannot drift.
pub(crate) fn phase_field_key<'a>(
    field_name: &'a str,
    serde_attrs: Option<&'a SerdeFieldAttrs>,
    rename_all_rule: Option<RenameRule>,
    mode: PhaseRewrite,
) -> Result<Cow<'a, str>, Error> {
    if let Some(attrs) = serde_attrs
        && let Some(rename) = select_phase_string(
            mode,
            attrs.rename_serialize.as_deref(),
            attrs.rename_deserialize.as_deref(),
            "field rename",
            field_name,
        )?
    {
        return Ok(Cow::Borrowed(rename));
    }

    Ok(match rename_all_rule {
        Some(rule) => Cow::Owned(rule.apply_to_field(field_name)),
        None => Cow::Borrowed(field_name),
    })
}

fn rewrite_field_for_phase(
    field: &mut Field,
    mode: PhaseRewrite,
    // Parsed by the caller, which needs the same attributes for the field key.
    serde_attrs: Option<&SerdeFieldAttrs>,
    original_types: &Types,
    registered: &HashMap<NamedReference, SplitHandles>,
    conditional_omission_applies: bool,
) -> Result<(), Error> {
    if let Some(attrs) = serde_attrs
        && attrs.skip_serializing_if.is_some()
    {
        if conditional_omission_applies
            && matches!(mode, PhaseRewrite::Unified | PhaseRewrite::Serialize)
        {
            field.optional = true;
            // Record the omission semantically: the raw parser attribute is
            // stripped just below, but exporters still need to tell a
            // `skip_serializing_if` omission apart from a `#[serde(default)]`
            // element, which serde keeps writing.
            field
                .attributes
                .insert("specta_serde:serialize_omission", true);
            if attrs.flatten {
                field
                    .attributes
                    .insert("specta_serde:conditional_omission", true);
            }

            if mode == PhaseRewrite::Serialize
                && attrs.skip_serializing_if.as_deref() == Some("Option::is_none")
                && let Some(DataType::Nullable(inner)) = field.ty.take()
            {
                field.ty = Some(*inner);
            }
        }
        // The attribute is meaningless on phase-split fields: the _Serialize
        // variant already has `optional = true`, and the _Deserialize variant
        // treats the field as present-or-default. Leaving it attached makes
        // `validate_datatype_for_mode(_, _, ApplyMode::Unified)` reject the
        // already-split variant — a footgun for downstream callers (e.g.
        // tauri-specta's `validate_exported_command`) that run unified
        // validation on the post-`apply_phases` graph.
        field.attributes.remove("serde:field:skip_serializing_if");
    }

    if mode != PhaseRewrite::Unified {
        // Directional attributes were consumed while producing this
        // phase-specific shape: renames are already applied to the field name
        // by the caller, and fields skipped in this phase were already
        // dropped. Strip them for the same reason as `skip_serializing_if`
        // above: unified-mode validation now rejects one-sided renames/skips,
        // and it must keep accepting the already-split shapes.
        field.attributes.remove_all([
            "serde:field:rename_serialize",
            "serde:field:rename_deserialize",
            "serde:field:skip_serializing",
            "serde:field:skip_deserializing",
        ]);
    }

    if let Some(ty) = field.ty.as_mut() {
        let selected = resolve_phased_type(ty, mode, "field")?.map(|(phase, resolved)| {
            *ty = resolved;
            phase
        });
        rewrite_datatype_for_phase(ty, mode, original_types, registered, None).map_err(
            |error| match selected {
                Some(phase) => error.at(ProjectionStep::Phase(phase)),
                None => error,
            },
        )?;
    }

    Ok(())
}

/// Strips or normalizes directional container serde attrs that were consumed
/// while producing a phase-specific shape, so that unified-mode validation
/// (which rejects one-sided renames) keeps accepting the already-split shapes
/// for downstream callers that validate the post-`apply_phases` graph.
fn normalize_container_attrs_for_phase(
    attrs: &mut specta::datatype::Attributes,
    mode: PhaseRewrite,
) -> Result<(), Error> {
    if mode == PhaseRewrite::Unified {
        return Ok(());
    }

    let Some(parsed) = SerdeContainerAttrs::from_attributes(attrs)? else {
        return Ok(());
    };

    // `rename_all` / `rename_all_fields` have already been applied to the
    // field names by `rewrite_fields_for_phase`.
    attrs.remove_all([
        "serde:container:rename_all_serialize",
        "serde:container:rename_all_deserialize",
        "serde:container:rename_all_fields_serialize",
        "serde:container:rename_all_fields_deserialize",
        "serde:container:rename_serialize",
        "serde:container:rename_deserialize",
    ]);

    // The exported name was already fixed from the pre-rewrite attributes
    // (`split_type_name` via `build_from_original`), but keep the container
    // rename normalized to the phase-selected value (rather than dropping it)
    // so the split shape stays self-describing and idempotent: re-inspecting
    // it finds a symmetric rename matching the phase, not a one-sided one.
    let rename = match mode {
        PhaseRewrite::Serialize => parsed.rename_serialize,
        PhaseRewrite::Deserialize => parsed.rename_deserialize,
        PhaseRewrite::Unified => unreachable!("handled above"),
    };
    if let Some(rename) = rename {
        attrs.insert("serde:container:rename_serialize", rename.clone());
        attrs.insert("serde:container:rename_deserialize", rename);
    }

    Ok(())
}

/// Enum counterpart of [`normalize_container_attrs_for_phase`]: tagged enum
/// reprs are rebuilt without the original variant attrs by
/// [`rewrite_enum_repr_for_phase`], but untagged enums keep their
/// `DataType::Enum` shape (the repr rewrite returns early for them) and
/// variant-level `#[serde(untagged)]` variants keep their attrs via
/// [`clone_variant_with_unnamed_fields`], so the consumed directional attrs
/// must be stripped here as well.
fn normalize_enum_attrs_for_phase(e: &mut Enum, mode: PhaseRewrite) -> Result<(), Error> {
    if mode == PhaseRewrite::Unified {
        return Ok(());
    }

    normalize_container_attrs_for_phase(&mut e.attributes, mode)?;

    for (_, variant) in &mut e.variants {
        // Variant renames were already consumed by `serialized_variant_name`
        // (and are wire-irrelevant for untagged variants), `rename_all` was
        // applied to the variant's field names by `rewrite_fields_for_phase`,
        // and variants skipped in this phase were already dropped by
        // `filter_enum_variants_for_phase`.
        variant.attributes.remove_all([
            "serde:variant:rename_serialize",
            "serde:variant:rename_deserialize",
            "serde:variant:rename_all_serialize",
            "serde:variant:rename_all_deserialize",
            "serde:variant:skip_serializing",
            "serde:variant:skip_deserializing",
        ]);
    }

    Ok(())
}

fn rewrite_struct_repr_for_phase(
    strct: &mut Struct,
    mode: PhaseRewrite,
    container_name: Option<&str>,
) -> Result<(), Error> {
    let Some((tag, rename_serialize, rename_deserialize)) =
        SerdeContainerAttrs::from_attributes(&strct.attributes)?.map(|attrs| {
            (
                attrs.tag.clone(),
                attrs.rename_serialize.clone(),
                attrs.rename_deserialize.clone(),
            )
        })
    else {
        return Ok(());
    };

    let Some(tag) = tag.as_deref() else {
        return Ok(());
    };

    let Fields::Named(named) = &mut strct.fields else {
        return Ok(());
    };

    if named.fields.iter().any(|(name, field)| {
        name.as_ref() == tag
            && field
                .ty
                .as_ref()
                .is_some_and(is_generated_string_literal_datatype)
    }) {
        return Ok(());
    }

    let serialized_name = match select_phase_string(
        mode,
        rename_serialize.as_deref(),
        rename_deserialize.as_deref(),
        "struct rename",
        container_name.unwrap_or("<anonymous struct>"),
    )? {
        Some(rename) => rename.to_string(),
        None => container_name.map(str::to_owned).ok_or_else(|| {
            Error::invalid_phased_type_usage("<anonymous struct>", ProjectionIssue::MissingTagValue)
        })?,
    };

    named.fields.insert(
        0,
        (
            Cow::Owned(tag.to_string()),
            Field::new(string_literal_datatype(serialized_name)),
        ),
    );

    Ok(())
}

fn should_skip_field_for_mode(field: &Field, mode: PhaseRewrite) -> Result<bool, Error> {
    if field
        .attributes
        .contains_key("specta:serde_newtype_skip_ignored")
    {
        return Ok(false);
    }
    let (skip_serializing, skip_deserializing) = SerdeFieldAttrs::skip_flags(&field.attributes);

    Ok(match mode {
        PhaseRewrite::Serialize => skip_serializing,
        PhaseRewrite::Deserialize => skip_deserializing,
        PhaseRewrite::Unified => skip_serializing || skip_deserializing,
    })
}

/// Whether a tuple struct's skipped `ty: None` slots must survive the
/// rewrite so the declared arity reaches the renderer. serde keeps the
/// sequence representation for skip-reduced tuple structs
/// (`S(#[serde(skip)] u8, #[serde(default)] u8)` serializes to `[2]` and
/// accepts `[]`), so when a default — field-level on a surviving element or
/// container-level — makes elements omittable, collapsing to a bare newtype
/// would lose both the array shape and the deserialize `?`. The condition is
/// deliberately phase-symmetric (attrs, not the phase-computed `optional`
/// flag) so both split halves keep the same arity. Without a default in
/// play the historical collapsed rendering is kept.
fn unnamed_skip_slots_need_preserving(
    unnamed: &UnnamedFields,
    container_default: bool,
) -> Result<bool, Error> {
    if unnamed.fields.len() <= 1 || unnamed.fields.iter().all(|field| field.ty.is_some()) {
        return Ok(false);
    }

    if container_default {
        return Ok(true);
    }

    for field in unnamed_live_fields(unnamed) {
        if SerdeFieldAttrs::from_attributes(&field.attributes)?.is_some_and(|attrs| attrs.default) {
            return Ok(true);
        }
    }

    Ok(false)
}

fn unnamed_conditional_skip_slots_need_preserving(
    unnamed: &UnnamedFields,
    mode: PhaseRewrite,
) -> Result<bool, Error> {
    if unnamed.fields.len() <= 1 {
        return Ok(false);
    }

    let mut has_skipped_slot = false;
    let mut has_live_conditional_omission = false;
    for field in &unnamed.fields {
        let skipped = field.ty.is_none() || should_skip_field_for_mode(field, mode)?;
        has_skipped_slot |= skipped;
        has_live_conditional_omission |= !skipped
            && (field.optional
                || SerdeFieldAttrs::from_attributes(&field.attributes)?
                    .is_some_and(|attrs| attrs.skip_serializing_if.is_some()));
    }

    Ok(has_skipped_slot && has_live_conditional_omission)
}

fn skipped_field_marker(field: &Field) -> Field {
    let mut skipped = Field::default();
    skipped.optional = field.optional;
    skipped.deprecated = field.deprecated.clone();
    skipped.docs = field.docs.clone();
    skipped.attributes = field.attributes.clone();
    skipped
}

fn unnamed_live_fields(unnamed: &UnnamedFields) -> impl Iterator<Item = &Field> {
    unnamed.fields.iter().filter(|field| field.ty.is_some())
}

fn unnamed_live_field_count(unnamed: &UnnamedFields) -> usize {
    unnamed_live_fields(unnamed).count()
}

fn rewrite_enum_repr_for_phase(
    e: &mut Enum,
    mode: PhaseRewrite,
    original_types: &Types,
) -> Result<(), Error> {
    if e.attributes
        .contains_key("specta_serde:enum_repr_rewritten")
    {
        return Ok(());
    }

    let repr = EnumRepr::from_attrs(&e.attributes)?;
    if matches!(repr, EnumRepr::Untagged) {
        rewrite_container_untagged_unit_variants(e, mode)?;
        // Mark like every other branch so idempotency across passes comes
        // from explicit tracking, never from shape reasoning (the unit
        // rewrite happens to be shape-idempotent, but that's exactly the
        // kind of invariant this marker exists to not rely on). Unlike the
        // other branches we keep the remaining attributes: the untagged repr
        // attribute must stay visible to later consumers (e.g.
        // `internal_tag_payload_compatibility` unions an untagged payload's
        // variants instead of rejecting it).
        e.attributes
            .insert("specta_serde:enum_repr_rewritten", true);
        return Ok(());
    }

    let container_attrs = SerdeContainerAttrs::from_attributes(&e.attributes)?;
    // `deny_unknown_fields` describes the enum's own objects rather than its
    // tagging representation, so it must survive the rewrite below. Exporters
    // need it to close named-field variant payloads, which Serde also rejects
    // unknown keys in.
    let deny_unknown_fields = container_attrs
        .as_ref()
        .is_some_and(|attrs| attrs.deny_unknown_fields);
    let variants = std::mem::take(&mut e.variants);
    let mut transformed = Vec::with_capacity(variants.len());
    for (variant_name, variant) in variants {
        if variant.skip {
            continue;
        }

        let variant_attrs = SerdeVariantAttrs::from_attributes(&variant.attributes)?;
        if variant_attrs
            .as_ref()
            .is_some_and(|attrs| variant_is_skipped_for_mode(attrs, mode))
        {
            continue;
        }

        let hidden_external_payload =
            matches!(repr, EnumRepr::External) && variant_has_hidden_wire_field(&variant, mode)?;
        if variant_attrs.as_ref().is_some_and(|attrs| attrs.untagged) {
            let mut transformed_variant = transform_untagged_variant(&variant)?;
            // Clear attributes like the other transformed variants below, so
            // later passes (which still filter and walk variants before the
            // marker check) see a plain, already-rewritten variant.
            transformed_variant.attributes = Default::default();
            if hidden_external_payload {
                transformed_variant
                    .attributes
                    .insert("specta_serde:hidden_external_payload", true);
            }
            transformed.push((Cow::Owned(variant_name.into_owned()), transformed_variant));
            continue;
        }

        let serialized_name =
            serialized_variant_name(&variant_name, &variant, &container_attrs, mode)?;
        let aliases = variant_attrs
            .as_ref()
            .filter(|_| matches!(mode, PhaseRewrite::Unified | PhaseRewrite::Deserialize))
            .map(|attrs| attrs.aliases.as_slice())
            .unwrap_or(&[]);
        let names = std::iter::once(serialized_name).chain(aliases.iter().cloned());

        for serialized_name in names {
            let widen_tag = matches!(mode, PhaseRewrite::Unified | PhaseRewrite::Deserialize)
                && variant_attrs.as_ref().is_some_and(|attrs| attrs.other);
            let mut transformed_variant = match &repr {
                EnumRepr::External => transform_external_variant(
                    serialized_name.clone(),
                    &variant,
                    widen_tag,
                    deny_unknown_fields,
                    mode,
                )?,
                EnumRepr::Internal { tag } => transform_internal_variant(
                    serialized_name.clone(),
                    tag.as_ref(),
                    &variant,
                    original_types,
                    widen_tag,
                    mode,
                )?,
                EnumRepr::Adjacent { tag, content } => {
                    if tag == content {
                        return Err(Error::invalid_enum_representation(
                            ProjectionIssue::DuplicateTagField(tag.to_string()),
                        ));
                    }

                    transform_adjacent_variant(
                        serialized_name.clone(),
                        tag.as_ref(),
                        content.as_ref(),
                        &variant,
                        widen_tag,
                        deny_unknown_fields,
                        mode,
                    )?
                }
                EnumRepr::Untagged => unreachable!(),
            };

            transformed_variant.attributes = Default::default();
            if deny_unknown_fields && matches!(repr, EnumRepr::Internal { .. }) {
                close_variant_object(&mut transformed_variant);
            }
            if hidden_external_payload {
                transformed_variant
                    .attributes
                    .insert("specta_serde:hidden_external_payload", true);
            }
            if widen_tag {
                transformed_variant
                    .attributes
                    .insert("specta_serde:variant_other", true);
            }
            if matches!(repr, EnumRepr::External)
                && matches!(transformed_variant.fields, Fields::Named(_))
            {
                transformed_variant
                    .attributes
                    .insert("specta:strict_object", true);
            }
            transformed.push((Cow::Owned(serialized_name), transformed_variant));
        }
    }

    e.variants = transformed;
    e.attributes = Default::default();
    e.attributes
        .insert("specta_serde:enum_repr_rewritten", true);
    if deny_unknown_fields {
        e.attributes
            .insert("serde:container:deny_unknown_fields", true);
    }

    Ok(())
}

fn rewrite_identifier_enum_for_phase(
    e: &mut Enum,
    mode: PhaseRewrite,
    original_types: &Types,
    registered: &HashMap<NamedReference, SplitHandles>,
) -> Result<bool, Error> {
    let Some(attrs) = SerdeContainerAttrs::from_attributes(&e.attributes)? else {
        return Ok(false);
    };

    if !attrs.variant_identifier && !attrs.field_identifier {
        return Ok(false);
    }

    if mode != PhaseRewrite::Deserialize {
        return Ok(false);
    }

    let container_attrs = SerdeContainerAttrs::from_attributes(&e.attributes)?;
    let mut variants = Vec::new();
    let mut seen = HashSet::new();

    for (variant_name, variant) in e.variants.iter() {
        let serialized_name = serialized_variant_name(
            variant_name,
            variant,
            &container_attrs,
            PhaseRewrite::Deserialize,
        )?;

        if seen.insert(serialized_name.clone()) {
            variants.push((
                Cow::Owned(serialized_name.clone()),
                identifier_union_variant(string_literal_datatype(serialized_name)),
            ));
        }

        if let Some(variant_attrs) = SerdeVariantAttrs::from_attributes(&variant.attributes)? {
            for alias in &variant_attrs.aliases {
                if seen.insert(alias.clone()) {
                    variants.push((
                        Cow::Owned(alias.clone()),
                        identifier_union_variant(string_literal_datatype(alias.clone())),
                    ));
                }
            }
        }
    }

    variants.push((
        Cow::Borrowed(""),
        identifier_union_variant(DataType::Primitive(specta::datatype::Primitive::u32)),
    ));

    if attrs.field_identifier
        && let Some((_, fallback)) = &e.variants.last()
        && let Fields::Unnamed(unnamed) = &fallback.fields
        && let Some(field) = unnamed.fields.first()
        && let Some(ty) = field.ty.as_ref()
    {
        let mut fallback_ty = ty.clone();
        rewrite_datatype_for_phase(&mut fallback_ty, mode, original_types, registered, None)?;
        variants.push((Cow::Borrowed(""), identifier_union_variant(fallback_ty)));
    }

    e.attributes = Default::default();
    // This synthetic identifier union is already in its final exported
    // shape; see `specta_serde:enum_repr_rewritten`.
    e.attributes
        .insert("specta_serde:enum_repr_rewritten", true);
    e.variants = variants;
    Ok(true)
}

pub(crate) fn container_rename_all_rule(
    attrs: &specta::datatype::Attributes,
    mode: PhaseRewrite,
    context: &str,
    container_name: &str,
) -> Result<Option<RenameRule>, Error> {
    let attrs = SerdeContainerAttrs::from_attributes(attrs)?;

    select_phase_rule(
        mode,
        attrs.as_ref().and_then(|attrs| attrs.rename_all_serialize),
        attrs
            .as_ref()
            .and_then(|attrs| attrs.rename_all_deserialize),
        context,
        container_name,
    )
}

pub(crate) fn enum_variant_field_rename_rule(
    container_attrs: &Option<SerdeContainerAttrs>,
    variant: &Variant,
    mode: PhaseRewrite,
    variant_name: &str,
) -> Result<Option<RenameRule>, Error> {
    let variant_attrs = SerdeVariantAttrs::from_attributes(&variant.attributes)?;

    let variant_rule = select_phase_rule(
        mode,
        variant_attrs
            .as_ref()
            .and_then(|attrs| attrs.rename_all_serialize),
        variant_attrs
            .as_ref()
            .and_then(|attrs| attrs.rename_all_deserialize),
        "enum variant rename_all",
        variant_name,
    )?;

    if variant_rule.is_some() {
        return Ok(variant_rule);
    }

    select_phase_rule(
        mode,
        container_attrs
            .as_ref()
            .and_then(|attrs| attrs.rename_all_fields_serialize),
        container_attrs
            .as_ref()
            .and_then(|attrs| attrs.rename_all_fields_deserialize),
        "enum rename_all_fields",
        variant_name,
    )
}

fn identifier_union_variant(ty: DataType) -> Variant {
    unnamed_variant(vec![Field::new(ty)])
}

fn transform_untagged_variant(variant: &Variant) -> Result<Variant, Error> {
    let payload = variant_payload_field(variant)
        .ok_or_else(|| Error::invalid_external_tagged_variant("<untagged variant>"))?;
    Ok(clone_variant_with_unnamed_fields(variant, vec![payload]))
}

/// Serde writes no discriminant for a container-level `#[serde(untagged)]`
/// enum, so a variant with no live payload serializes as its empty payload
/// rather than its name: a unit variant and a newtype variant whose sole field
/// is serde-skipped both become `null`, while a declared-multi-field tuple
/// reduced to zero live fields stays `[]`. The exporter's serde-agnostic
/// defaults would render the first two as the name string and the last as
/// `never`, so rewrite all of them through [`transform_untagged_variant`],
/// whose [`variant_payload_field`] already distinguishes the `null` and `[]`
/// shapes by declared arity.
///
/// A zero-arg tuple variant (`Variant()`) is left alone: it already renders
/// `[]`, and [`transform_untagged_variant`] would turn it into `null`.
/// Struct variants are left alone too, even when every field is skipped:
/// serde still writes `{}`. A field hidden only from Specta keeps the
/// variant untouched because serde transports its value.
///
/// A second pass (e.g. `PhasesFormat`'s cross-reference resolution pass)
/// never reaches this rewrite again: the caller sets
/// `specta_serde:enum_repr_rewritten` after applying it. (It also happens to be
/// shape-idempotent - a transformed variant becomes `Fields::Unnamed` holding
/// a payload datatype, which no longer matches the empty checks - but the
/// marker is the invariant idempotency relies on.)
fn rewrite_container_untagged_unit_variants(e: &mut Enum, mode: PhaseRewrite) -> Result<(), Error> {
    for (_, variant) in &mut e.variants {
        if untagged_variant_payload_is_empty(variant, mode)? {
            *variant = transform_untagged_variant(variant)?;
        }
    }

    Ok(())
}

/// Whether `variant` carries no live payload on serde's wire in `mode`.
fn untagged_variant_payload_is_empty(variant: &Variant, mode: PhaseRewrite) -> Result<bool, Error> {
    match &variant.fields {
        Fields::Unit => Ok(true),
        Fields::Unnamed(unnamed) if !unnamed.fields.is_empty() => {
            for field in &unnamed.fields {
                if field.ty.is_some() || !should_skip_field_for_mode(field, mode)? {
                    return Ok(false);
                }
            }
            Ok(true)
        }
        Fields::Unnamed(_) | Fields::Named(_) => Ok(false),
    }
}

fn filter_enum_variants_for_phase(e: &mut Enum, mode: PhaseRewrite) -> Result<(), Error> {
    let mut filter_err = None;
    e.variants.retain(|(_, variant)| {
        if variant.skip {
            return false;
        }

        match SerdeVariantAttrs::from_attributes(&variant.attributes) {
            Ok(Some(attrs)) => !variant_is_skipped_for_mode(&attrs, mode),
            Ok(None) => true,
            Err(err) => {
                filter_err = Some(err);
                true
            }
        }
    });

    if let Some(err) = filter_err {
        return Err(err);
    }

    Ok(())
}

fn variant_is_skipped_for_mode(attrs: &SerdeVariantAttrs, mode: PhaseRewrite) -> bool {
    match mode {
        PhaseRewrite::Serialize => attrs.skip_serializing,
        PhaseRewrite::Deserialize => attrs.skip_deserializing,
        PhaseRewrite::Unified => attrs.skip_serializing || attrs.skip_deserializing,
    }
}

pub(crate) fn serialized_variant_name(
    variant_name: &str,
    variant: &Variant,
    container_attrs: &Option<SerdeContainerAttrs>,
    mode: PhaseRewrite,
) -> Result<String, Error> {
    let variant_attrs = SerdeVariantAttrs::from_attributes(&variant.attributes)?;

    if let Some(rename) = select_phase_string(
        mode,
        variant_attrs
            .as_ref()
            .and_then(|attrs| attrs.rename_serialize.as_deref()),
        variant_attrs
            .as_ref()
            .and_then(|attrs| attrs.rename_deserialize.as_deref()),
        "enum variant rename",
        variant_name,
    )? {
        return Ok(rename.to_string());
    }

    Ok(select_phase_rule(
        mode,
        container_attrs
            .as_ref()
            .and_then(|attrs| attrs.rename_all_serialize),
        container_attrs
            .as_ref()
            .and_then(|attrs| attrs.rename_all_deserialize),
        "enum rename_all",
        variant_name,
    )?
    .map_or_else(
        || variant_name.to_string(),
        |rule| rule.apply_to_variant(variant_name),
    ))
}

fn select_phase_string<'a>(
    mode: PhaseRewrite,
    serialize: Option<&'a str>,
    deserialize: Option<&'a str>,
    context: &str,
    name: &str,
) -> Result<Option<&'a str>, Error> {
    Ok(match mode {
        PhaseRewrite::Serialize => serialize,
        PhaseRewrite::Deserialize => deserialize,
        PhaseRewrite::Unified => match (serialize, deserialize) {
            (Some(serialize), Some(deserialize)) if serialize != deserialize => {
                return Err(Error::incompatible_rename(
                    context.to_string(),
                    name,
                    Some(serialize.to_string()),
                    Some(deserialize.to_string()),
                ));
            }
            (serialize, deserialize) => serialize.or(deserialize),
        },
    })
}

pub(crate) fn select_phase_rule(
    mode: PhaseRewrite,
    serialize: Option<RenameRule>,
    deserialize: Option<RenameRule>,
    context: &str,
    name: &str,
) -> Result<Option<RenameRule>, Error> {
    Ok(match mode {
        PhaseRewrite::Serialize => serialize,
        PhaseRewrite::Deserialize => deserialize,
        PhaseRewrite::Unified => match (serialize, deserialize) {
            (Some(serialize), Some(deserialize)) if serialize != deserialize => {
                return Err(Error::incompatible_rename(
                    context.to_string(),
                    name,
                    Some(format!("{serialize:?}")),
                    Some(format!("{deserialize:?}")),
                ));
            }
            (serialize, deserialize) => serialize.or(deserialize),
        },
    })
}

fn resolve_phased_type(
    ty: &DataType,
    mode: PhaseRewrite,
    path: &str,
) -> Result<Option<(Phase, DataType)>, Error> {
    let DataType::Reference(Reference::Opaque(reference)) = ty else {
        return Ok(None);
    };
    let Some(phased) = reference.downcast_ref::<PhasedTy>() else {
        return Ok(None);
    };

    Ok(match mode {
        // Note that we won't hit this if `TSerialize == TDeserialize` because it will just return `T` directly in the `impl Type for Phased<...>`
        PhaseRewrite::Unified => {
            return Err(Error::invalid_phased_type_usage(
                path,
                ProjectionIssue::ExplicitPhases,
            ));
        }
        PhaseRewrite::Serialize => Some((Phase::Serialize, phased.serialize.clone())),
        PhaseRewrite::Deserialize => Some((Phase::Deserialize, phased.deserialize.clone())),
    })
}

fn conversion_datatype_for_mode(
    ty: &DataType,
    mode: PhaseRewrite,
) -> Result<Option<DataType>, Error> {
    Ok(select_conversion_target(ty, mode)?.map(|(_, ty)| ty))
}

fn select_conversion_target(
    ty: &DataType,
    mode: PhaseRewrite,
) -> Result<Option<(Conversion, DataType)>, Error> {
    let attrs = match ty {
        DataType::Struct(s) => &s.attributes,
        DataType::Enum(e) => &e.attributes,
        _ => return Ok(None),
    };

    let Some(parsed) = SerdeContainerAttrs::from_attributes(attrs)? else {
        return Ok(None);
    };
    Ok(conversion_for_phase(&parsed, mode)?.map(|(kind, ty)| (kind, ty.clone())))
}

fn conversion_for_phase(
    attrs: &SerdeContainerAttrs,
    mode: PhaseRewrite,
) -> Result<Option<(Conversion, &DataType)>, Error> {
    let serialize_target = attrs
        .resolved_into
        .as_ref()
        .map(|ty| (Conversion::Into, ty));
    let deserialize_target = attrs
        .resolved_from
        .as_ref()
        .map(|ty| (Conversion::From, ty))
        .or_else(|| {
            attrs
                .resolved_try_from
                .as_ref()
                .map(|ty| (Conversion::TryFrom, ty))
        });

    match mode {
        PhaseRewrite::Serialize => Ok(serialize_target),
        PhaseRewrite::Deserialize => Ok(deserialize_target),
        PhaseRewrite::Unified => match (serialize_target, deserialize_target) {
            (None, None) => Ok(None),
            (Some(serialize), Some(deserialize)) if serialize.1 == deserialize.1 => {
                Ok(Some(serialize))
            }
            _ => Err(Error::incompatible_conversion(
                "container conversion",
                attrs
                    .into
                    .as_ref()
                    .map(|v| format!("into({})", v.type_src))
                    .or_else(|| attrs.from.as_ref().map(|v| format!("from({})", v.type_src)))
                    .or_else(|| {
                        attrs
                            .try_from
                            .as_ref()
                            .map(|v| format!("try_from({})", v.type_src))
                    })
                    .unwrap_or_else(|| "<container>".to_string()),
                attrs.into.as_ref().map(|v| v.type_src.clone()),
                attrs.from.as_ref().map(|v| v.type_src.clone()).or_else(|| {
                    attrs
                        .try_from
                        .as_ref()
                        .map(|v| format!("try_from({})", v.type_src))
                }),
            )
            .with_conversions(attrs)),
        },
    }
}

/// Stamp `#[serde(deny_unknown_fields)]` onto the anonymous named-field payload
/// struct that an externally or adjacently tagged variant wraps.
///
/// Serde applies a container's `deny_unknown_fields` to each variant's payload,
/// so exporters must close the nested object. The tag wrapper itself is strict
/// regardless of this, since it holds exactly the tag key(s).
///
/// A field alias can turn the generated struct into an intersection. Follow its object parts, but leave tuple payloads and named references alone. Tuple variants use arrays, and changing a shared definition would also close the object everywhere else it appears.
fn close_named_payload(field: &mut Field) {
    if let Some(ty) = &mut field.ty {
        close_object(ty);
    }
}

fn close_variant_object(variant: &mut Variant) {
    if let Fields::Unnamed(fields) = &mut variant.fields
        && let [field] = fields.fields.as_mut_slice()
    {
        close_named_payload(field);
    }
}

/// Mark the parts that describe one object. An intersection has no attributes of its own, so exporters look for the marker on the base record or an alias group.
///
/// An optional flattened field can yield a union of objects with and without its keys. Each branch must enforce the same policy, including the branch with no flattened keys.
fn close_object(ty: &mut DataType) {
    match ty {
        DataType::Struct(record) if matches!(record.fields, Fields::Named(_)) => {
            record
                .attributes
                .insert("serde:container:deny_unknown_fields", true);
        }
        DataType::Enum(group) if group.attributes.contains_key("specta_serde:alias_union") => {
            group
                .attributes
                .insert("serde:container:deny_unknown_fields", true);
        }
        DataType::Intersection(parts) => {
            if let Some((base, siblings)) = parts.split_first_mut() {
                close_object(base);
                for part in siblings {
                    if matches!(part, DataType::Enum(group) if group.attributes.contains_key("specta_serde:alias_union"))
                    {
                        close_object(part);
                    }
                }
            }
        }
        DataType::Enum(group)
            if group
                .attributes
                .contains_key("specta_serde:optional_flatten_union") =>
        {
            for (_, branch) in &mut group.variants {
                close_variant_object(branch);
            }
        }
        _ => {}
    }
}

fn transform_external_variant(
    serialized_name: String,
    variant: &Variant,
    widen_tag: bool,
    deny_unknown_fields: bool,
    mode: PhaseRewrite,
) -> Result<Variant, Error> {
    // Only a genuine newtype variant (declared arity 1) collapses to a unit
    // string when its sole field is skipped. A declared-multi-field tuple
    // variant stays a tuple variant even when *serde* skips reduce it to 0
    // live fields -- serde still requires (and emits) an empty array payload,
    // so it must render as `{ Name: [] }`, not a bare string literal. A
    // payload hidden by `#[specta(skip)]` instead follows the hidden-field
    // convention (the bare string, like the pre-rewrite behavior): serde
    // still transports the values, so fabricating `[]` would be wrong.
    let collapses_to_unit =
        variant_collapses_to_unit(variant) || variant_payload_is_hidden(variant, mode)?;

    Ok(match &variant.fields {
        Fields::Unit => clone_variant_with_unnamed_fields(
            variant,
            vec![Field::new(if widen_tag {
                DataType::Primitive(Primitive::str)
            } else {
                string_literal_datatype(serialized_name)
            })],
        ),
        _ if collapses_to_unit => clone_variant_with_unnamed_fields(
            variant,
            vec![Field::new(if widen_tag {
                DataType::Primitive(Primitive::str)
            } else {
                string_literal_datatype(serialized_name)
            })],
        ),
        _ => {
            let mut payload = variant_payload_field(variant)
                .ok_or_else(|| Error::invalid_external_tagged_variant(serialized_name.clone()))?;
            if deny_unknown_fields {
                close_named_payload(&mut payload);
            }
            // The variant key is always required on the wire, even when the
            // payload field was defaulted or skipped on deserialize: serde
            // only applies those attributes to the payload *value*, never to
            // the key that names the variant.
            payload.optional = false;
            payload
                .attributes
                .insert("specta_serde:variant_payload_key", true);

            clone_variant_with_named_fields(variant, vec![(Cow::Owned(serialized_name), payload)])
        }
    })
}

fn transform_adjacent_variant(
    serialized_name: String,
    tag: &str,
    content: &str,
    variant: &Variant,
    widen_tag: bool,
    deny_unknown_fields: bool,
    mode: PhaseRewrite,
) -> Result<Variant, Error> {
    // The tag and, for every variant with a payload, the content.
    let mut fields: Vec<(Cow<'static, str>, Field)> = Vec::with_capacity(2);
    fields.push((
        Cow::Owned(tag.to_string()),
        Field::new(if widen_tag {
            DataType::Primitive(Primitive::str)
        } else {
            string_literal_datatype(serialized_name.clone())
        }),
    ));

    // Every non-unit variant kind carries a `content` key, even when the
    // payload itself is empty: `Foo {}` -> `content: {}`, `Foo()` -> `content:
    // []`, and a declared-multi-field tuple reduced to 0 live fields by
    // `#[serde(skip)]` -> `content: []`. Only genuine unit variants omit it in
    // both phases; newtype variants collapsed to unit by a skipped sole field
    // omit it on serialize only (see below).
    if variant_payload_is_hidden(variant, mode)? {
        // Hidden-field convention: serde still transports the
        // `#[specta(skip)]`ped values under `content`, but the user asked to
        // hide them, so `content` is omitted entirely (fabricating `[]`
        // would claim a wire shape serde rejects).
    } else if !variant_collapses_to_unit(variant) {
        let mut payload = variant_payload_field(variant)
            .ok_or_else(|| Error::invalid_adjacent_tagged_variant(serialized_name.clone()))?;
        if deny_unknown_fields {
            close_named_payload(&mut payload);
        }
        // serde's adjacent deserializer routes a missing `content` key
        // through `missing_field`, which yields `None` for a *newtype*
        // `Option` payload even without any skip attrs -- `{"t":"V"}`
        // deserializes to `V(None)` while the serializer always emits
        // `content`. Deserialize-facing shapes therefore keep `content`
        // optional in exactly that case. A field-level `#[serde(default)]`
        // or `skip_deserializing` does *not* make the key omittable, so it
        // must not leak in from the payload field's own `optional` flag.
        payload.optional = matches!(mode, PhaseRewrite::Deserialize | PhaseRewrite::Unified)
            && sole_live_field_is_nullable(variant);
        payload
            .attributes
            .insert("specta_serde:variant_payload_key", true);
        fields.push((Cow::Owned(content.to_string()), payload));
    } else if !matches!(variant.fields, Fields::Unit) && sole_field_is_serde_skipped(variant, mode)?
    {
        // A newtype variant collapsed to unit by a serde-skipped sole field
        // is asymmetric under adjacent tagging: serde's serializer omits
        // `content` entirely (like a unit variant), but its deserializer
        // still requires `content` to be present and exactly `null` --
        // UNLESS the skipped field is an `Option`, which serde's
        // `missing_field` helper deserializes as `None` when the key is
        // absent, making `content` genuinely optional on deserialize too.
        // `DataType::Tuple(vec![])` renders as `null`.
        //
        // A sole field hidden WITHOUT a serde skip (`#[specta(skip)]` or a
        // hand-built `Field { ty: None, .. }`) does not take this branch:
        // serde still transports the payload symmetrically, the skip merely
        // hides it from the export, so `content` is omitted in every mode
        // (the `else` fall-through), matching the hidden-field convention.
        let skipped_nullable = skipped_sole_field_is_nullable(variant);
        match mode {
            PhaseRewrite::Serialize => {}
            PhaseRewrite::Deserialize => {
                let mut field = Field::new(DataType::Tuple(Tuple::new(vec![])));
                field.optional = skipped_nullable;
                fields.push((Cow::Owned(content.to_string()), field));
            }
            PhaseRewrite::Unified => {
                // For `Option` fields `content?: null` is exact for both
                // directions. The non-`Option` case is rejected up front by
                // `validate_adjacent_collapsed_newtype_variants` (unified
                // mode can't represent its ser/de asymmetry), so this branch
                // is defensive best-effort for datatypes that bypassed
                // validation: it accepts serde's serialize output (no key)
                // while still letting callers write the `content: null` the
                // deserializer demands.
                let mut field = Field::new(DataType::Tuple(Tuple::new(vec![])));
                field.optional = true;
                fields.push((Cow::Owned(content.to_string()), field));
            }
        }
    }

    Ok(clone_variant_with_named_fields(variant, fields))
}

fn transform_internal_variant(
    serialized_name: String,
    tag: &str,
    variant: &Variant,
    original_types: &Types,
    widen_tag: bool,
    mode: PhaseRewrite,
) -> Result<Variant, Error> {
    let tag_ty = if widen_tag {
        DataType::Primitive(Primitive::str)
    } else {
        string_literal_datatype(serialized_name.clone())
    };
    let mut fields: Vec<(Cow<'static, str>, Field)> =
        vec![(Cow::Owned(tag.to_string()), Field::new(tag_ty.clone()))];

    match &variant.fields {
        Fields::Unit => {}
        Fields::Named(named) => {
            // If any named field is `#[serde(flatten)]`, serde merges its
            // contents at the variant's top level alongside the tag. Mirror
            // the unnamed-payload path: build an Intersection of `{tag}`,
            // each flattened field's payload type, and (if any) a struct of
            // the remaining non-flattened fields. Without this, the flatten
            // attribute survives to the typescript exporter, which writes
            // the field literally as `inner: T` instead of merging it.
            let has_flattened = named
                .fields
                .iter()
                .any(|(_, field)| field_is_flattened(field));
            if has_flattened {
                let mut mandatory_parts: Vec<DataType> = Vec::new();
                let mut optional_parts: Vec<DataType> = Vec::new();
                let mut leftover: Vec<(Cow<'static, str>, Field)> = Vec::new();
                for (name, field) in named.fields.iter().cloned() {
                    if field_is_flattened(&field) {
                        if let Some(ty) = field.ty {
                            // See `flatten_intersection_with_optionals` on why
                            // a flattened `Option<T>` field needs to become a
                            // union branch rather than an unconditional
                            // intersection part.
                            let (ty, was_nullable) = strip_nullable(ty);
                            let optional_payload = was_nullable
                                || flattened_payload_is_optional(&ty, original_types, mode)?;
                            let ty = flattened_payload_datatype(
                                ty,
                                mode,
                                original_types,
                                &HashMap::new(),
                            )?;
                            if field
                                .attributes
                                .contains_key("specta_serde:conditional_omission")
                                || optional_payload
                            {
                                optional_parts.push(ty);
                            } else {
                                mandatory_parts.push(ty);
                            }
                        }
                    } else {
                        leftover.push((name, field));
                    }
                }
                let mut surrounding_keys = FlattenedKeys {
                    exact: fields.iter().map(|(name, _)| name.to_string()).collect(),
                    any: false,
                };
                for (name, field) in &leftover {
                    if field.ty.is_some() {
                        surrounding_keys.exact.insert(name.to_string());
                    }
                }
                let mut flattened_key_counts = HashMap::<String, usize>::new();
                for ty in mandatory_parts.iter().chain(&optional_parts) {
                    let mut keys = FlattenedKeys::default();
                    collect_flattened_keys(
                        ty,
                        mode,
                        original_types,
                        &mut FlattenedAliasVisits::default(),
                        &mut keys,
                    );
                    for key in keys.exact {
                        *flattened_key_counts.entry(key).or_default() += 1;
                    }
                    surrounding_keys.any |= keys.any;
                }
                surrounding_keys.exact.extend(
                    flattened_key_counts
                        .into_iter()
                        .filter_map(|(key, count)| (count > 1).then_some(key)),
                );
                if matches!(mode, PhaseRewrite::Unified) {
                    for ty in mandatory_parts.iter_mut().chain(&mut optional_parts) {
                        relax_alias_exclusions(ty, &surrounding_keys);
                    }
                }

                let tag_fields = named_struct(fields);
                let leftover = if leftover.is_empty() {
                    None
                } else {
                    let mut flattened_keys = FlattenedKeys::default();
                    for ty in mandatory_parts.iter().chain(&optional_parts) {
                        collect_flattened_keys(
                            ty,
                            mode,
                            original_types,
                            &mut FlattenedAliasVisits::default(),
                            &mut flattened_keys,
                        );
                    }
                    collect_field_keys(
                        &tag_fields.fields,
                        None,
                        mode,
                        original_types,
                        &mut FlattenedAliasVisits::default(),
                        &mut flattened_keys,
                    );
                    let mut leftover = named_struct(leftover);
                    Some(
                        lower_field_aliases_for_phase_with_relaxed_names(
                            &mut leftover.fields,
                            mode,
                            true,
                            matches!(mode, PhaseRewrite::Unified).then_some(&flattened_keys),
                        )?
                        .unwrap_or(DataType::Struct(leftover)),
                    )
                };
                let mut mandatory = Vec::with_capacity(mandatory_parts.len() + 2);
                mandatory.push(DataType::Struct(tag_fields));
                mandatory.extend(leftover);
                mandatory.extend(mandatory_parts);
                return Ok(clone_variant_with_unnamed_fields(
                    variant,
                    vec![Field::new(flatten_intersection_with_optionals(
                        mandatory,
                        optional_parts,
                    ))],
                ));
            }
            fields.extend(named.fields.iter().cloned());
        }
        Fields::Unnamed(unnamed) => {
            if variant_payload_is_hidden(variant, mode)? {
                return Err(Error::invalid_internally_tagged_variant(
                    serialized_name,
                    ProjectionIssue::HiddenInternalPayload,
                ));
            }

            let live_field_count = unnamed_live_field_count(unnamed);

            if live_field_count == 0 {
                return Ok(clone_variant_with_named_fields(variant, fields));
            }

            let non_skipped = unnamed_live_fields(unnamed).collect::<Vec<_>>();

            if live_field_count != 1 {
                return Err(Error::invalid_internally_tagged_variant(
                    serialized_name,
                    ProjectionIssue::MultipleInternalFields,
                ));
            }

            let payload_field = non_skipped
                .into_iter()
                .next()
                .expect("checked above")
                .clone();
            let payload_ty = payload_field.ty.clone().expect("checked above");
            let Some(payload) = internal_tag_payload_compatibility(
                &payload_ty,
                original_types,
                &mut HashSet::new(),
                mode,
            )?
            else {
                return Err(Error::invalid_internally_tagged_variant(
                    serialized_name,
                    ProjectionIssue::InvalidInternalPayload,
                ));
            };

            if !payload.is_effectively_empty {
                let contextual_payload = flattened_payload_datatype(
                    payload_ty.clone(),
                    mode,
                    original_types,
                    &HashMap::new(),
                )?;
                let mut payload_ty = if contextual_payload != payload_ty {
                    contextual_payload
                } else {
                    payload.replacement.unwrap_or(payload_ty)
                };
                // Serde writes the tag as a sibling entry of a map payload, so
                // an index signature whose keys may include the tag would
                // demand that entry's value be both the tag literal and the
                // map's value type. Widen the values instead; see
                // `widen_internal_tag_map_payload`.
                if let Some(widened) = widen_internal_tag_map_payload(
                    &payload_ty,
                    tag,
                    &tag_ty,
                    original_types,
                    mode,
                    &mut HashSet::new(),
                )? {
                    payload_ty = widened;
                }
                let surrounding_keys = FlattenedKeys {
                    exact: fields.iter().map(|(name, _)| name.to_string()).collect(),
                    any: false,
                };
                suppress_alias_branches_for_reserved_keys(&mut payload_ty, &surrounding_keys);
                relax_alias_exclusions(&mut payload_ty, &surrounding_keys);
                return Ok(clone_variant_with_unnamed_fields(
                    variant,
                    vec![Field::new(DataType::Intersection(vec![
                        named_struct(fields).into(),
                        payload_ty,
                    ]))],
                ));
            }
        }
    }

    Ok(clone_variant_with_named_fields(variant, fields))
}

/// Widens a map payload's value type so it also accepts the internal tag's
/// literal, making `{ tag: "Variant" } & { [key in string]: V }` inhabitable.
///
/// Serde's internally tagged serializer writes the tag as one more entry of
/// the payload map (`{"t":"Variant","k1":v1}`). When the map's keys can be
/// the tag name, the tag entry's value is the tag literal, not `V`, so the
/// exported index signature must accept both. Widening the value type keeps
/// the tag's literal type (unlike widening the tag field, which would lose
/// discriminant narrowing) and leaves every non-tag key's type untouched.
///
/// The payload is resolved through newtype/transparent structs and named
/// references so a wrapper around the map is widened at this use site. A
/// reference's declaration is shared, so it is inlined here rather than
/// mutated: only the map spine is copied, and its key/value types keep
/// whatever references they had.
///
/// Returns `None` when the payload is not a map whose keys can include the
/// tag, leaving the existing lowering untouched.
fn widen_internal_tag_map_payload(
    ty: &DataType,
    tag: &str,
    tag_ty: &DataType,
    original_types: &Types,
    mode: PhaseRewrite,
    seen: &mut HashSet<Reference>,
) -> Result<Option<DataType>, Error> {
    if let Some(converted) = conversion_datatype_for_mode(ty, mode)?
        && converted != *ty
    {
        return widen_internal_tag_map_payload(&converted, tag, tag_ty, original_types, mode, seen);
    }

    match ty {
        DataType::Map(map)
            if map_key_can_be_tag(map.key_ty(), tag, original_types, mode, seen)? =>
        {
            let mut map = map.clone();
            map.set_value_ty(widen_map_value_for_tag(
                map.value_ty().clone(),
                tag_ty.clone(),
            ));
            Ok(Some(DataType::Map(map)))
        }
        DataType::Reference(Reference::Named(reference)) => {
            let Some(body) = resolved_reference_payload(reference, original_types) else {
                return Ok(None);
            };
            let key = Reference::Named(reference.clone());
            if !seen.insert(key.clone()) {
                return Ok(None);
            }
            let widened =
                widen_internal_tag_map_payload(&body, tag, tag_ty, original_types, mode, seen)?;
            seen.remove(&key);
            Ok(widened)
        }
        DataType::Struct(strct) => {
            let Some(inner_ty) = single_wire_payload(strct, mode)? else {
                return Ok(None);
            };
            widen_internal_tag_map_payload(inner_ty, tag, tag_ty, original_types, mode, seen)
        }
        DataType::Intersection(parts) => {
            let mut widened = Vec::with_capacity(parts.len());
            let mut changed = false;
            for part in parts {
                match widen_internal_tag_map_payload(part, tag, tag_ty, original_types, mode, seen)?
                {
                    Some(part) => {
                        changed = true;
                        widened.push(part);
                    }
                    None => widened.push(part.clone()),
                }
            }
            Ok(changed.then_some(DataType::Intersection(widened)))
        }
        _ => Ok(None),
    }
}

/// The declaration body a named reference points at, with its use-site
/// generic arguments substituted. Inline references carry their own body.
fn resolved_reference_payload(reference: &NamedReference, types: &Types) -> Option<DataType> {
    match &reference.inner {
        NamedReferenceType::Inline { dt, .. } => Some((**dt).clone()),
        NamedReferenceType::Reference { .. } | NamedReferenceType::Recursive(_) => {
            let mut body = types.get(reference)?.ty.clone()?;
            substitute_generics(&mut body, reference.generics());
            Some(body)
        }
    }
}

/// The payload a newtype or `#[serde(transparent)]` struct writes in place of
/// itself, when every other field is genuinely absent from the wire.
fn single_wire_payload(strct: &Struct, mode: PhaseRewrite) -> Result<Option<&DataType>, Error> {
    let transparent = SerdeContainerAttrs::from_attributes(&strct.attributes)?
        .is_some_and(|attrs| attrs.transparent);
    match &strct.fields {
        Fields::Unit => Ok(None),
        Fields::Unnamed(unnamed) if transparent || unnamed.fields.len() == 1 => {
            sole_live_payload(unnamed.fields.iter(), mode)
        }
        Fields::Named(named) if transparent => {
            sole_live_payload(named.fields.iter().map(|(_, field)| field), mode)
        }
        _ => Ok(None),
    }
}

fn sole_live_payload<'a>(
    fields: impl Iterator<Item = &'a Field>,
    mode: PhaseRewrite,
) -> Result<Option<&'a DataType>, Error> {
    let mut payload = None;
    for field in fields {
        match &field.ty {
            Some(_) if payload.is_some() => return Ok(None),
            Some(ty) => payload = Some(ty),
            None if !should_skip_field_for_mode(field, mode)? => return Ok(None),
            None => {}
        }
    }

    Ok(payload)
}

/// Whether a map key type can serialize to the internal tag's name.
///
/// String-like keys can be any string. A unit-only enum key is a finite set of
/// literals, so it only collides when the tag is one of them. Anything whose
/// key set isn't statically known is treated as colliding: widening a value
/// type that didn't need it is harmless, while missing a collision exports an
/// uninhabitable type.
fn map_key_can_be_tag(
    key: &DataType,
    tag: &str,
    original_types: &Types,
    mode: PhaseRewrite,
    seen: &mut HashSet<Reference>,
) -> Result<bool, Error> {
    match key {
        DataType::Primitive(Primitive::str | Primitive::char) => Ok(true),
        DataType::Primitive(_) => Ok(false),
        DataType::Generic(_) | DataType::Reference(Reference::Opaque(_)) => Ok(true),
        DataType::Enum(enm) => enum_key_can_be_tag(enm, tag, mode),
        DataType::Reference(Reference::Named(reference)) => {
            let Some(body) = resolved_reference_payload(reference, original_types) else {
                return Ok(true);
            };
            let key = Reference::Named(reference.clone());
            if !seen.insert(key.clone()) {
                return Ok(true);
            }
            let can_be_tag = map_key_can_be_tag(&body, tag, original_types, mode, seen)?;
            seen.remove(&key);
            Ok(can_be_tag)
        }
        DataType::Struct(strct) => match single_wire_payload(strct, mode)? {
            Some(inner_ty) => map_key_can_be_tag(inner_ty, tag, original_types, mode, seen),
            None => Ok(true),
        },
        DataType::Intersection(parts) => {
            for part in parts {
                if !map_key_can_be_tag(part, tag, original_types, mode, seen)? {
                    return Ok(false);
                }
            }
            Ok(true)
        }
        DataType::List(_) | DataType::Map(_) | DataType::Nullable(_) | DataType::Tuple(_) => {
            Ok(false)
        }
    }
}

/// Whether a unit-only enum key serializes to the tag name. The declaration
/// carries source names, so serde renames are applied here for the phase
/// being lowered (a map key that deserializes from an alias collides too).
fn enum_key_can_be_tag(enm: &Enum, tag: &str, mode: PhaseRewrite) -> Result<bool, Error> {
    if !matches!(
        EnumRepr::from_attrs(&enm.attributes),
        Ok(EnumRepr::External)
    ) {
        return Ok(true);
    }

    let container_attrs = SerdeContainerAttrs::from_attributes(&enm.attributes)?;
    for (name, variant) in &enm.variants {
        if !matches!(variant.fields, Fields::Unit) {
            return Ok(true);
        }

        let variant_attrs = SerdeVariantAttrs::from_attributes(&variant.attributes)?;
        if let Some(attrs) = &variant_attrs {
            if variant_is_skipped_for_mode(attrs, mode) {
                continue;
            }
            if attrs.other {
                return Ok(true);
            }
        }

        // Check each direction separately rather than asking for the
        // unified name: a conflicting serialize/deserialize rename is not an
        // error here, it just means the key has two possible wire names.
        let directions: &[PhaseRewrite] = match mode {
            PhaseRewrite::Serialize => &[PhaseRewrite::Serialize],
            PhaseRewrite::Deserialize => &[PhaseRewrite::Deserialize],
            PhaseRewrite::Unified => &[PhaseRewrite::Serialize, PhaseRewrite::Deserialize],
        };
        for direction in directions {
            if serialized_variant_name(name, variant, &container_attrs, *direction)? == tag {
                return Ok(true);
            }
        }

        let aliases_collide = !matches!(mode, PhaseRewrite::Serialize)
            && variant_attrs
                .as_ref()
                .is_some_and(|attrs| attrs.aliases.iter().any(|alias| alias == tag));
        if aliases_collide {
            return Ok(true);
        }
    }

    Ok(false)
}

fn widen_map_value_for_tag(value: DataType, tag_ty: DataType) -> DataType {
    if value == tag_ty {
        return value;
    }

    let mut union = Enum::default();
    union.variants = [value, tag_ty]
        .into_iter()
        .map(|ty| (Cow::Borrowed(""), unnamed_variant(vec![Field::new(ty)])))
        .collect();
    // This synthetic union is already in its final exported shape; see
    // `specta_serde:enum_repr_rewritten`.
    union
        .attributes
        .insert("specta_serde:enum_repr_rewritten", true);
    union
        .attributes
        .insert("specta_serde:internal_tag_map_value", true);
    DataType::Enum(union)
}

/// A struct with exactly `fields`.
///
/// Building through `Struct::named` pushes one field at a time, and a vector
/// grown that way reserves room for at least four fields. The lowering builds
/// many one- and two-field structs, so taking the vector as it is avoids paying
/// for that slack on each.
fn named_struct(fields: Vec<(Cow<'static, str>, Field)>) -> Struct {
    let mut strct = Struct::named().build_struct();
    if let Fields::Named(named) = &mut strct.fields {
        named.fields = fields;
    }
    strct
}

/// A struct variant with exactly `fields`. See [`named_struct`].
fn named_variant(fields: Vec<(Cow<'static, str>, Field)>) -> Variant {
    let mut variant = Variant::named().build();
    if let Fields::Named(named) = &mut variant.fields {
        named.fields = fields;
    }
    variant
}

/// A tuple variant with exactly `fields`. See [`named_struct`].
fn unnamed_variant(fields: Vec<Field>) -> Variant {
    let mut variant = Variant::unnamed().build();
    if let Fields::Unnamed(unnamed) = &mut variant.fields {
        unnamed.fields = fields;
    }
    variant
}

fn string_literal_datatype(value: String) -> DataType {
    let mut value_enum = Enum::default();
    value_enum.variants = vec![(Cow::Owned(value), Variant::unit())];
    // This synthetic single-variant literal (e.g. a tag field's type) is
    // already in its final exported shape; see `specta_serde:enum_repr_rewritten`.
    value_enum
        .attributes
        .insert("specta_serde:enum_repr_rewritten", true);
    DataType::Enum(value_enum)
}

fn is_generated_string_literal_datatype(ty: &DataType) -> bool {
    let DataType::Enum(e) = ty else {
        return false;
    };

    let Some((_, variant)) = e.variants.first() else {
        return false;
    };

    if e.variants.len() != 1 {
        return false;
    }

    match &variant.fields {
        Fields::Unit => true,
        Fields::Unnamed(fields) if fields.fields.len() == 1 => fields
            .fields
            .first()
            .and_then(|field| field.ty.as_ref())
            .is_some_and(is_generated_string_literal_datatype),
        _ => false,
    }
}

/// A variant/struct whose declared arity collapses to serde's unit
/// representation: genuine unit fields, and newtype (declared arity 1)
/// unnamed fields whose sole field has been skipped. Every other shape
/// (including empty tuples/structs and multi-field tuples reduced to 0 or 1
/// live fields by `#[serde(skip)]`) still serializes with a payload -- an
/// empty tuple variant serializes as `[]`, an empty struct variant as `{}`,
/// and a declared-multi-field tuple stays a sequence even when skips reduce
/// it to 0 or 1 live fields.
fn variant_collapses_to_unit(variant: &Variant) -> bool {
    match &variant.fields {
        Fields::Unit => true,
        Fields::Unnamed(unnamed) => {
            unnamed.fields.len() == 1 && unnamed_live_field_count(unnamed) == 0
        }
        Fields::Named(_) => false,
    }
}

/// Whether a tuple variant contains a payload slot hidden from Specta but live
/// for serde in this phase (`#[specta(skip)]` or a hand-built `Field { ty:
/// None, .. }`). serde still transports that value on the wire, so the export
/// cannot safely describe even the remaining visible tuple slots. Genuinely
/// serde-skipped slots are not hidden because they are absent from the wire.
fn variant_payload_is_hidden(variant: &Variant, mode: PhaseRewrite) -> Result<bool, Error> {
    let Fields::Unnamed(unnamed) = &variant.fields else {
        return Ok(false);
    };
    for field in &unnamed.fields {
        if field.ty.is_none() && !should_skip_field_for_mode(field, mode)? {
            return Ok(true);
        }
    }

    Ok(false)
}

/// Whether any variant field is hidden from Specta but remains present on
/// serde's wire in this phase. Contextual internally tagged lowering must
/// reject these fields because their datatype is unavailable.
fn variant_has_hidden_wire_field(variant: &Variant, mode: PhaseRewrite) -> Result<bool, Error> {
    fn fields_have_hidden_wire_field<'a>(
        fields: impl IntoIterator<Item = &'a Field>,
        mode: PhaseRewrite,
    ) -> Result<bool, Error> {
        for field in fields {
            if field.ty.is_none() && !should_skip_field_for_mode(field, mode)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    match &variant.fields {
        Fields::Unit => Ok(false),
        Fields::Unnamed(unnamed) => fields_have_hidden_wire_field(&unnamed.fields, mode),
        Fields::Named(named) => {
            fields_have_hidden_wire_field(named.fields.iter().map(|(_, field)| field), mode)
        }
    }
}

/// Whether a collapsed newtype variant's sole field carries a *serde* skip
/// for the given phase, as opposed to being hidden by `#[specta(skip)]` (or a
/// hand-built `Field { ty: None, .. }`), which serde knows nothing about.
fn sole_field_is_serde_skipped(variant: &Variant, mode: PhaseRewrite) -> Result<bool, Error> {
    match &variant.fields {
        Fields::Unnamed(unnamed) => match unnamed.fields.as_slice() {
            [field] => should_skip_field_for_mode(field, mode),
            _ => Ok(false),
        },
        Fields::Unit | Fields::Named(_) => Ok(false),
    }
}

/// Whether a newtype variant's *live* sole payload was declared as
/// `Option<T>` (recorded as `specta:nullable`). Declared arity must be 1: a
/// multi-field tuple variant deserializes as a sequence, so serde's
/// `missing_field` `Option` special case never applies to it.
fn sole_live_field_is_nullable(variant: &Variant) -> bool {
    match &variant.fields {
        Fields::Unnamed(unnamed) => match unnamed.fields.as_slice() {
            [field] => field.ty.is_some() && field.attributes.contains_key("specta:nullable"),
            _ => false,
        },
        Fields::Unit | Fields::Named(_) => false,
    }
}

/// Whether a collapsed newtype variant's skipped sole field was declared as
/// `Option<T>` (recorded as `specta:nullable`; the attribute survives on the
/// `ty: None` placeholder produced by [`skipped_field_marker`]).
fn skipped_sole_field_is_nullable(variant: &Variant) -> bool {
    match &variant.fields {
        Fields::Unnamed(unnamed) => unnamed
            .fields
            .first()
            .is_some_and(|field| field.attributes.contains_key("specta:nullable")),
        Fields::Unit | Fields::Named(_) => false,
    }
}

/// A [`DataType`] that always renders as an empty array (`[]`), as opposed to
/// `DataType::Tuple(Tuple::new(vec![]))`, which renders as `null` because it
/// also represents Rust's unit type `()`.
fn empty_array_datatype() -> DataType {
    Struct::unnamed().build()
}

fn variant_payload_field(variant: &Variant) -> Option<Field> {
    match &variant.fields {
        Fields::Unit => Some(Field::new(DataType::Tuple(Tuple::new(vec![])))),
        Fields::Named(named) => Some(Field::new(named_struct(named.fields.clone()).into())),
        Fields::Unnamed(unnamed) => {
            let original_unnamed_len = unnamed.fields.len();

            let non_skipped = unnamed_live_fields(unnamed).collect::<Vec<_>>();

            match non_skipped.as_slice() {
                // A newtype (declared arity 1) whose sole field is skipped
                // collapses to serde's *unit* payload (`null`), unlike
                // zero-arg / multi-field all-skipped tuples which stay `[]`.
                [] if original_unnamed_len == 1 => {
                    Some(Field::new(DataType::Tuple(Tuple::new(vec![]))))
                }
                [] => Some(Field::new(empty_array_datatype())),
                [single] if original_unnamed_len == 1 => Some((*single).clone()),
                // A bare `Tuple` has no `Field`s, so it cannot carry the
                // `optional` flag a phase rewrite sets on a defaulted
                // trailing element. Keep an unnamed struct in that case so
                // exporters can render the trailing `?` — including the
                // skipped `ty: None` marker slots, so the declared arity
                // survives and a skip-reduced single live element still
                // renders as a sequence (`[number?]`) rather than
                // collapsing to a bare newtype.
                _ if non_skipped.iter().any(|field| field.optional) => {
                    let mut payload = Struct::unnamed().build_struct();
                    payload.fields = Fields::Unnamed(unnamed.clone());
                    payload
                        .attributes
                        .insert("specta_serde:preserved_arity_payload", true);
                    Some(Field::new(payload.into()))
                }
                _ => Some(Field::new(DataType::Tuple(Tuple::new(
                    non_skipped
                        .iter()
                        .filter_map(|field| field.ty.clone())
                        .collect(),
                )))),
            }
        }
    }
}

fn clone_variant_with_named_fields(
    original: &Variant,
    fields: Vec<(Cow<'static, str>, Field)>,
) -> Variant {
    let mut transformed = named_variant(fields);
    transformed.skip = original.skip;
    transformed.docs = original.docs.clone();
    transformed.deprecated = original.deprecated.clone();
    transformed.attributes = original.attributes.clone();
    transformed
}

fn clone_variant_with_unnamed_fields(original: &Variant, fields: Vec<Field>) -> Variant {
    let mut transformed = unnamed_variant(fields);
    transformed.skip = original.skip;
    transformed.docs = original.docs.clone();
    transformed.deprecated = original.deprecated.clone();
    transformed.attributes = original.attributes.clone();
    transformed
}

struct InternalTagPayloadCompatibility {
    is_effectively_empty: bool,
    replacement: Option<DataType>,
}

impl InternalTagPayloadCompatibility {
    fn empty() -> Self {
        Self {
            is_effectively_empty: true,
            replacement: None,
        }
    }

    fn merge_as_is() -> Self {
        Self {
            is_effectively_empty: false,
            replacement: None,
        }
    }
}

fn internal_tag_payload_compatibility(
    ty: &DataType,
    original_types: &Types,
    seen: &mut HashSet<Reference>,
    mode: PhaseRewrite,
) -> Result<Option<InternalTagPayloadCompatibility>, Error> {
    if let Some(converted) = conversion_datatype_for_mode(ty, mode)?
        && converted != *ty
    {
        let Some(mut compatibility) =
            internal_tag_payload_compatibility(&converted, original_types, seen, mode)?
        else {
            return Ok(None);
        };
        if !compatibility.is_effectively_empty && compatibility.replacement.is_none() {
            compatibility.replacement = Some(converted);
        }
        return Ok(Some(compatibility));
    }

    match ty {
        DataType::Map(_) | DataType::Generic(_) => {
            Ok(Some(InternalTagPayloadCompatibility::merge_as_is()))
        }
        DataType::Struct(strct) => {
            if SerdeContainerAttrs::from_attributes(&strct.attributes)?
                .is_some_and(|attrs| attrs.transparent)
            {
                let has_hidden_wire_data =
                    match &strct.fields {
                        Fields::Unit => Ok(false),
                        Fields::Unnamed(unnamed) => unnamed.fields.iter().try_fold(
                            false,
                            |hidden, field| -> Result<_, Error> {
                                Ok(hidden
                                    || (field.ty.is_none()
                                        && !should_skip_field_for_mode(field, mode)?))
                            },
                        ),
                        Fields::Named(named) => named.fields.iter().try_fold(
                            false,
                            |hidden, (_, field)| -> Result<_, Error> {
                                Ok(hidden
                                    || (field.ty.is_none()
                                        && !should_skip_field_for_mode(field, mode)?))
                            },
                        ),
                    }?;
                if has_hidden_wire_data {
                    return Ok(None);
                }

                let payload_fields = match &strct.fields {
                    Fields::Unit => return Ok(Some(InternalTagPayloadCompatibility::empty())),
                    Fields::Unnamed(unnamed) => unnamed
                        .fields
                        .iter()
                        .filter_map(|field| field.ty.as_ref())
                        .collect::<Vec<_>>(),
                    Fields::Named(named) => named
                        .fields
                        .iter()
                        .filter_map(|(_, field)| field.ty.as_ref())
                        .collect::<Vec<_>>(),
                };

                let [inner_ty] = payload_fields.as_slice() else {
                    if payload_fields.is_empty() {
                        return Ok(Some(InternalTagPayloadCompatibility::empty()));
                    }

                    return Ok(None);
                };

                return internal_tag_payload_compatibility(inner_ty, original_types, seen, mode);
            }

            match &strct.fields {
                Fields::Unit => Ok(Some(InternalTagPayloadCompatibility::empty())),
                Fields::Named(named) => {
                    let mut is_effectively_empty = true;
                    for (_, field) in &named.fields {
                        if field.ty.is_some() {
                            is_effectively_empty = false;
                        } else if !should_skip_field_for_mode(field, mode)? {
                            return Ok(None);
                        }
                    }
                    Ok(Some(InternalTagPayloadCompatibility {
                        is_effectively_empty,
                        replacement: None,
                    }))
                }
                // Serde's newtype structs delegate their payload back into
                // `TaggedSerializer`. Empty and multi-field tuple structs use
                // the unsupported tuple-struct path instead.
                Fields::Unnamed(unnamed) if unnamed.fields.len() == 1 => {
                    let Some(inner_ty) = unnamed.fields[0].ty.as_ref() else {
                        return if should_skip_field_for_mode(&unnamed.fields[0], mode)? {
                            Ok(Some(InternalTagPayloadCompatibility::empty()))
                        } else {
                            Ok(None)
                        };
                    };
                    internal_tag_payload_compatibility(inner_ty, original_types, seen, mode)
                }
                Fields::Unnamed(_) => Ok(None),
            }
        }
        DataType::Tuple(tuple) => Ok(tuple
            .elements
            .is_empty()
            .then(InternalTagPayloadCompatibility::empty)),
        DataType::Intersection(types) => {
            let mut is_effectively_empty = true;
            let mut replacements = Vec::with_capacity(types.len());
            let mut was_rewritten = false;

            for ty in types {
                let Some(part) =
                    internal_tag_payload_compatibility(ty, original_types, seen, mode)?
                else {
                    return Ok(None);
                };

                is_effectively_empty &= part.is_effectively_empty;
                was_rewritten |= part.replacement.is_some();
                replacements.push(part.replacement.unwrap_or_else(|| ty.clone()));
            }

            Ok(Some(InternalTagPayloadCompatibility {
                is_effectively_empty,
                replacement: was_rewritten.then_some(DataType::Intersection(replacements)),
            }))
        }
        DataType::Reference(Reference::Named(reference)) => {
            let referenced_ty = match &reference.inner {
                NamedReferenceType::Inline { dt, .. } => (**dt).clone(),
                NamedReferenceType::Reference { .. } | NamedReferenceType::Recursive(_) => {
                    let Some(ty) = original_types
                        .get(reference)
                        .and_then(|referenced| referenced.ty.as_ref())
                    else {
                        return Ok(None);
                    };
                    ty.clone()
                }
            };
            let mut referenced_ty = referenced_ty;
            substitute_generics(&mut referenced_ty, reference.generics());

            let key = Reference::Named(reference.clone());
            if !seen.insert(key.clone()) {
                return Ok(Some(InternalTagPayloadCompatibility::merge_as_is()));
            }

            let compatible =
                internal_tag_payload_compatibility(&referenced_ty, original_types, seen, mode)?;
            seen.remove(&key);
            Ok(compatible)
        }
        DataType::Enum(enm)
            if enm
                .attributes
                .contains_key("specta_serde:enum_repr_rewritten")
                && !matches!(
                    EnumRepr::from_attrs(&enm.attributes),
                    Ok(EnumRepr::Untagged)
                ) =>
        {
            Ok(Some(contextualize_rewritten_external_units(
                enm,
                original_types,
                seen,
                mode,
            )?))
        }
        DataType::Enum(enm) => match EnumRepr::from_attrs(&enm.attributes) {
            Ok(EnumRepr::Untagged) => {
                let mut is_effectively_empty = true;
                let mut rewritten = enm.clone();
                filter_enum_variants_for_phase(&mut rewritten, mode)?;
                if rewritten.variants.is_empty() {
                    return Ok(Some(InternalTagPayloadCompatibility {
                        is_effectively_empty: false,
                        replacement: Some(DataType::Enum(rewritten)),
                    }));
                }
                let mut changed = rewritten.variants.len() != enm.variants.len();
                let container_attrs = SerdeContainerAttrs::from_attributes(&enm.attributes)?;
                for (variant_name, rewritten_variant) in &mut rewritten.variants {
                    let original_fields = rewritten_variant.fields.clone();
                    let rename_rule = enum_variant_field_rename_rule(
                        &container_attrs,
                        rewritten_variant,
                        mode,
                        variant_name,
                    )?;
                    let conditional_omission_applies = !matches!(
                        &rewritten_variant.fields,
                        Fields::Unnamed(unnamed) if unnamed.fields.len() == 1
                    );
                    rewrite_fields_for_phase(
                        &mut rewritten_variant.fields,
                        mode,
                        original_types,
                        &HashMap::new(),
                        rename_rule,
                        false,
                        true,
                        conditional_omission_applies,
                    )?;

                    let lowered = if matches!(
                        &rewritten_variant.fields,
                        Fields::Named(fields) if fields.fields.iter().any(|(_, field)| field_is_flattened(field))
                    ) {
                        let mut payload = Struct::unit();
                        std::mem::swap(&mut payload.fields, &mut rewritten_variant.fields);
                        lower_flattened_struct(&mut payload, mode, original_types, &HashMap::new())?
                    } else {
                        lower_field_aliases_for_phase(&mut rewritten_variant.fields, mode, true)?
                    };
                    if let Some(payload) = lowered {
                        rewritten_variant.fields = clone_variant_with_unnamed_fields(
                            rewritten_variant,
                            vec![Field::new(payload)],
                        )
                        .fields;
                    }
                    changed |= rewritten_variant.fields != original_fields;

                    let variant = rewritten_variant.clone();
                    let Some(variant_payload) = internal_tag_variant_payload_compatibility(
                        &variant,
                        original_types,
                        seen,
                        mode,
                    )?
                    else {
                        return Ok(None);
                    };

                    is_effectively_empty &= variant_payload.is_effectively_empty;
                    let replacement = variant_payload.replacement.or_else(|| {
                        variant_payload
                            .is_effectively_empty
                            .then(|| Struct::named().build())
                    });
                    if let Some(replacement) = replacement {
                        *rewritten_variant = clone_variant_with_unnamed_fields(
                            rewritten_variant,
                            vec![Field::new(replacement)],
                        );
                        changed = true;
                    }
                }

                Ok(Some(InternalTagPayloadCompatibility {
                    is_effectively_empty,
                    replacement: changed.then_some(DataType::Enum(rewritten)),
                }))
            }
            Ok(EnumRepr::External) => {
                if !external_enum_requires_contextual_rewrite(enm, mode)? {
                    return Ok(Some(InternalTagPayloadCompatibility::merge_as_is()));
                }
                Ok(Some(InternalTagPayloadCompatibility {
                    is_effectively_empty: false,
                    replacement: Some(external_enum_tagged_payload_datatype(
                        enm,
                        original_types,
                        mode,
                        true,
                    )?),
                }))
            }
            Ok(EnumRepr::Internal { .. } | EnumRepr::Adjacent { .. }) => {
                Ok(Some(InternalTagPayloadCompatibility::merge_as_is()))
            }
            Err(_) => Ok(None),
        },
        DataType::Primitive(_)
        | DataType::List(_)
        | DataType::Nullable(_)
        | DataType::Reference(Reference::Opaque(_)) => Ok(None),
    }
}

pub(crate) fn internal_tag_payload_requires_contextual_rewrite_for_mode(
    ty: &DataType,
    types: &Types,
    mode: PhaseRewrite,
) -> Result<bool, Error> {
    enum TransparentPayload<'a> {
        NotTransparent,
        Payload(&'a DataType),
        Contextual,
    }

    fn transparent_payload(
        strct: &Struct,
        mode: PhaseRewrite,
    ) -> Result<TransparentPayload<'_>, Error> {
        if !SerdeContainerAttrs::from_attributes(&strct.attributes)?
            .is_some_and(|attrs| attrs.transparent)
        {
            return Ok(TransparentPayload::NotTransparent);
        }

        let fields = match &strct.fields {
            Fields::Unit => Vec::new(),
            Fields::Unnamed(unnamed) => unnamed.fields.iter().collect::<Vec<_>>(),
            Fields::Named(named) => named
                .fields
                .iter()
                .map(|(_, field)| field)
                .collect::<Vec<_>>(),
        };
        let mut live = Vec::new();
        for field in fields {
            if should_skip_field_for_mode(field, mode)? {
                continue;
            }
            let Some(ty) = &field.ty else {
                return Ok(TransparentPayload::Contextual);
            };
            live.push(ty);
        }

        Ok(match live.as_slice() {
            [ty] => TransparentPayload::Payload(ty),
            _ => TransparentPayload::Contextual,
        })
    }

    fn empty_payload_uses_unit_encoding(
        ty: &DataType,
        types: &Types,
        seen: &mut HashSet<Reference>,
        mode: PhaseRewrite,
    ) -> Result<bool, Error> {
        if let Some(converted) = conversion_datatype_for_mode(ty, mode)?
            && converted != *ty
        {
            return empty_payload_uses_unit_encoding(&converted, types, seen, mode);
        }

        match ty {
            DataType::Struct(strct) => match transparent_payload(strct, mode)? {
                TransparentPayload::Payload(ty) => {
                    empty_payload_uses_unit_encoding(ty, types, seen, mode)
                }
                TransparentPayload::Contextual => Ok(true),
                TransparentPayload::NotTransparent => match &strct.fields {
                    Fields::Unit => Ok(true),
                    Fields::Named(_) => Ok(false),
                    Fields::Unnamed(unnamed) if unnamed.fields.len() == 1 => {
                        unnamed.fields[0].ty.as_ref().map_or(Ok(true), |ty| {
                            empty_payload_uses_unit_encoding(ty, types, seen, mode)
                        })
                    }
                    Fields::Unnamed(_) => Ok(true),
                },
            },
            DataType::Tuple(tuple) => Ok(tuple.elements.is_empty()),
            DataType::Reference(Reference::Named(reference)) => {
                let key = Reference::Named(reference.clone());
                if !seen.insert(key.clone()) {
                    return Ok(false);
                }
                let referenced_ty = match &reference.inner {
                    NamedReferenceType::Inline { dt, .. } => Some((**dt).clone()),
                    NamedReferenceType::Reference { .. } | NamedReferenceType::Recursive(_) => {
                        types
                            .get(reference)
                            .and_then(|ndt| ndt.ty.as_ref())
                            .cloned()
                    }
                };
                let result = match referenced_ty {
                    Some(mut ty) => {
                        substitute_generics(&mut ty, reference.generics());
                        empty_payload_uses_unit_encoding(&ty, types, seen, mode)
                    }
                    None => Ok(true),
                };
                seen.remove(&key);
                result
            }
            DataType::Enum(enm)
                if matches!(EnumRepr::from_attrs(&enm.attributes)?, EnumRepr::Untagged) =>
            {
                for (_, variant) in &enm.variants {
                    match &variant.fields {
                        Fields::Unit => return Ok(true),
                        Fields::Named(_) => {}
                        Fields::Unnamed(_) => {
                            let Some(payload) =
                                variant_payload_field(variant).and_then(|field| field.ty)
                            else {
                                return Ok(true);
                            };
                            if empty_payload_uses_unit_encoding(&payload, types, seen, mode)? {
                                return Ok(true);
                            }
                        }
                    }
                }
                Ok(false)
            }
            DataType::Intersection(parts) => {
                for part in parts {
                    if empty_payload_uses_unit_encoding(part, types, seen, mode)? {
                        return Ok(true);
                    }
                }
                Ok(false)
            }
            DataType::Map(_) => Ok(false),
            DataType::Enum(_)
            | DataType::Primitive(_)
            | DataType::List(_)
            | DataType::Nullable(_)
            | DataType::Generic(_)
            | DataType::Reference(Reference::Opaque(_)) => Ok(true),
        }
    }

    fn inner(
        ty: &DataType,
        types: &Types,
        seen: &mut HashSet<Reference>,
        mode: PhaseRewrite,
    ) -> Result<bool, Error> {
        if let Some(converted) = conversion_datatype_for_mode(ty, mode)?
            && converted != *ty
        {
            return inner(&converted, types, seen, mode);
        }

        match ty {
            DataType::Struct(strct) => match transparent_payload(strct, mode)? {
                TransparentPayload::Payload(ty) => inner(ty, types, seen, mode),
                TransparentPayload::Contextual => Ok(true),
                TransparentPayload::NotTransparent => match &strct.fields {
                    Fields::Unnamed(unnamed) if unnamed.fields.len() == 1 => {
                        let field = &unnamed.fields[0];
                        match &field.ty {
                            Some(ty) => inner(ty, types, seen, mode),
                            None => Ok(!should_skip_field_for_mode(field, mode)?),
                        }
                    }
                    Fields::Unit => Ok(true),
                    Fields::Named(_) | Fields::Unnamed(_) => Ok(false),
                },
            },
            DataType::Reference(Reference::Named(reference)) => {
                let key = Reference::Named(reference.clone());
                if !seen.insert(key.clone()) {
                    return Ok(false);
                }

                let referenced_ty = match &reference.inner {
                    NamedReferenceType::Inline { dt, .. } => Some((**dt).clone()),
                    NamedReferenceType::Reference { .. } | NamedReferenceType::Recursive(_) => {
                        types
                            .get(reference)
                            .and_then(|ndt| ndt.ty.as_ref())
                            .cloned()
                    }
                };
                let result = match referenced_ty {
                    Some(mut ty) => {
                        substitute_generics(&mut ty, reference.generics());
                        inner(&ty, types, seen, mode)
                    }
                    None => Ok(false),
                };
                seen.remove(&key);
                result
            }
            DataType::Enum(enm)
                if matches!(EnumRepr::from_attrs(&enm.attributes)?, EnumRepr::Untagged) =>
            {
                for (_, variant) in &enm.variants {
                    if variant.skip {
                        continue;
                    }
                    let attrs = SerdeVariantAttrs::from_attributes(&variant.attributes)?;
                    if attrs
                        .as_ref()
                        .is_some_and(|attrs| variant_is_skipped_for_mode(attrs, mode))
                    {
                        continue;
                    }

                    let Some(payload) = internal_tag_variant_payload_compatibility(
                        variant,
                        types,
                        &mut HashSet::new(),
                        mode,
                    )?
                    else {
                        return Ok(true);
                    };
                    if payload.replacement.is_some() {
                        return Ok(true);
                    }
                    if !payload.is_effectively_empty {
                        continue;
                    }

                    match &variant.fields {
                        Fields::Unit => return Ok(true),
                        Fields::Named(_) => {}
                        Fields::Unnamed(unnamed) => {
                            let [field] = unnamed.fields.as_slice() else {
                                return Ok(true);
                            };
                            if should_skip_field_for_mode(field, mode)? {
                                return Ok(true);
                            }
                            let Some(ty) = &field.ty else {
                                return Ok(true);
                            };
                            if empty_payload_uses_unit_encoding(
                                ty,
                                types,
                                &mut HashSet::new(),
                                mode,
                            )? {
                                return Ok(true);
                            }
                        }
                    }
                }
                Ok(false)
            }
            DataType::Enum(enm)
                if matches!(EnumRepr::from_attrs(&enm.attributes)?, EnumRepr::External) =>
            {
                for (_, variant) in &enm.variants {
                    if variant.skip {
                        continue;
                    }
                    let attrs = SerdeVariantAttrs::from_attributes(&variant.attributes)?;
                    if attrs
                        .as_ref()
                        .is_some_and(|attrs| variant_is_skipped_for_mode(attrs, mode))
                    {
                        continue;
                    }
                    if variant_has_hidden_wire_field(variant, mode)? {
                        return Ok(true);
                    }
                    if attrs.as_ref().is_some_and(|attrs| attrs.other) {
                        return Ok(true);
                    }
                    if attrs.as_ref().is_some_and(|attrs| attrs.untagged) {
                        let compatibility = internal_tag_variant_payload_compatibility(
                            variant,
                            types,
                            &mut HashSet::new(),
                            mode,
                        )?;
                        let requires_rewrite = match compatibility {
                            None => true,
                            Some(payload) if payload.replacement.is_some() => true,
                            Some(payload) if payload.is_effectively_empty => {
                                match &variant.fields {
                                    Fields::Unit => true,
                                    Fields::Named(_) => false,
                                    Fields::Unnamed(unnamed) => {
                                        let [field] = unnamed.fields.as_slice() else {
                                            return Ok(true);
                                        };
                                        if should_skip_field_for_mode(field, mode)? {
                                            return Ok(true);
                                        }
                                        let Some(ty) = &field.ty else {
                                            return Ok(true);
                                        };
                                        empty_payload_uses_unit_encoding(
                                            ty,
                                            types,
                                            &mut HashSet::new(),
                                            mode,
                                        )?
                                    }
                                }
                            }
                            Some(_) => false,
                        };
                        if requires_rewrite {
                            return Ok(true);
                        }
                        continue;
                    }

                    match &variant.fields {
                        Fields::Unit => return Ok(true),
                        Fields::Unnamed(unnamed) => {
                            if let [field] = unnamed.fields.as_slice()
                                && (field.ty.is_none() || should_skip_field_for_mode(field, mode)?)
                            {
                                return Ok(true);
                            }
                        }
                        Fields::Named(_) => {}
                    }
                }
                Ok(false)
            }
            DataType::Intersection(parts) => {
                for part in parts {
                    if inner(part, types, seen, mode)? {
                        return Ok(true);
                    }
                }
                Ok(false)
            }
            DataType::Tuple(tuple) => Ok(tuple.elements.is_empty()),
            DataType::Enum(_)
            | DataType::Map(_)
            | DataType::List(_)
            | DataType::Nullable(_)
            | DataType::Primitive(_)
            | DataType::Generic(_)
            | DataType::Reference(Reference::Opaque(_)) => Ok(false),
        }
    }

    inner(ty, types, &mut HashSet::new(), mode)
}

fn contextualize_rewritten_external_units(
    enm: &Enum,
    original_types: &Types,
    seen: &mut HashSet<Reference>,
    mode: PhaseRewrite,
) -> Result<InternalTagPayloadCompatibility, Error> {
    let mut rewritten = enm.clone();
    let mut changed = false;

    for (name, variant) in &mut rewritten.variants {
        if variant
            .attributes
            .contains_key("specta_serde:hidden_external_payload")
        {
            return Err(Error::invalid_internally_tagged_variant(
                name.clone(),
                ProjectionIssue::HiddenInternalPayload,
            ));
        }
        let Fields::Unnamed(fields) = &variant.fields else {
            continue;
        };
        let [field] = fields.fields.as_slice() else {
            continue;
        };
        let Some(ty) = field.ty.as_ref() else {
            continue;
        };
        if matches!(ty, DataType::Primitive(Primitive::str)) {
            return Err(Error::invalid_internally_tagged_variant(
                name.clone(),
                ProjectionIssue::ExternalFallback,
            ));
        }
        if matches!(ty, DataType::Tuple(tuple) if tuple.elements.is_empty()) {
            *variant = clone_variant_with_unnamed_fields(
                variant,
                vec![Field::new(Struct::named().build())],
            );
            variant.attributes = Default::default();
            changed = true;
            continue;
        }
        if !is_generated_string_literal_datatype(ty) {
            let Some(compatibility) =
                internal_tag_payload_compatibility(ty, original_types, seen, mode)?
            else {
                return Err(Error::invalid_internally_tagged_variant(
                    name.clone(),
                    ProjectionIssue::InlineUntaggedPayload,
                ));
            };
            if compatibility.is_effectively_empty {
                *variant = clone_variant_with_unnamed_fields(
                    variant,
                    vec![Field::new(Struct::named().build())],
                );
                changed = true;
            } else if let Some(replacement) = compatibility.replacement {
                *variant =
                    clone_variant_with_unnamed_fields(variant, vec![Field::new(replacement)]);
                changed = true;
            }
            continue;
        }

        *variant = clone_variant_with_named_fields(
            variant,
            vec![(
                name.clone(),
                Field::new(DataType::Tuple(Tuple::new(vec![]))),
            )],
        );
        variant.attributes = Default::default();
        changed = true;
    }

    if changed {
        Ok(InternalTagPayloadCompatibility {
            is_effectively_empty: false,
            replacement: Some(DataType::Enum(rewritten)),
        })
    } else {
        Ok(InternalTagPayloadCompatibility::merge_as_is())
    }
}

fn external_enum_requires_contextual_rewrite(
    enm: &Enum,
    mode: PhaseRewrite,
) -> Result<bool, Error> {
    for (_, variant) in &enm.variants {
        if variant.skip {
            continue;
        }
        let attrs = SerdeVariantAttrs::from_attributes(&variant.attributes)?;
        if attrs
            .as_ref()
            .is_some_and(|attrs| variant_is_skipped_for_mode(attrs, mode))
        {
            continue;
        }
        if attrs
            .as_ref()
            .is_some_and(|attrs| attrs.other || attrs.untagged)
        {
            return Ok(true);
        }
        if variant_has_hidden_wire_field(variant, mode)? {
            return Ok(true);
        }

        match &variant.fields {
            Fields::Unit => return Ok(true),
            Fields::Unnamed(unnamed) => {
                if let [field] = unnamed.fields.as_slice()
                    && (field.ty.is_none() || should_skip_field_for_mode(field, mode)?)
                {
                    return Ok(true);
                }
            }
            Fields::Named(_) => {}
        }
    }

    Ok(false)
}

// An externally tagged enum normally renders a unit variant as a string, but
// serde's `TaggedSerializer` always writes the inner discriminant as a map
// entry. Build the contextual representation used only where the enum is
// merged into an outer object (an internally tagged newtype payload or a
// flattened field).
//
// `widen_other` decides how a `#[serde(other)]` variant is treated. Inside an
// internal tag an unknown key is accepted, so a concrete variant key cannot
// describe it. Under `#[serde(flatten)]` serde rejects unknown variant keys
// even with `other` ("no variant ... found in flattened data"), so the
// concrete key is exact.
fn external_enum_tagged_payload_datatype(
    enm: &Enum,
    original_types: &Types,
    mode: PhaseRewrite,
    widen_other: bool,
) -> Result<DataType, Error> {
    let container_attrs = SerdeContainerAttrs::from_attributes(&enm.attributes)?;
    let mut transformed = Enum::default();

    for (variant_name, original_variant) in &enm.variants {
        let mut variant = original_variant.clone();
        if variant.skip {
            continue;
        }

        let variant_attrs = SerdeVariantAttrs::from_attributes(&variant.attributes)?;
        if variant_attrs
            .as_ref()
            .is_some_and(|attrs| variant_is_skipped_for_mode(attrs, mode))
        {
            continue;
        }

        let rename_rule =
            enum_variant_field_rename_rule(&container_attrs, &variant, mode, variant_name)?;
        let conditional_omission_applies = !matches!(
            &variant.fields,
            Fields::Unnamed(unnamed) if unnamed.fields.len() == 1
        );
        rewrite_fields_for_phase(
            &mut variant.fields,
            mode,
            original_types,
            &HashMap::new(),
            rename_rule,
            false,
            true,
            conditional_omission_applies,
        )?;

        let lowered = if matches!(
            &variant.fields,
            Fields::Named(fields) if fields.fields.iter().any(|(_, field)| field_is_flattened(field))
        ) {
            let mut payload = Struct::unit();
            std::mem::swap(&mut payload.fields, &mut variant.fields);
            lower_flattened_struct(&mut payload, mode, original_types, &HashMap::new())?
        } else {
            lower_field_aliases_for_phase(&mut variant.fields, mode, true)?
        };
        if let Some(payload) = lowered {
            variant.fields =
                clone_variant_with_unnamed_fields(&variant, vec![Field::new(payload)]).fields;
        }

        if variant_has_hidden_wire_field(&variant, mode)? {
            return Err(Error::invalid_internally_tagged_variant(
                variant_name.clone(),
                ProjectionIssue::HiddenInternalPayload,
            ));
        }

        if variant_attrs.as_ref().is_some_and(|attrs| attrs.untagged) {
            let payload = match &variant.fields {
                Fields::Unit => Struct::named().build(),
                _ => {
                    let payload = variant_payload_field(&variant)
                        .ok_or_else(|| {
                            Error::invalid_external_tagged_variant(variant_name.clone())
                        })?
                        .ty
                        .expect("variant payload fields always have a datatype");
                    let Some(compatibility) = internal_tag_payload_compatibility(
                        &payload,
                        original_types,
                        &mut HashSet::new(),
                        mode,
                    )?
                    else {
                        return Err(Error::invalid_internally_tagged_variant(
                            variant_name.clone(),
                            ProjectionIssue::UntaggedPayload,
                        ));
                    };

                    if compatibility.is_effectively_empty {
                        Struct::named().build()
                    } else {
                        compatibility.replacement.unwrap_or(payload)
                    }
                }
            };
            let mut transformed_variant =
                clone_variant_with_unnamed_fields(&variant, vec![Field::new(payload)]);
            transformed_variant.attributes = Default::default();
            transformed
                .variants
                .push((variant_name.clone(), transformed_variant));
            continue;
        }

        let serialized_name =
            serialized_variant_name(variant_name, &variant, &container_attrs, mode)?;
        let aliases = variant_attrs
            .as_ref()
            .filter(|_| matches!(mode, PhaseRewrite::Unified | PhaseRewrite::Deserialize))
            .map(|attrs| attrs.aliases.as_slice())
            .unwrap_or(&[]);

        for name in std::iter::once(serialized_name).chain(aliases.iter().cloned()) {
            let widen_tag = widen_other
                && matches!(mode, PhaseRewrite::Unified | PhaseRewrite::Deserialize)
                && variant_attrs.as_ref().is_some_and(|attrs| attrs.other);
            if widen_tag {
                return Err(Error::invalid_internally_tagged_variant(
                    name,
                    ProjectionIssue::ExternalFallback,
                ));
            }

            let payload = match &variant.fields {
                Fields::Unit => Field::new(DataType::Tuple(Tuple::new(vec![]))),
                _ => variant_payload_field(&variant)
                    .ok_or_else(|| Error::invalid_external_tagged_variant(name.clone()))?,
            };
            let mut transformed_variant = clone_variant_with_named_fields(
                &variant,
                vec![(Cow::Owned(name.clone()), payload)],
            );
            transformed_variant.attributes = Default::default();
            transformed_variant
                .attributes
                .insert("specta:strict_object", true);
            transformed
                .variants
                .push((Cow::Owned(name), transformed_variant));
        }
    }

    transformed
        .attributes
        .insert("specta_serde:enum_repr_rewritten", true);
    Ok(DataType::Enum(transformed))
}

fn substitute_generics(ty: &mut DataType, generics: &[(specta::datatype::Generic, DataType)]) {
    // A generic parameter can appear only in the conversion target. The structural walk cannot discover a datatype inside an opaque attribute.
    ty.substitute_generics_with(generics, |attributes| {
        substitute_container_attribute_generics(attributes, generics);
    });
}

fn substitute_container_attribute_generics(
    attributes: &mut specta::datatype::Attributes,
    generics: &[(specta::datatype::Generic, DataType)],
) {
    for key in [
        "serde:container:into_resolved",
        "serde:container:from_resolved",
        "serde:container:try_from_resolved",
    ] {
        let Some(mut ty) = attributes.get_as::<DataType>(key).cloned() else {
            continue;
        };
        substitute_generics(&mut ty, generics);
        attributes.insert(key, ty);
    }
}

fn internal_tag_variant_payload_compatibility(
    variant: &Variant,
    original_types: &Types,
    seen: &mut HashSet<Reference>,
    mode: PhaseRewrite,
) -> Result<Option<InternalTagPayloadCompatibility>, Error> {
    match &variant.fields {
        Fields::Unit => Ok(Some(InternalTagPayloadCompatibility::empty())),
        Fields::Named(named) => Ok(Some(InternalTagPayloadCompatibility {
            is_effectively_empty: named
                .fields
                .iter()
                .all(|(_, field)| field.ty.as_ref().is_none()),
            replacement: None,
        })),
        Fields::Unnamed(unnamed) => {
            if unnamed.fields.len() != 1 {
                return Ok(None);
            }

            let field = &unnamed.fields[0];
            if should_skip_field_for_mode(field, mode)? {
                return Ok(Some(InternalTagPayloadCompatibility::empty()));
            }
            field.ty.as_ref().map_or(Ok(None), |ty| {
                internal_tag_payload_compatibility(ty, original_types, seen, mode)
            })
        }
    }
}

fn has_local_phase_difference(dt: &DataType) -> Result<bool, Error> {
    match dt {
        // `#[serde(default)]` on a struct container widens every field
        // to optional on deserialize while serialize still always emits
        // them, so it forces a phase split just like a field-level default.
        // serde only supports this attribute on structs (not enums), so it
        // is checked here rather than inside `container_has_local_difference`,
        // which is shared with `DataType::Enum` below. Like a field-level
        // default, it only matters for fields that appear on the deserialize
        // wire: with no such field (an empty struct, or one whose fields are
        // all `#[serde(skip)]`-ped cache/state) both phases render the same
        // shape, and splitting would only add a redundant identical type pair
        // (and force every dependent to split too).
        DataType::Struct(s) => Ok(container_has_local_difference(&s.attributes)?
            || (struct_has_deserialize_wire_field(&s.fields)?
                && SerdeContainerAttrs::from_attributes(&s.attributes)?
                    .is_some_and(|attrs| attrs.default))
            || fields_have_local_difference(&s.fields)?),
        DataType::Enum(e) => {
            let adjacent = matches!(
                EnumRepr::from_attrs(&e.attributes)?,
                EnumRepr::Adjacent { .. }
            );

            Ok(container_has_local_difference(&e.attributes)?
                || e.variants
                    .iter()
                    .try_fold(false, |has_difference, (_, variant)| {
                        if has_difference {
                            return Ok(true);
                        }

                        // A variant removed from both phases renders in neither
                        // half, so none of its own or its payload's attrs can
                        // constitute a phase difference.
                        if variant_is_dead_in_both_phases(variant)? {
                            return Ok(false);
                        }

                        Ok(variant_has_local_difference(variant)?
                            || fields_have_local_difference(&variant.fields)?
                            || (adjacent && adjacent_content_is_phase_asymmetric(variant)?))
                    })?)
        }
        DataType::Tuple(tuple) => tuple.elements.iter().try_fold(false, |has_difference, ty| {
            if has_difference {
                return Ok(true);
            }

            has_local_phase_difference(ty)
        }),
        DataType::List(list) => Ok(list.unique || has_local_phase_difference(&list.ty)?),
        DataType::Map(map) => Ok(has_local_phase_difference(map.key_ty())?
            || has_local_phase_difference(map.value_ty())?),
        DataType::Intersection(types_) => types_.iter().try_fold(false, |has_difference, ty| {
            if has_difference {
                return Ok(true);
            }

            has_local_phase_difference(ty)
        }),
        DataType::Nullable(inner) => has_local_phase_difference(inner),
        DataType::Reference(Reference::Opaque(reference)) => {
            Ok(reference.downcast_ref::<PhasedTy>().is_some())
        }
        DataType::Reference(Reference::Named(reference)) => {
            // The dependency graph propagates differences in a named declaration. An inline body or a concrete argument belongs to this use site and can differ even when the declaration is shared, as in `Wrapper<BTreeSet<String>>`.
            if let NamedReferenceType::Inline { dt, .. } = &reference.inner {
                return has_local_phase_difference(dt);
            }
            for (_, argument) in reference.generics() {
                if has_local_phase_difference(argument)? {
                    return Ok(true);
                }
            }
            Ok(false)
        }
        DataType::Primitive(_) | DataType::Generic(_) => Ok(false),
    }
}

/// Whether at least one field survives into the exported deserialize shape —
/// the only fields a container `#[serde(default)]` can widen (a
/// `skip_deserializing` field's default is applied invisibly, off the wire,
/// a `#[specta(skip)]` field (`ty: None`) is hidden from the export, and
/// serde never applies defaults to `flatten` fields: their keys stay
/// required on deserialize).
///
/// For tuple structs, serde fills every missing trailing element from the
/// container's `Default` instance (a shorter array — even `[]` — is
/// accepted), so any live element counts. A newtype keeps its bare-value
/// representation, which has nothing to omit.
fn struct_has_deserialize_wire_field(fields: &Fields) -> Result<bool, Error> {
    match fields {
        Fields::Unit => Ok(false),
        Fields::Named(named) => {
            for (_, field) in &named.fields {
                if field.ty.is_some()
                    && !SerdeFieldAttrs::from_attributes(&field.attributes)?
                        .is_some_and(|attrs| attrs.skip_deserializing || attrs.flatten)
                {
                    return Ok(true);
                }
            }

            Ok(false)
        }
        Fields::Unnamed(unnamed) => {
            if unnamed.fields.len() == 1 {
                return Ok(false);
            }

            for field in &unnamed.fields {
                if field.ty.is_some()
                    && !SerdeFieldAttrs::from_attributes(&field.attributes)?
                        .is_some_and(|attrs| attrs.skip_deserializing)
                {
                    return Ok(true);
                }
            }

            Ok(false)
        }
    }
}

fn container_has_local_difference(attrs: &specta::datatype::Attributes) -> Result<bool, Error> {
    let Some(conversions) = SerdeContainerAttrs::from_attributes(attrs)? else {
        return Ok(false);
    };

    Ok(conversions.resolved_into.as_ref()
        != conversions
            .resolved_from
            .as_ref()
            .or(conversions.resolved_try_from.as_ref())
        || conversions.rename_serialize != conversions.rename_deserialize
        || conversions.rename_all_serialize != conversions.rename_all_deserialize
        || conversions.rename_all_fields_serialize != conversions.rename_all_fields_deserialize
        || conversions.variant_identifier
        || conversions.field_identifier)
}

fn fields_have_local_difference(fields: &Fields) -> Result<bool, Error> {
    match fields {
        Fields::Unit => Ok(false),
        Fields::Unnamed(unnamed) => {
            // A single unnamed field is a newtype: serde represents it as
            // the bare inner value, leaving no container position to omit,
            // so `#[serde(default)]` on it is inert on the wire.
            let newtype = unnamed.fields.len() == 1;
            let trailing_default_from = unnamed_trailing_default_run(unnamed)?;

            unnamed
                .fields
                .iter()
                .enumerate()
                .try_fold(false, |has_difference, (idx, field)| {
                    if has_difference {
                        return Ok(true);
                    }

                    single_field_has_local_difference(field, newtype || idx < trailing_default_from)
                })
        }
        Fields::Named(named) => {
            named
                .fields
                .iter()
                .try_fold(false, |has_difference, (_, field)| {
                    if has_difference {
                        return Ok(true);
                    }

                    single_field_has_local_difference(field, false)
                })
        }
    }
}

/// An adjacently tagged newtype variant whose sole field is skipped in *both*
/// phases collapses asymmetrically: serde's serializer omits the `content` key
/// entirely (like a unit variant), while its deserializer still requires
/// `content: null`. Such enums must split under [`PhasesFormat`] even though
/// the skip attribute itself is symmetric.
fn adjacent_content_is_phase_asymmetric(variant: &Variant) -> Result<bool, Error> {
    if variant.skip {
        return Ok(false);
    }

    // `#[serde(untagged)]` variants bypass the tag/content representation
    // entirely, so there is no `content` key to be asymmetric about.
    if let Some(attrs) = SerdeVariantAttrs::from_attributes(&variant.attributes)?
        && (attrs.untagged
            || (variant_is_skipped_for_mode(&attrs, PhaseRewrite::Serialize)
                && variant_is_skipped_for_mode(&attrs, PhaseRewrite::Deserialize)))
    {
        return Ok(false);
    }

    let Fields::Unnamed(unnamed) = &variant.fields else {
        return Ok(false);
    };
    let [field] = unnamed.fields.as_slice() else {
        return Ok(false);
    };

    // A skipped `Option` sole field is *not* asymmetric: serde's
    // `missing_field` helper deserializes a missing `content` key as `None`,
    // so the unified `content?: null` shape is exact for both phases and no
    // split is needed. `Option`-ness is read only from the marker the derive
    // records from the real field syntax; see `specta:nullable`.
    if field.attributes.contains_key("specta:nullable") {
        return Ok(false);
    }

    // Only symmetric *serde* skips exhibit the ser/de content asymmetry. A
    // field hidden by `#[specta(skip)]` alone (or a hand-built
    // `Field { ty: None, .. }`) is invisible to serde -- the wire carries the
    // payload symmetrically -- so `ty` absence is deliberately not evidence.
    Ok(should_skip_field_for_mode(field, PhaseRewrite::Serialize)?
        && should_skip_field_for_mode(field, PhaseRewrite::Deserialize)?)
}

fn single_field_has_local_difference(field: &Field, default_is_inert: bool) -> Result<bool, Error> {
    // A field removed from both phases renders in neither half, so no attr
    // on it — nor anything inside its (inline) datatype — can constitute a
    // phase difference.
    if field_is_dead_in_both_phases(field)? {
        return Ok(false);
    }

    Ok(field_has_local_difference(field, default_is_inert)?
        || field
            .ty
            .as_ref()
            .map_or(Ok(false), has_local_phase_difference)?)
}

/// A field absent from BOTH exported phases: `#[specta(skip)]` (and bare
/// `#[serde(skip)]`, which the specta macro special-cases the same way)
/// erase `ty`, and the explicit `skip_serializing, skip_deserializing` pair
/// is removed from each rewrite. Such a field renders nowhere, so it can
/// neither contribute a phase difference nor tie its container to a
/// dependency's split. A one-sided skip keeps the field in one phase and
/// stays direction-relevant.
/// The declared index from which every remaining live unnamed field carries
/// `#[serde(default)]`. Sequence elements can only be omitted from the END,
/// so only defaults in this trailing run are observable on the deserialize
/// wire. serde_derive enforces the suffix rule at compile time ("field must
/// have #[serde(default)] because previous field N has #[serde(default)]");
/// this gates hand-built datatypes the same way, mirroring the renderer's
/// trailing-only optional handling.
fn unnamed_trailing_default_run(unnamed: &UnnamedFields) -> Result<usize, Error> {
    let mut run_start = 0;
    for (idx, field) in unnamed.fields.iter().enumerate() {
        // Dead fields never reach the wire, so they neither extend nor
        // break the trailing run.
        if field_is_dead_in_both_phases(field)? {
            continue;
        }

        if !SerdeFieldAttrs::from_attributes(&field.attributes)?.is_some_and(|attrs| attrs.default)
        {
            run_start = idx + 1;
        }
    }

    Ok(run_start)
}

fn field_is_dead_in_both_phases(field: &Field) -> Result<bool, Error> {
    if field
        .attributes
        .contains_key("specta:serde_newtype_skip_ignored")
    {
        return Ok(false);
    }
    if field.ty.is_none() {
        return Ok(true);
    }

    Ok(SerdeFieldAttrs::from_attributes(&field.attributes)?
        .is_some_and(|attrs| attrs.skip_serializing && attrs.skip_deserializing))
}

/// The variant counterpart of [`field_is_dead_in_both_phases`]:
/// [`filter_enum_variants_for_phase`] drops such a variant from both
/// generated halves — either via the specta-level [`Variant::skip`] flag
/// (dropped unconditionally) or the serde skip-flag pair.
fn variant_is_dead_in_both_phases(variant: &Variant) -> Result<bool, Error> {
    Ok(variant.skip
        || SerdeVariantAttrs::from_attributes(&variant.attributes)?
            .is_some_and(|attrs| attrs.skip_serializing && attrs.skip_deserializing))
}

fn field_has_local_difference(field: &Field, default_is_inert: bool) -> Result<bool, Error> {
    let ignored_skip = field
        .attributes
        .contains_key("specta:serde_newtype_skip_ignored");
    let attrs = SerdeFieldAttrs::from_attributes(&field.attributes)?;
    let declared_option_is_deserialize_optional = field.ty.is_some()
        && field.attributes.contains_key("specta:nullable")
        && !attrs
            .as_ref()
            .is_some_and(|attrs| attrs.flatten || attrs.has_deserialize_with || attrs.has_with);

    Ok(declared_option_is_deserialize_optional
        || attrs
            .map(|attrs| {
                attrs.rename_serialize.as_deref() != attrs.rename_deserialize.as_deref()
                || !attrs.aliases.is_empty()
                // `#[serde(default)]` only widens the deserialize shape
                // (absent fields fall back to `Default::default()`); serde
                // always emits the field on serialize. It is therefore only
                // a phase difference when the field actually appears in the
                // exported deserialize shape: with `skip_deserializing`
                // (including via full `skip`, e.g. `#[serde(skip, default =
                // "...")]` cache fields) the default is applied invisibly,
                // and a `#[specta(skip)]` field (`ty: None`) is hidden from
                // both exported phases entirely. serde also never applies
                // `default` to a `flatten` field — base-only input still
                // fails with "missing field", so the flattened keys are
                // equally required in both phases. The caller flags newtype
                // fields, where the bare wire value leaves nothing to omit.
                // An asymmetric serde skip still splits via the skip check
                // below.
                || (attrs.default
                    && !default_is_inert
                    && !attrs.skip_deserializing
                    && !attrs.flatten
                    && field.ty.is_some())
                || (!ignored_skip && attrs.skip_serializing != attrs.skip_deserializing)
                || attrs.skip_serializing_if.is_some()
                || attrs.has_serialize_with
                || attrs.has_deserialize_with
                || attrs.has_with
            })
            .unwrap_or_default())
}

fn variant_has_local_difference(variant: &Variant) -> Result<bool, Error> {
    Ok(SerdeVariantAttrs::from_attributes(&variant.attributes)?
        .map(|attrs| {
            attrs.rename_serialize.as_deref() != attrs.rename_deserialize.as_deref()
                || attrs.rename_all_serialize != attrs.rename_all_deserialize
                || !attrs.aliases.is_empty()
                || attrs.skip_serializing != attrs.skip_deserializing
                || attrs.has_serialize_with
                || attrs.has_deserialize_with
                || attrs.has_with
                || attrs.other
        })
        .unwrap_or_default())
}

fn collect_dependencies(
    dt: &DataType,
    types: &Types,
    deps: &mut HashSet<NamedReference>,
) -> Result<(), Error> {
    match dt {
        DataType::Struct(s) => {
            collect_conversion_dependencies(&s.attributes, types, deps)?;
            collect_fields_dependencies(&s.fields, types, deps)?;
        }
        DataType::Enum(e) => {
            collect_conversion_dependencies(&e.attributes, types, deps)?;
            for (_, variant) in &e.variants {
                // A variant removed from both phases never appears in either
                // half, so its payload cannot tie the enum to a phase split.
                if variant_is_dead_in_both_phases(variant)? {
                    continue;
                }

                collect_fields_dependencies(&variant.fields, types, deps)?;
            }
        }
        DataType::Tuple(tuple) => {
            for ty in &tuple.elements {
                collect_dependencies(ty, types, deps)?;
            }
        }
        DataType::List(list) => collect_dependencies(&list.ty, types, deps)?,
        DataType::Map(map) => {
            collect_dependencies(map.key_ty(), types, deps)?;
            collect_dependencies(map.value_ty(), types, deps)?;
        }
        DataType::Intersection(types_) => {
            for ty in types_ {
                collect_dependencies(ty, types, deps)?;
            }
        }
        DataType::Nullable(inner) => collect_dependencies(inner, types, deps)?,
        DataType::Reference(Reference::Named(reference)) => {
            if let NamedReferenceType::Inline { dt, .. } = &reference.inner {
                collect_dependencies(dt, types, deps)?;
            }

            if types.get(reference).is_some() {
                deps.insert(declaration_key(reference));
            }

            for (_, generic) in reference.generics() {
                collect_dependencies(generic, types, deps)?;
            }
        }
        DataType::Reference(Reference::Opaque(_)) => {
            if let DataType::Reference(Reference::Opaque(reference)) = dt
                && let Some(phased) = reference.downcast_ref::<PhasedTy>()
            {
                collect_dependencies(&phased.serialize, types, deps)?;
                collect_dependencies(&phased.deserialize, types, deps)?;
            }
        }
        DataType::Primitive(_) | DataType::Generic(_) => {}
    }

    Ok(())
}

fn collect_conversion_dependencies(
    attrs: &specta::datatype::Attributes,
    types: &Types,
    deps: &mut HashSet<NamedReference>,
) -> Result<(), Error> {
    let Some(conversions) = SerdeContainerAttrs::from_attributes(attrs)? else {
        return Ok(());
    };

    for conversion in [
        conversions.resolved_into.as_ref(),
        conversions.resolved_from.as_ref(),
        conversions.resolved_try_from.as_ref(),
    ]
    .into_iter()
    .flatten()
    {
        collect_dependencies(conversion, types, deps)?;
    }

    Ok(())
}

fn collect_fields_dependencies(
    fields: &Fields,
    types: &Types,
    deps: &mut HashSet<NamedReference>,
) -> Result<(), Error> {
    match fields {
        Fields::Unit => {}
        Fields::Unnamed(unnamed) => {
            for field in &unnamed.fields {
                collect_field_dependencies(field, types, deps)?;
            }
        }
        Fields::Named(named) => {
            for (_, field) in &named.fields {
                collect_field_dependencies(field, types, deps)?;
            }
        }
    }

    Ok(())
}

fn collect_field_dependencies(
    field: &Field,
    types: &Types,
    deps: &mut HashSet<NamedReference>,
) -> Result<(), Error> {
    // See `field_is_dead_in_both_phases`: such a field renders in neither
    // half, so it cannot tie its container to a referenced type's phase
    // split. A one-sided skip keeps the field in one phase, so it must
    // still propagate (its skip asymmetry splits the container regardless).
    if field_is_dead_in_both_phases(field)? {
        return Ok(());
    }

    if let Some(ty) = field.ty.as_ref() {
        collect_dependencies(ty, types, deps)?;
    }

    Ok(())
}

fn build_from_original(
    original: &NamedDataType,
    mode: PhaseRewrite,
) -> Result<NamedDataType, Error> {
    let mut ndt = original.clone();
    ndt.name = Cow::Owned(split_type_name(original, mode)?);

    Ok(ndt)
}

fn rewrite_named_type_for_phase(ndt: &mut NamedDataType, mode: PhaseRewrite) -> Result<(), Error> {
    if let Some(rename) = renamed_type_name_for_phase(ndt, mode)? {
        ndt.name = Cow::Owned(rename);
    }

    Ok(())
}

/// The single *effective* container rename of a type whose serialize and
/// deserialize renames agree (defaulting a missing side to the type's own
/// name), or `None` when the phases have distinct names or no rename at all.
fn symmetric_container_rename(ndt: &NamedDataType) -> Result<Option<String>, Error> {
    let (serialize, deserialize) = phase_container_names(ndt)?;
    Ok((serialize == deserialize && serialize != ndt.name.as_ref()).then_some(serialize))
}

/// The effective container name of each phase, defaulting a phase without a
/// rename to the declaration's own name.
fn phase_container_names(ndt: &NamedDataType) -> Result<(String, String), Error> {
    let effective = |mode| {
        renamed_type_name_for_phase(ndt, mode)
            .map(|rename| rename.unwrap_or_else(|| ndt.name.to_string()))
    };
    Ok((
        effective(PhaseRewrite::Serialize)?,
        effective(PhaseRewrite::Deserialize)?,
    ))
}

fn split_type_name(original: &NamedDataType, mode: PhaseRewrite) -> Result<String, Error> {
    let suffix = match mode {
        PhaseRewrite::Serialize => "Serialize",
        PhaseRewrite::Deserialize => "Deserialize",
        PhaseRewrite::Unified => return Ok(original.name.to_string()),
    };

    let rename_for = |phase: PhaseRewrite| renamed_type_name_for_phase(original, phase);
    let serialize_rename = rename_for(PhaseRewrite::Serialize)?;
    let deserialize_rename = rename_for(PhaseRewrite::Deserialize)?;

    // Compare *effective* names, defaulting a missing side to the type's own
    // name, mirroring `validate_container_attributes`: a one-sided rename
    // equal to the original name (e.g. `rename(serialize = "Foo")` on `Foo`)
    // is a no-op, not an authored phase-specific name.
    let original_name = original.name.as_ref();
    let effective_serialize = serialize_rename.as_deref().unwrap_or(original_name);
    let effective_deserialize = deserialize_rename.as_deref().unwrap_or(original_name);
    let renames_differ = effective_serialize != effective_deserialize;

    // A rename is an *authored* phase-specific name when the effective names
    // differ and it isn't the original name (which the phased wrapper type
    // already occupies). Authored names are the user's explicit export names
    // and are used verbatim; anything else gets a generated `_{suffix}` name.
    fn authored<'a>(
        rename: &'a Option<String>,
        renames_differ: bool,
        original_name: &str,
    ) -> Option<&'a str> {
        rename
            .as_deref()
            .filter(|rename| renames_differ && *rename != original_name)
    }

    let (rename, other_rename) = match mode {
        PhaseRewrite::Serialize => (&serialize_rename, &deserialize_rename),
        _ => (&deserialize_rename, &serialize_rename),
    };

    if let Some(rename) = authored(rename, renames_differ, original_name) {
        return Ok(rename.to_string());
    }

    let base_name = rename.as_deref().unwrap_or(original_name);
    let mut name = format!("{base_name}_{suffix}");
    // The sibling phase's authored name may equal this generated name (e.g.
    // `rename(serialize = "Foo_Deserialize")` on `Foo`). The authored name
    // wins verbatim, so disambiguate the generated one by appending its phase
    // suffix again; the result can't collide with the authored name (it
    // strictly extends it) or the wrapper's original name.
    if authored(other_rename, renames_differ, original_name) == Some(name.as_str()) {
        name = format!("{name}_{suffix}");
    }
    Ok(name)
}

fn renamed_type_name_for_phase(
    ndt: &NamedDataType,
    mode: PhaseRewrite,
) -> Result<Option<String>, Error> {
    // A container keeps its attributes on the struct/enum node. When the shape
    // was replaced by a type override the node is not a container, so read the
    // declaration-level copy the derive also records.
    let attributes = match &ndt.ty {
        Some(DataType::Struct(strct)) => &strct.attributes,
        Some(DataType::Enum(e)) => &e.attributes,
        _ => &ndt.attributes,
    };
    let Some(attrs) = SerdeContainerAttrs::from_attributes(attributes)? else {
        return Ok(None);
    };

    Ok(select_phase_string(
        mode,
        attrs.rename_serialize.as_deref(),
        attrs.rename_deserialize.as_deref(),
        "container rename",
        ndt.name.as_ref(),
    )?
    .map(str::to_string))
}

fn apply_field_attrs(
    field: &mut Field,
    mode: PhaseRewrite,
    container_default: bool,
) -> Result<(), Error> {
    if field
        .attributes
        .contains_key("specta:serde_newtype_skip_ignored")
    {
        return Ok(());
    }
    // A tagged variant's payload key is a synthesized object key, not a
    // declared struct field. Its optionality follows the tagging
    // representation (set where the wrapper is built), never the payload
    // field's `default`/`skip_deserializing`/`Option` attributes.
    if field
        .attributes
        .contains_key("specta_serde:variant_payload_key")
    {
        return Ok(());
    }
    // Only two flags decide this, so probe them instead of parsing (and
    // cloning the strings of) every serde attribute on the field.
    let optional = match mode {
        PhaseRewrite::Serialize => false,
        PhaseRewrite::Deserialize | PhaseRewrite::Unified => {
            container_default || SerdeFieldAttrs::defaults_on_deserialize(&field.attributes)
        }
    };
    field.optional |= optional;

    Ok(())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::panic, dead_code)] // Directional-attribute fixtures are only used through their `Type` impls.

    use serde::{Deserialize, Serialize};
    use specta::{Format as _, Type, Types, datatype::DataType};

    use super::{
        Phase, Phased, PhasesFormat, select_phase_datatype,
        validate::{ApplyMode, validate_datatype_for_mode},
    };

    #[derive(Type, Serialize, Deserialize)]
    #[serde(untagged)]
    enum OneOrManyString {
        One(String),
        Many(Vec<String>),
    }

    #[derive(Type, Serialize, Deserialize)]
    struct Filters {
        #[specta(type = Phased<Vec<String>, OneOrManyString>)]
        tags: Vec<String>,
    }

    #[derive(Type, Serialize, Deserialize)]
    struct FilterList {
        items: Vec<Filters>,
    }

    #[derive(Type, Serialize, Deserialize)]
    struct Plain {
        name: String,
    }

    #[derive(Type, Serialize, Deserialize)]
    struct WithSkipIf {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        nickname: Option<String>,
    }

    #[derive(Type, Serialize, Deserialize)]
    struct WithDirectionalFieldAttrs {
        #[serde(rename(serialize = "serName"))]
        field_a: String,
        #[serde(skip_serializing)]
        field_b: String,
    }

    #[derive(Type, Serialize, Deserialize)]
    #[serde(
        rename(serialize = "DirectionalContainerSer"),
        rename_all(serialize = "camelCase")
    )]
    struct WithDirectionalContainerAttrs {
        field_one: String,
    }

    #[derive(Type, Serialize, Deserialize)]
    #[serde(untagged)]
    enum UntaggedWithDirectionalVariantAttrs {
        A(String),
        #[serde(skip_deserializing)]
        B(u32),
        #[serde(rename(serialize = "CSer"))]
        C(bool),
    }

    #[derive(Type, Serialize, Deserialize)]
    #[serde(untagged, rename_all(serialize = "camelCase"))]
    enum UntaggedWithDirectionalContainerAttrs {
        A { field_one: String },
    }

    #[test]
    fn selects_split_named_reference_for_each_phase() {
        let mut types = specta::Types::default();
        let dt = Filters::definition(&mut types);
        let resolved = formatted_phases(types);

        let serialize = select_phase_datatype(&dt, &resolved, Phase::Serialize);
        let deserialize = select_phase_datatype(&dt, &resolved, Phase::Deserialize);

        assert_named_reference(&serialize, &resolved, "Filters_Serialize");
        assert_named_reference(&deserialize, &resolved, "Filters_Deserialize");
    }

    #[test]
    fn rewrites_nested_generics_for_each_phase() {
        let mut types = specta::Types::default();
        let dt = FilterList::definition(&mut types);
        let resolved = formatted_phases(types);

        let serialize = select_phase_datatype(&dt, &resolved, Phase::Serialize);
        let deserialize = select_phase_datatype(&dt, &resolved, Phase::Deserialize);

        assert_named_reference(&serialize, &resolved, "FilterList_Serialize");
        assert_named_reference(&deserialize, &resolved, "FilterList_Deserialize");

        let serialize_inner = named_field_type(&serialize, &resolved, "items");
        let deserialize_inner = named_field_type(&deserialize, &resolved, "items");

        assert_named_reference(
            list_item_type(serialize_inner),
            &resolved,
            "Filters_Serialize",
        );
        assert_named_reference(
            list_item_type(deserialize_inner),
            &resolved,
            "Filters_Deserialize",
        );
    }

    #[test]
    fn preserves_unsplit_types() {
        let mut types = specta::Types::default();
        let dt = Plain::definition(&mut types);
        let resolved = formatted_phases(types);

        let serialize = select_phase_datatype(&dt, &resolved, Phase::Serialize);
        let deserialize = select_phase_datatype(&dt, &resolved, Phase::Deserialize);

        assert_named_reference(&serialize, &resolved, "Plain");
        assert_named_reference(&deserialize, &resolved, "Plain");
    }

    #[test]
    fn clears_skip_serializing_if_attribute_after_phase_split() {
        let mut types = specta::Types::default();
        let dt = WithSkipIf::definition(&mut types);
        let resolved = formatted_phases(types);

        let serialize = select_phase_datatype(&dt, &resolved, Phase::Serialize);
        let deserialize = select_phase_datatype(&dt, &resolved, Phase::Deserialize);

        assert!(!field_has_skip_serializing_if(
            &serialize, &resolved, "nickname"
        ));
        assert!(!field_has_skip_serializing_if(
            &deserialize,
            &resolved,
            "nickname"
        ));
    }

    #[test]
    fn skip_serializing_if_option_is_none_omits_null_in_serialize_phase() {
        let mut types = specta::Types::default();
        let dt = WithSkipIf::definition(&mut types);
        let resolved = formatted_phases(types);

        let serialize = select_phase_datatype(&dt, &resolved, Phase::Serialize);
        let deserialize = select_phase_datatype(&dt, &resolved, Phase::Deserialize);

        let serialize_field = named_field(&serialize, &resolved, "nickname");
        let deserialize_field = named_field(&deserialize, &resolved, "nickname");

        assert!(serialize_field.optional);
        assert!(!matches!(
            serialize_field.ty.as_ref(),
            Some(DataType::Nullable(_))
        ));
        assert!(matches!(
            deserialize_field.ty.as_ref(),
            Some(DataType::Nullable(_))
        ));
    }

    #[test]
    fn phase_split_field_passes_unified_mode_validation() {
        // Regression test for the interaction with downstream callers (e.g.
        // tauri-specta's `validate_exported_command`) that run unified-mode
        // validation on the post-`apply_phases` graph. Before clearing the
        // attribute on phase-split fields, this would error with
        // "skip_serializing_if requires format_phases because unified mode
        // cannot represent conditional omission".
        let mut types = specta::Types::default();
        let dt = WithSkipIf::definition(&mut types);
        let resolved = formatted_phases(types);

        let serialize = select_phase_datatype(&dt, &resolved, Phase::Serialize);
        let deserialize = select_phase_datatype(&dt, &resolved, Phase::Deserialize);

        validate_datatype_for_mode(&serialize, &resolved, ApplyMode::Unified)
            .expect("Unified validation should accept phase-split _Serialize variant");
        validate_datatype_for_mode(&deserialize, &resolved, ApplyMode::Unified)
            .expect("Unified validation should accept phase-split _Deserialize variant");
    }

    #[test]
    fn phase_split_directional_attrs_pass_unified_mode_validation() {
        // Same downstream contract as above, but for the one-sided directional
        // renames/skips that unified-mode validation rejects: once
        // `PhasesFormat` has split a type, the phase-specific shapes must not
        // keep carrying the consumed directional serde attrs, otherwise
        // unified-mode validation on the post-`apply_phases` graph rejects the
        // already-split types.
        let mut types = specta::Types::default();
        let field_dt = WithDirectionalFieldAttrs::definition(&mut types);
        let container_dt = WithDirectionalContainerAttrs::definition(&mut types);
        let resolved = formatted_phases(types);

        for (name, dt) in [
            ("field attrs", &field_dt),
            ("container attrs", &container_dt),
        ] {
            for phase in [Phase::Serialize, Phase::Deserialize] {
                let phased = select_phase_datatype(dt, &resolved, phase);
                validate_datatype_for_mode(&phased, &resolved, ApplyMode::Unified)
                    .unwrap_or_else(|err| {
                        panic!(
                            "Unified validation should accept phase-split {name} {phase:?} shape: {err}"
                        )
                    });
            }
        }
    }

    #[test]
    fn phase_split_untagged_enum_directional_attrs_pass_unified_mode_validation() {
        // Untagged enums keep their `DataType::Enum` shape through a phase
        // split (`rewrite_enum_repr_for_phase` returns early for them), so the
        // consumed directional variant/container attrs must be stripped from
        // the kept variants too, or unified-mode validation of the
        // post-`apply_phases` graph rejects the already-split enums.
        let mut types = specta::Types::default();
        let variant_dt = UntaggedWithDirectionalVariantAttrs::definition(&mut types);
        let container_dt = UntaggedWithDirectionalContainerAttrs::definition(&mut types);
        let resolved = formatted_phases(types);

        for (name, dt) in [
            ("variant attrs", &variant_dt),
            ("container attrs", &container_dt),
        ] {
            for phase in [Phase::Serialize, Phase::Deserialize] {
                let phased = select_phase_datatype(dt, &resolved, phase);
                validate_datatype_for_mode(&phased, &resolved, ApplyMode::Unified)
                    .unwrap_or_else(|err| {
                        panic!(
                            "Unified validation should accept phase-split untagged enum {name} {phase:?} shape: {err}"
                        )
                    });
            }
        }
    }

    #[test]
    fn resolves_explicit_phased_datatypes_without_named_types() {
        let mut types = specta::Types::default();
        let dt = <Phased<String, Vec<String>>>::definition(&mut types);
        let resolved = formatted_phases(types);

        let serialize = select_phase_datatype(&dt, &resolved, Phase::Serialize);
        let deserialize = select_phase_datatype(&dt, &resolved, Phase::Deserialize);

        assert_named_reference(&serialize, &resolved, "String");
        assert_named_reference(&deserialize, &resolved, "Vec");
    }

    fn assert_named_reference(dt: &DataType, types: &Types, expected_name: &str) {
        let DataType::Reference(specta::datatype::Reference::Named(reference)) = dt else {
            panic!("expected named reference");
        };

        let actual = types
            .get(reference)
            .expect("reference should resolve")
            .name
            .as_ref();

        assert_eq!(actual, expected_name);
    }

    fn named_field_type<'a>(dt: &'a DataType, types: &'a Types, field_name: &str) -> &'a DataType {
        named_field(dt, types, field_name)
            .ty
            .as_ref()
            .expect("field should have a type")
    }

    fn named_field<'a>(
        dt: &'a DataType,
        types: &'a Types,
        field_name: &str,
    ) -> &'a specta::datatype::Field {
        let DataType::Reference(specta::datatype::Reference::Named(reference)) = dt else {
            panic!("expected named reference");
        };

        let named = types.get(reference).expect("reference should resolve");
        let Some(DataType::Struct(strct)) = &named.ty else {
            panic!("expected struct type");
        };
        let specta::datatype::Fields::Named(fields) = &strct.fields else {
            panic!("expected named fields");
        };

        fields
            .fields
            .iter()
            .find_map(|(name, field)| (name == field_name).then_some(field))
            .expect("field should exist")
    }

    fn field_has_skip_serializing_if(dt: &DataType, types: &Types, field_name: &str) -> bool {
        let DataType::Reference(specta::datatype::Reference::Named(reference)) = dt else {
            panic!("expected named reference");
        };
        let named = types.get(reference).expect("reference should resolve");
        let Some(DataType::Struct(strct)) = &named.ty else {
            panic!("expected struct type");
        };
        let specta::datatype::Fields::Named(fields) = &strct.fields else {
            panic!("expected named fields");
        };
        fields
            .fields
            .iter()
            .find(|(name, _)| name == field_name)
            .map(|(_, field)| {
                field
                    .attributes
                    .contains_key("serde:field:skip_serializing_if")
            })
            .expect("field should exist")
    }

    fn first_generic_type(dt: &DataType) -> &DataType {
        let DataType::Reference(specta::datatype::Reference::Named(reference)) = dt else {
            panic!("expected named reference with generics");
        };

        let specta::datatype::NamedReferenceType::Reference { generics, .. } = &reference.inner
        else {
            panic!("expected named reference with generics");
        };

        generics
            .first()
            .map(|(_, dt)| dt)
            .expect("expected first generic type")
    }

    fn list_item_type(dt: &DataType) -> &DataType {
        let DataType::Reference(specta::datatype::Reference::Named(reference)) = dt else {
            panic!("expected inline list reference");
        };

        let specta::datatype::NamedReferenceType::Inline { dt, .. } = &reference.inner else {
            return first_generic_type(dt);
        };

        let DataType::List(list) = dt.as_ref() else {
            panic!("expected inline list");
        };

        &list.ty
    }

    fn formatted_phases(types: Types) -> Types {
        let format = PhasesFormat;
        format
            .map_types(&types)
            .expect("PhasesFormat should succeed")
            .into_owned()
    }
}
