//! Plan the input types of checked validators before rendering any module.
//!
//! Most validators accept the same shape they produce. A factory can reuse `Page<T>` with `z.input<T>` and `z.output<T>` even for a recursive page. A structural bound constrains only the output of the caller's validator, though, and a brand is earned by decoding. Those declarations and their callers need a separate input shape.

use std::{borrow::Cow, collections::HashMap, ptr};

use specta::{
    Types,
    datatype::{
        DataType, Fields, NamedDataType, NamedReference, NamedReferenceType, Reference, Refinement,
    },
};

use crate::Zod;

pub(crate) struct InputTypes<'a> {
    pub(crate) source: &'a Types,
    pub(crate) graph: Cow<'a, Types>,
    enabled: bool,
    // A supplied fragment may be an edited copy. Only borrow an analysis for the actual declaration we visited in this immutable graph.
    separate: HashMap<*const NamedDataType, Option<NamedReference>>,
}

impl<'a> InputTypes<'a> {
    pub(crate) fn new(exporter: &Zod, source: &'a Types) -> Self {
        let mut view = Self {
            source,
            graph: Cow::Borrowed(source),
            enabled: exporter.checked_factories,
            separate: HashMap::new(),
        };
        if !exporter.checked_factories {
            return view;
        }

        // Propagate the need for an input declaration over reverse edges. A recursive group may reach a brand through a different member of the group.
        let mut parents =
            HashMap::<*const NamedDataType, Vec<(NamedReference, &NamedDataType)>>::new();
        let mut pending = Vec::new();
        for (handle, declaration) in source.iter_references() {
            view.separate.insert(ptr::from_ref(declaration), None);
            let split = inspect(declaration, |reference| {
                if let Some(target) = source.get(reference) {
                    parents
                        .entry(ptr::from_ref(target))
                        .or_default()
                        .push((handle.clone(), declaration));
                }
            });
            if split {
                pending.push((handle, declaration));
            }
        }
        while let Some((handle, declaration)) = pending.pop() {
            let id = ptr::from_ref(declaration);
            if let Some(callers) = parents.remove(&id) {
                pending.extend(callers);
            }
            // Preserve every registration handle so a recursive back edge picks up the input name at normal reference lookup.
            if let Some(slot) = view.separate.get_mut(&id)
                && slot.is_none()
                && let Some(input) = view.graph.to_mut().get_mut(&handle)
            {
                prepare_input(input);
                *slot = Some(handle);
            }
        }
        view
    }

    pub(crate) fn input(&self, declaration: &NamedDataType) -> Option<Cow<'_, NamedDataType>> {
        if !self.enabled {
            return None;
        }
        if let Some(slot) = self.separate.get(&ptr::from_ref(declaration)) {
            return self.graph.get(slot.as_ref()?).map(Cow::Borrowed);
        }
        let mut indirect = false;
        if inspect(declaration, |reference| {
            indirect |= self.source.get(reference).is_some_and(|target| {
                matches!(self.separate.get(&ptr::from_ref(target)), Some(Some(_)))
            });
        }) || indirect
        {
            let mut input = declaration.clone();
            prepare_input(&mut input);
            Some(Cow::Owned(input))
        } else {
            None
        }
    }
}

fn prepare_input(declaration: &mut NamedDataType) {
    declaration.name = format!("{}_Input", declaration.name).into();
    for parameter in declaration.generics.to_mut() {
        parameter.bound = None;
    }
}

fn inspect(declaration: &NamedDataType, mut dependency: impl FnMut(&NamedReference)) -> bool {
    let mut separate = declaration
        .generics
        .iter()
        .any(|parameter| parameter.bound.is_some());
    for ty in declaration.ty.iter().chain(
        declaration
            .generics
            .iter()
            .filter_map(|parameter| parameter.default.as_ref()),
    ) {
        visit(ty, &mut |node| match node {
            DataType::Struct(st)
                if matches!(st.refinement(), Ok(Some((Refinement::Brand(_), _)))) =>
            {
                separate = true
            }
            DataType::Reference(Reference::Named(handle))
                if !matches!(handle.inner, NamedReferenceType::Inline { .. }) =>
            {
                dependency(handle)
            }
            _ => {}
        });
    }
    separate
}

/// Visit the body of this declaration, including inline uses and concrete arguments. Stop at a named edge so cycles stay finite and each declaration owns its own parameters.
pub(crate) fn visit(ty: &DataType, f: &mut impl FnMut(&DataType)) {
    fn fields(fields: &Fields, f: &mut impl FnMut(&DataType)) {
        match fields {
            Fields::Unit => {}
            Fields::Named(fields) => fields
                .fields
                .iter()
                .filter_map(|(_, field)| field.ty.as_ref())
                .for_each(|ty| visit(ty, f)),
            Fields::Unnamed(fields) => fields
                .fields
                .iter()
                .filter_map(|field| field.ty.as_ref())
                .for_each(|ty| visit(ty, f)),
        }
    }
    f(ty);
    match ty {
        DataType::Primitive(_)
        | DataType::Generic(_)
        | DataType::Reference(Reference::Opaque(_)) => {}
        DataType::List(list) => visit(&list.ty, f),
        DataType::Nullable(inner) => visit(inner, f),
        DataType::Map(map) => {
            visit(map.key_ty(), f);
            visit(map.value_ty(), f);
        }
        DataType::Struct(st) => fields(&st.fields, f),
        DataType::Enum(enm) => enm
            .variants
            .iter()
            .for_each(|(_, variant)| fields(&variant.fields, f)),
        DataType::Tuple(tuple) => tuple.elements.iter().for_each(|ty| visit(ty, f)),
        DataType::Intersection(parts) => parts.iter().for_each(|ty| visit(ty, f)),
        DataType::Reference(Reference::Named(r)) => {
            if let NamedReferenceType::Inline { dt, .. } = &r.inner {
                return visit(dt, f);
            }
            for (_, argument) in r.generics() {
                visit(argument, f);
            }
        }
    }
}
