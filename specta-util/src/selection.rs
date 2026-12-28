/// Specta compatible selection of struct fields.
///
/// A selection creates an anonymous struct with the subset of fields you want. It
/// implements [`serde::Serialize`] and [`specta::Type`], so it can be returned from
/// an API without exposing the fields it leaves out.
///
/// Selecting fields from a local variable moves only the selected fields. For a function call or other expression, the macro evaluates the input once before selecting fields. A list selection consumes the input iterator.
///
/// Use `as Name` to name the generated record. The field labels remain independent of that name and of the type parameters used for serialization. A field called `serde`, `specta`, or even `Name` keeps its spelling in both the serialized value and the reflected type.
///
/// ```
/// use specta_util::selection;
///
/// #[derive(Clone)]
/// struct Pet {
///     name: &'static str,
///     age: u32,
/// }
///
/// #[derive(Clone)]
/// struct User {
///     name: &'static str,
///     age: u32,
///     pets: Vec<Pet>,
/// }
///
/// let user = User {
///     name: "Monty",
///     age: 7,
///     pets: vec![Pet {
///         name: "Tux",
///         age: 2,
///     }],
/// };
/// let users = vec![user.clone()];
///
/// // Select a subset of fields.
/// let selection = selection!(user, { name, age });
/// assert_eq!(selection.name, "Monty");
/// assert_eq!(selection.age, 7);
///
/// // Add fields with arbitrary values.
/// let selection = selection!(user, {
///     __typename: "User",
///     name,
/// });
/// assert_eq!(selection.__typename, "User");
///
/// // Select nested structs and lists. Lists use `[{ ... }]`.
/// let selection = selection!(user, {
///     name,
///     pets: [{ name }],
/// });
/// assert_eq!(selection.pets[0].name, "Tux");
///
/// // Apply a selection to a list.
/// let selections = selection!(users, [{ name }]);
/// assert_eq!(selections[0].name, "Monty");
/// ```
#[macro_export]
macro_rules! selection {
    // ----------------------------------------------------------------------
    // Public entry points
    // ----------------------------------------------------------------------

    // `selection!(user, { ... } as Name)` keeps the partial moves of `user`.
    ( $s:ident, { $($fields:tt)+ } as $name:ident ) => {
        $crate::selection!(@build $name [$s] [] [] [] { $($fields)+ })
    };
    ( $s:expr, { $($fields:tt)+ } as $name:ident ) => {{
        let value = $s;
        $crate::selection!(@build $name [value] [] [] [] { $($fields)+ })
    }};
    ( $s:ident, { $($fields:tt)+ } ) => {
        $crate::selection!(@build Selection [$s] [] [] [] { $($fields)+ })
    };
    ( $s:expr, { $($fields:tt)+ } ) => {{
        let value = $s;
        $crate::selection!(@build Selection [value] [] [] [] { $($fields)+ })
    }};

    // `selection!(users, [{ ... }] as Name)` maps the selection over a list.
    ( $s:expr, [{ $($fields:tt)+ }] as $name:ident ) => {{
        let value = $s;
        value
            .into_iter()
            .map(|v| $crate::selection!(@build $name [v] [] [] [] { $($fields)+ }))
            .collect::<Vec<_>>()
    }};
    ( $s:expr, [{ $($fields:tt)+ }] ) => {{
        let value = $s;
        value
            .into_iter()
            .map(|v| $crate::selection!(@build Selection [v] [] [] [] { $($fields)+ }))
            .collect::<Vec<_>>()
    }};

    // ----------------------------------------------------------------------
    // Definition
    // ----------------------------------------------------------------------

    // Emit the module holding the selection type for a nested struct field.
    ( @module $field:ident { $($fields:tt)+ } ) => {
        pub mod $field {
            $crate::selection!(@declare Selection [] [] { $($fields)+ });
        }
    };

    // Fast path: a body that is only bare field names needs no walk at all.
    ( @build $name:ident [$recv:tt] [] [] [] { $($field:ident),* $(,)? } ) => {{
        #[allow(non_camel_case_types)]
        mod selection {
            $crate::selection!(@type $name [] [$($field,)*]);
        }
        selection::record::$name { $($field: $recv.$field),* }
    }};

    // Declare the type *and* build the value in a single walk. Every field
    // becomes a type parameter so its type is inferred from the value (or the
    // original struct) at the call site. Nested fields still need their own
    // declaration pass (the type lives in an item, the value in an expression).
    ( @build $name:ident [$($recv:tt)*] [$($items:tt)*] [$($fields:ident,)*] [$($init:tt)*] { } ) => {{
        #[allow(non_camel_case_types)]
        mod selection {
            $crate::selection!(@type $name [$($items)*] [$($fields,)*]);
        }
        selection::record::$name { $($init)* }
    }};
    ( @build $name:ident [$($recv:tt)*] [$($items:tt)*] [$($fields:ident,)*] [$($init:tt)*]
        { $field:ident: { $($nested:tt)+ } $(, $($rest:tt)*)? } ) => {
        $crate::selection!(@build $name
            [$($recv)*]
            [$($items)* $crate::selection!(@module $field { $($nested)+ });]
            [$($fields,)* $field,]
            [$($init)* $field: $crate::selection!(@construct
                [$($recv)*.$field] [selection::nested::$field] Selection [] { $($nested)+ }),]
            { $($($rest)*)? })
    };
    ( @build $name:ident [$($recv:tt)*] [$($items:tt)*] [$($fields:ident,)*] [$($init:tt)*]
        { $field:ident: [{ $($nested:tt)+ }] $(, $($rest:tt)*)? } ) => {
        $crate::selection!(@build $name
            [$($recv)*]
            [$($items)* $crate::selection!(@module $field { $($nested)+ });]
            [$($fields,)* $field,]
            [$($init)* $field: $($recv)*.$field
                .into_iter()
                .map(|v| $crate::selection!(@construct
                    [v] [selection::nested::$field] Selection [] { $($nested)+ }))
                .collect::<Vec<_>>(),]
            { $($($rest)*)? })
    };
    ( @build $name:ident [$($recv:tt)*] [$($items:tt)*] [$($fields:ident,)*] [$($init:tt)*]
        { $field:ident: $value:expr $(, $($rest:tt)*)? } ) => {
        $crate::selection!(@build $name
            [$($recv)*] [$($items)*] [$($fields,)* $field,]
            [$($init)* $field: $value,]
            { $($($rest)*)? })
    };
    ( @build $name:ident [$($recv:tt)*] [$($items:tt)*] [$($fields:ident,)*] [$($init:tt)*]
        { $field:ident $(, $($rest:tt)*)? } ) => {
        $crate::selection!(@build $name
            [$($recv)*] [$($items)*] [$($fields,)* $field,]
            [$($init)* $field: $($recv)*.$field,]
            { $($($rest)*)? })
    };

    // ----------------------------------------------------------------------
    // Declaration only (nested modules)
    // ----------------------------------------------------------------------

    ( @declare $name:ident [] [] { $($field:ident),* $(,)? } ) => {
        $crate::selection!(@type $name [] [$($field,)*]);
    };
    ( @declare $name:ident [$($items:tt)*] [$($fields:ident,)*] { } ) => {
        $crate::selection!(@type $name [$($items)*] [$($fields,)*]);
    };
    ( @declare $name:ident [$($items:tt)*] [$($fields:ident,)*]
        { $field:ident: { $($nested:tt)+ } $(, $($rest:tt)*)? } ) => {
        $crate::selection!(@declare $name
            [$($items)* $crate::selection!(@module $field { $($nested)+ });]
            [$($fields,)* $field,]
            { $($($rest)*)? });
    };
    ( @declare $name:ident [$($items:tt)*] [$($fields:ident,)*]
        { $field:ident: [{ $($nested:tt)+ }] $(, $($rest:tt)*)? } ) => {
        $crate::selection!(@declare $name
            [$($items)* $crate::selection!(@module $field { $($nested)+ });]
            [$($fields,)* $field,]
            { $($($rest)*)? });
    };
    ( @declare $name:ident [$($items:tt)*] [$($fields:ident,)*]
        { $field:ident: $value:expr $(, $($rest:tt)*)? } ) => {
        $crate::selection!(@declare $name
            [$($items)*]
            [$($fields,)* $field,]
            { $($($rest)*)? });
    };
    ( @declare $name:ident [$($items:tt)*] [$($fields:ident,)*]
        { $field:ident $(, $($rest:tt)*)? } ) => {
        $crate::selection!(@declare $name
            [$($items)*]
            [$($fields,)* $field,]
            { $($($rest)*)? });
    };

    // ----------------------------------------------------------------------
    // Construction only (nested values)
    // ----------------------------------------------------------------------

    ( @construct [$recv:tt] [$($module:tt)*] $name:ident []
        { $($field:ident),* $(,)? } ) => {
        $($module)*::record::$name { $($field: $recv.$field),* }
    };
    ( @construct [$($recv:tt)*] [$($module:tt)*] $name:ident [$($init:tt)*] { } ) => {
        $($module)*::record::$name { $($init)* }
    };
    ( @construct [$($recv:tt)*] [$($module:tt)*] $name:ident [$($init:tt)*]
        { $field:ident: { $($nested:tt)+ } $(, $($rest:tt)*)? } ) => {
        $crate::selection!(@construct
            [$($recv)*] [$($module)*] $name
            [$($init)* $field: $crate::selection!(@construct
                [$($recv)*.$field] [$($module)*::nested::$field] Selection [] { $($nested)+ }),]
            { $($($rest)*)? })
    };
    ( @construct [$($recv:tt)*] [$($module:tt)*] $name:ident [$($init:tt)*]
        { $field:ident: [{ $($nested:tt)+ }] $(, $($rest:tt)*)? } ) => {
        $crate::selection!(@construct
            [$($recv)*] [$($module)*] $name
            [$($init)* $field: $($recv)*.$field
                .into_iter()
                .map(|v| $crate::selection!(@construct
                    [v] [$($module)*::nested::$field] Selection [] { $($nested)+ }))
                .collect::<Vec<_>>(),]
            { $($($rest)*)? })
    };
    ( @construct [$($recv:tt)*] [$($module:tt)*] $name:ident [$($init:tt)*]
        { $field:ident: $value:expr $(, $($rest:tt)*)? } ) => {
        $crate::selection!(@construct
            [$($recv)*] [$($module)*] $name [$($init)* $field: $value,]
            { $($($rest)*)? })
    };
    ( @construct [$($recv:tt)*] [$($module:tt)*] $name:ident [$($init:tt)*]
        { $field:ident $(, $($rest:tt)*)? } ) => {
        $crate::selection!(@construct
            [$($recv)*] [$($module)*] $name [$($init)* $field: $($recv)*.$field,]
            { $($($rest)*)? })
    };

    // ----------------------------------------------------------------------
    // The type
    // ----------------------------------------------------------------------

    // A selection is a private, non-recursive, always-inline named struct, so
    // describe it directly instead of going through the derive's named-type
    // protocol. Field types still resolve through their own `Type` impl, so
    // named field types stay named references, matching what the derive emits
    // for an inline type.
    ( @type $name:ident [$($items:tt)*] [$($fields:ident,)*] ) => {
        // A nested field may have the same name as the enclosing record.
        pub mod nested { $($items)* }
        pub mod record {
            $crate::__private::selection_fields!($crate::selection, $name, $($fields,)*);
        }
    };

    ( @record $name:ident [$($field:ident: $parameter:ident),*] ) => {
        // Each field gets its own type parameter, even if two selected values have the same Rust type. The field label is used only for access and the exported name.
        pub struct $name<$($parameter,)*> {
            $(pub $field: $parameter,)*
        }

        impl<$($parameter: $crate::__private::serde::Serialize,)*> $crate::__private::serde::Serialize
            for self::$name<$($parameter,)*>
        {
            fn serialize<__S>(
                &self,
                __serializer: __S,
            ) -> ::core::result::Result<__S::Ok, __S::Error>
            where
                __S: $crate::__private::serde::Serializer,
            {
                use $crate::__private::{serde, unraw};
                let mut __state = serde::Serializer::serialize_struct(
                    __serializer,
                    unraw(stringify!($name)),
                    const { [$(stringify!($field)),*].len() },
                )?;
                $(serde::ser::SerializeStruct::serialize_field(
                    &mut __state,
                    unraw(stringify!($field)),
                    &self.$field,
                )?;)*
                serde::ser::SerializeStruct::end(__state)
            }
        }

        impl<$($parameter: $crate::__private::specta::Type,)*> $crate::__private::specta::Type
            for self::$name<$($parameter,)*>
        {
            fn definition(types: &mut $crate::__private::specta::Types) -> $crate::__private::specta::datatype::DataType {
                use $crate::__private::{specta, unraw};
                specta::datatype::Struct::named()
                    $(.field(
                        unraw(stringify!($field)),
                        $parameter::definition(types),
                    ))*
                    .build()
            }
        }
    };
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    struct User {
        name: &'static str,
        age: u32,
    }

    struct Account {
        name: String,
        password: String,
    }

    #[test]
    fn struct_input_is_evaluated_once() {
        let evaluations = Cell::new(0);
        let selection = crate::selection!(
            {
                evaluations.set(evaluations.get() + 1);
                User {
                    name: "Ada",
                    age: 37,
                }
            },
            { name, age }
        );

        assert_eq!(evaluations.get(), 1);
        assert_eq!(selection.name, "Ada");
        assert_eq!(selection.age, 37);
    }

    #[test]
    fn struct_identifier_preserves_unselected_fields() {
        let account = Account {
            name: "Ada".to_owned(),
            password: "correct horse".to_owned(),
        };
        let selection = crate::selection!(account, { name });

        assert_eq!(selection.name, "Ada");
        assert_eq!(account.password, "correct horse");
    }

    #[derive(Clone)]
    #[allow(dead_code)]
    struct Pet {
        name: &'static str,
        age: u32,
    }

    #[derive(Clone)]
    #[allow(dead_code)]
    struct Owner {
        name: &'static str,
        pets: Vec<Pet>,
    }

    fn owner() -> Owner {
        Owner {
            name: "Ada",
            pets: vec![
                Pet {
                    name: "Tux",
                    age: 2,
                },
                Pet {
                    name: "Pebble",
                    age: 4,
                },
            ],
        }
    }

    #[test]
    fn arbitrary_values() {
        let user = User {
            name: "Ada",
            age: 37,
        };
        let selection = crate::selection!(user, {
            __typename: "User",
            name,
        });

        assert_eq!(selection.__typename, "User");
        assert_eq!(selection.name, "Ada");
    }

    #[test]
    fn arbitrary_values_accept_expressions() {
        let user = User {
            name: "Ada",
            age: 37,
        };
        let selection = crate::selection!(user, {
            label: format!("{} ({})", user.name, user.age),
            is_adult: user.age >= 18,
            next_age: user.age + 1,
            name,
        });

        assert_eq!(selection.label, "Ada (37)");
        assert!(selection.is_adult);
        assert_eq!(selection.next_age, 38);
        assert_eq!(selection.name, "Ada");
    }

    #[test]
    fn arbitrary_values_accept_struct_literals() {
        #[derive(serde::Serialize, specta::Type)]
        struct Meta {
            kind: &'static str,
        }

        let selection = crate::selection!(owner(), {
            meta: Meta { kind: "owner" },
            name,
        });

        assert_eq!(selection.meta.kind, "owner");
        assert_eq!(selection.name, "Ada");
    }

    #[test]
    fn nested_struct() {
        let pet = Pet {
            name: "Tux",
            age: 2,
        };
        let selection = crate::selection!(pet, {
            name,
            kind: "linux",
        });

        assert_eq!(selection.name, "Tux");
        assert_eq!(selection.kind, "linux");
    }

    #[test]
    fn nested_list() {
        let selection = crate::selection!(owner(), {
            name,
            pets: [{ name, age }],
        });

        assert_eq!(selection.name, "Ada");
        assert_eq!(selection.pets.len(), 2);
        assert_eq!(selection.pets[0].name, "Tux");
        assert_eq!(selection.pets[0].age, 2);
        assert_eq!(selection.pets[1].name, "Pebble");
        assert_eq!(selection.pets[1].age, 4);
    }

    #[test]
    fn nested_nested() {
        #[allow(dead_code)]
        struct Address {
            city: &'static str,
            country: &'static str,
        }

        struct WithAddress {
            name: &'static str,
            address: Address,
        }

        let value = WithAddress {
            name: "Ada",
            address: Address {
                city: "London",
                country: "UK",
            },
        };
        let selection = crate::selection!(value, {
            name,
            address: {
                city,
                __typename: "Address",
            },
        });

        assert_eq!(selection.name, "Ada");
        assert_eq!(selection.address.city, "London");
        assert_eq!(selection.address.__typename, "Address");
    }

    #[test]
    fn list_of_nested_values() {
        let selection = crate::selection!([owner()], [{
            __typename: "Owner",
            pets: [{ name }],
        }]);

        assert_eq!(selection.len(), 1);
        assert_eq!(selection[0].__typename, "Owner");
        assert_eq!(selection[0].pets[0].name, "Tux");
    }

    #[test]
    fn named_selection_with_trailing_comma() {
        let selection = crate::selection!(owner(), {
            name,
            pets: [{ name }],
        } as OwnerSelection);

        assert_eq!(selection.name, "Ada");
        assert_eq!(selection.pets[0].name, "Tux");
    }

    #[test]
    fn fields_may_omit_the_trailing_comma() {
        let owner = owner();
        let selection = crate::selection!(owner, {
            name,
            pets: [{ name }]
        });
        assert_eq!(selection.pets[0].name, "Tux");

        let selection = crate::selection!(owner, {
            name,
            __typename: "Owner"
        });
        assert_eq!(selection.__typename, "Owner");

        #[allow(dead_code)]
        struct Address {
            city: &'static str,
            country: &'static str,
        }

        #[allow(dead_code)]
        struct WithAddress {
            name: &'static str,
            address: Address,
        }

        let value = WithAddress {
            name: "Ada",
            address: Address {
                city: "London",
                country: "UK",
            },
        };
        let selection = crate::selection!(value, {
            address: { city }
        });
        assert_eq!(selection.address.city, "London");
    }

    #[test]
    fn deeply_nested_lists() {
        #[allow(dead_code)]
        struct Toy {
            name: &'static str,
        }

        #[allow(dead_code)]
        struct Pet {
            name: &'static str,
            toys: Vec<Toy>,
        }

        #[allow(dead_code)]
        struct Owner {
            name: &'static str,
            pets: Vec<Pet>,
        }

        let owner = Owner {
            name: "Ada",
            pets: vec![Pet {
                name: "Tux",
                toys: vec![Toy { name: "Ball" }, Toy { name: "Rope" }],
            }],
        };
        let selection = crate::selection!(owner, {
            __typename: "Owner",
            pets: [{
                __typename: "Pet",
                name,
                toys: [{ name }],
            }],
        });

        assert_eq!(selection.__typename, "Owner");
        assert_eq!(selection.pets[0].__typename, "Pet");
        assert_eq!(selection.pets[0].name, "Tux");
        assert_eq!(selection.pets[0].toys[0].name, "Ball");
        assert_eq!(selection.pets[0].toys[1].name, "Rope");
    }

    #[test]
    fn raw_identifier_fields_are_unraw_ed() {
        #[allow(dead_code)]
        struct Keywords {
            r#type: &'static str,
            r#match: u32,
        }

        let value = Keywords {
            r#type: "user",
            r#match: 1,
        };
        let selection = crate::selection!(value, { r#type, r#match });

        assert_eq!(
            serde_json::to_value(&selection).expect("selection should serialize"),
            serde_json::json!({ "type": "user", "match": 1 })
        );

        let mut types = specta::Types::default();
        fn datatype_of<T: specta::Type>(
            _: &T,
            types: &mut specta::Types,
        ) -> specta::datatype::DataType {
            T::definition(types)
        }
        fn field_names(datatype: &specta::datatype::DataType) -> Vec<&str> {
            match datatype {
                specta::datatype::DataType::Struct(struct_ty) => match &struct_ty.fields {
                    specta::datatype::Fields::Named(fields) => fields
                        .fields
                        .iter()
                        .map(|(name, _)| name.as_ref())
                        .collect(),
                    _ => Vec::new(),
                },
                _ => Vec::new(),
            }
        }

        let datatype = datatype_of(&selection, &mut types);
        assert_eq!(field_names(&datatype), ["type", "match"]);
    }

    #[test]
    fn field_labels_cannot_shadow_record_or_serializer_types() {
        use specta::{
            Type, Types,
            datatype::{DataType, Primitive, Struct},
        };

        fn reflected<T: Type>(_: &T) -> DataType {
            T::definition(&mut Types::default())
        }

        #[expect(
            non_snake_case,
            reason = "the field must be named `__S` to exercise the serializer parameter collision"
        )]
        let selected = crate::selection!(owner(), {
            name,
            __S: 17_u8,
            r#type: true,
            pets: [{ name, age }],
        } as name);
        assert_eq!(
            serde_json::to_value(&selected).expect("serialized fields"),
            serde_json::json!({
                "name": "Ada",
                "__S": 17,
                "type": true,
                "pets": [{"name": "Tux", "age": 2}, {"name": "Pebble", "age": 4}],
            })
        );
        assert_eq!(
            reflected(&selected),
            Struct::named()
                .field("name", DataType::Primitive(Primitive::str))
                .field("__S", DataType::Primitive(Primitive::u8))
                .field("type", DataType::Primitive(Primitive::bool))
                .field("pets", reflected(&selected.pets))
                .build()
        );
        let nested = crate::selection!(owner(), { pets: [{ name }] } as pets);
        assert_eq!(nested.pets[0].name, "Tux");
        let bare = crate::selection!(owner(), { name } as name);
        assert_eq!(bare.name, selected.name);
    }

    #[test]
    fn fields_named_serde_and_specta_do_not_collide() {
        #[allow(dead_code)]
        struct Inner {
            serde: &'static str,
            specta: &'static str,
        }

        #[allow(dead_code)]
        struct Outer {
            serde: Inner,
            specta: Inner,
        }

        let value = Outer {
            serde: Inner {
                serde: "a",
                specta: "b",
            },
            specta: Inner {
                serde: "c",
                specta: "d",
            },
        };
        let selection = crate::selection!(value, {
            serde: { serde },
            specta: { specta },
        });

        assert_eq!(selection.serde.serde, "a");
        assert_eq!(selection.specta.specta, "d");
    }

    #[test]
    fn serializes_values_and_nested_fields() {
        let selection = crate::selection!(owner(), {
            __typename: "Owner",
            pets: [{ name }],
        });

        assert_eq!(
            serde_json::to_value(&selection).expect("selection should serialize"),
            serde_json::json!({
                "__typename": "Owner",
                "pets": [{ "name": "Tux" }, { "name": "Pebble" }],
            })
        );
    }
}
