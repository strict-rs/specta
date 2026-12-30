use std::borrow::Cow;

use super::{Attributes, DataType, Fields, NamedReferenceType, Reference};

/// Reference to a named generic parameter.
///
/// Exporters usually render this as the generic name, such as `T`.
///
/// # Invariants
///
/// A `Generic` names a slot in the body of the [`NamedDataType`](crate::datatype::NamedDataType) that declares it, or in the bound or default of a later parameter. Ordinary [`Type::definition`](crate::Type::definition) results should use concrete datatypes or references with instantiated generics.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Generic(Cow<'static, str>);

impl Generic {
    /// Builds a new generic parameter reference with the given source-level name.
    ///
    /// The same name must appear in the parent [`GenericDefinition`] list.
    pub const fn new(name: Cow<'static, str>) -> Self {
        Self(name)
    }

    /// The source-level name of this generic parameter.
    pub const fn name(&self) -> &Cow<'static, str> {
        &self.0
    }
}

impl From<Generic> for DataType {
    fn from(v: Generic) -> Self {
        DataType::Generic(v)
    }
}

impl DataType {
    /// Substitute the given parameters in one use of a declaration.
    ///
    /// Resolves inline bodies and the arguments on named and recursive references without editing the declarations they point to. Each occurrence gets the first matching argument. Unbound parameters stay symbolic. The replacement belongs to the caller's scope, so it is never substituted again during this pass.
    ///
    /// ```rust
    /// use specta::datatype::{DataType, Generic, Primitive};
    ///
    /// let t = Generic::new("T".into());
    /// let u = Generic::new("U".into());
    /// let mut ty = DataType::Nullable(Box::new(t.clone().into()));
    /// ty.substitute_generics(&[(t, u.clone().into()), (u.clone(), Primitive::u8.into())]);
    /// assert_eq!(ty, DataType::Nullable(Box::new(u.into())));
    /// ```
    pub fn substitute_generics(&mut self, arguments: &[(Generic, DataType)]) {
        self.substitute_generics_with(arguments, |_| {});
    }

    /// Substitute parameters and let a format update the metadata on each struct and enum.
    ///
    /// Some formats store a conversion's resolved datatype in a container attribute. The callback can substitute its arguments with the same bindings. Specta leaves the keys and payloads of those attributes to the format.
    pub fn substitute_generics_with(
        &mut self,
        arguments: &[(Generic, DataType)],
        mut container: impl FnMut(&mut Attributes),
    ) {
        if !arguments.is_empty() {
            substitute(self, arguments, &mut container);
        }
    }
}

fn substitute(
    ty: &mut DataType,
    arguments: &[(Generic, DataType)],
    container: &mut impl FnMut(&mut Attributes),
) {
    match ty {
        DataType::Generic(parameter) => {
            if let Some((_, replacement)) = arguments.iter().find(|(name, _)| name == parameter)
                && !matches!(replacement, DataType::Generic(name) if name == parameter)
            {
                *ty = replacement.clone();
            }
        }
        DataType::List(list) => substitute(&mut list.ty, arguments, container),
        DataType::Map(map) => {
            substitute(map.key_ty_mut(), arguments, container);
            substitute(map.value_ty_mut(), arguments, container);
        }
        DataType::Nullable(inner) => substitute(inner, arguments, container),
        DataType::Struct(st) => {
            container(&mut st.attributes);
            substitute_fields(&mut st.fields, arguments, container);
        }
        DataType::Enum(enm) => {
            container(&mut enm.attributes);
            for (_, variant) in &mut enm.variants {
                substitute_fields(&mut variant.fields, arguments, container);
            }
        }
        DataType::Tuple(tuple) => {
            for ty in &mut tuple.elements {
                substitute(ty, arguments, container);
            }
        }
        DataType::Intersection(parts) => {
            for ty in parts {
                substitute(ty, arguments, container);
            }
        }
        DataType::Reference(Reference::Named(reference)) => {
            if let NamedReferenceType::Inline { dt, .. } = &mut reference.inner {
                substitute(dt, arguments, container);
            } else {
                for ty in reference.arguments_mut() {
                    substitute(ty, arguments, container);
                }
            }
        }
        DataType::Primitive(_) | DataType::Reference(Reference::Opaque(_)) => {}
    }
}

fn substitute_fields(
    fields: &mut Fields,
    arguments: &[(Generic, DataType)],
    container: &mut impl FnMut(&mut Attributes),
) {
    let visit = |ty: &mut DataType| substitute(ty, arguments, container);
    match fields {
        Fields::Unit => {}
        Fields::Unnamed(fields) => fields
            .fields
            .iter_mut()
            .filter_map(|field| field.ty.as_mut())
            .for_each(visit),
        Fields::Named(fields) => fields
            .fields
            .iter_mut()
            .filter_map(|(_, field)| field.ty.as_mut())
            .for_each(visit),
    }
}

/// Metadata describing a generic parameter declared by a
/// [`NamedDataType`](crate::datatype::NamedDataType).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct GenericDefinition {
    /// The source-level name of the generic parameter.
    pub name: Cow<'static, str>,
    /// An optional default type for the generic parameter.
    pub default: Option<DataType>,
    /// A structural requirement on the value supplied for this parameter.
    ///
    /// Set this explicitly when the exported type has a bound. A Rust trait can constrain behavior without imposing any particular fields on its serialized values. Deriving `Type` therefore leaves this empty even for a bounded Rust parameter.
    pub bound: Option<Box<DataType>>,
}

impl GenericDefinition {
    /// Constructs metadata for a generic parameter.
    pub const fn new(name: Cow<'static, str>, default: Option<DataType>) -> Self {
        Self {
            name,
            default,
            bound: None,
        }
    }

    /// Require the supplied type to satisfy `bound` wherever an exporter checks this parameter.
    ///
    /// For example, a TypeScript declaration with a record bound can accept any record that contains at least the declared fields. Concrete arguments keep their additional fields.
    pub fn with_bound(mut self, bound: DataType) -> Self {
        self.bound = Some(Box::new(bound));
        self
    }

    /// Datatypes that belong to the declaration of this parameter, in bound and default order.
    pub fn datatypes(&self) -> impl Iterator<Item = &DataType> {
        self.bound
            .as_deref()
            .into_iter()
            .chain(self.default.as_ref())
    }

    /// Visit both the structural bound and the default when rewriting a graph.
    pub fn datatypes_mut(&mut self) -> impl Iterator<Item = &mut DataType> {
        self.bound
            .as_deref_mut()
            .into_iter()
            .chain(self.default.as_mut())
    }

    /// Get a stable reference identifier for this generic parameter.
    pub fn reference(&self) -> Generic {
        Generic::new(self.name.clone())
    }
}
