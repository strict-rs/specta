//! Types and public commands shared by the integration tests and binding generators.
//!
//! [`accounts::get`] and [`messages::get`] share a Rust name. A helper exported at the crate root would collide, and a crate-private helper would be inaccessible to the caller.

use std::{
    collections::{BTreeMap, BTreeSet},
    num::NonZeroU16,
};

use specta::{
    Type, Types,
    datatype::{
        DataType, GenericDefinition, LengthUnit, List, Literal, Map, NamedDataType, NamedReference,
        Primitive, Refinement, Struct,
    },
};

/// Build a generic item with a bound and a default that depend on the selected wire direction. The owner uses both the omitted default and an explicit argument.
pub fn directional_items(
    types: &mut Types,
    wire: DataType,
) -> (NamedReference, NamedReference, GenericDefinition) {
    let mut item = NamedDataType::new("Item");
    let parameter = GenericDefinition::new("T".into(), Some(wire.clone())).with_bound(wire.clone());
    item.generics = vec![parameter.clone()].into();
    item.ty = Some(
        Struct::named()
            .field("value", DataType::Generic(parameter.reference()))
            .build(),
    );
    let handle = types.declare(item);
    let mut owner = NamedDataType::new("Owner");
    owner.ty = Some(
        Struct::named()
            .field("item", DataType::from(handle.reference(vec![])))
            .field(
                "other",
                DataType::from(handle.reference(vec![(parameter.reference(), wire)])),
            )
            .build(),
    );
    (handle, types.declare(owner), parameter)
}

/// Only the default for `Rows` uses `K` as a property name.
#[derive(Type)]
#[specta(collect = false)]
pub struct KeyedDefault<K = bool, Rows = BTreeMap<K, String>> {
    /// A key as a value in the record.
    pub selected: K,
    /// A map unless the caller supplies a different validator.
    pub rows: Rows,
}

/// The children use the parent's second parameter as their key. The grandchildren switch back.
#[derive(Type)]
#[specta(collect = false)]
pub struct Alternating<K = bool, V = u16> {
    /// Keys of the current level.
    pub entries: BTreeMap<K, String>,
    /// A key of the next level, used as a value.
    pub next: V,
    /// The same declaration with arguments in the opposite order.
    pub children: Vec<Alternating<V, K>>,
}

/// Register the same generic key and default cases in all runtime exporters.
pub fn register_key_factories(types: &mut Types) {
    types
        .register_mut::<KeyedDefault>()
        .register_mut::<Alternating>();
}

/// Register a common wire record for the runtime exporters. The integer in `keys` and the integer in `port` have the same Rust domain and different JSON representations.
pub fn register_wire_constraints(types: &mut Types) {
    register_key_factories(types);
    let port = NonZeroU16::definition(types);
    let mut wire = NamedDataType::new("WireConstraints");
    wire.ty = Some(
        Struct::named()
            .field("active", DataType::from(Literal::Boolean(true)))
            .field("port", port.clone())
            .field("keys", DataType::Map(Map::new(port, Primitive::str.into())))
            .field(
                "ratio",
                DataType::from(Primitive::f32).refined(Refinement::range(0..=1)),
            )
            .field(
                "counter",
                DataType::from(Primitive::str).refined(Refinement::Decimal(Primitive::u64)),
            )
            .field(
                "symbol",
                DataType::from(Primitive::str).refined(Refinement::Text {
                    unit: LengthUnit::UnicodeScalars,
                    min: 1,
                    max: Some(1),
                }),
            )
            .field("labels", BTreeSet::<String>::definition(types))
            .field(
                "slots",
                DataType::from(List::new(Primitive::i8.into()))
                    .refined(Refinement::Cardinality {
                        min: 1,
                        max: Some(2),
                    })
                    .refined(Refinement::Unique),
            )
            .build(),
    );
    types.declare(wire);
}

/// Synchronous account lookup.
pub mod accounts {
    /// Check whether the account ID is nonzero.
    #[specta::specta(rename = "account")]
    pub fn get(id: u32) -> bool {
        id != 0
    }
}

/// Asynchronous message lookup.
pub mod messages {
    /// Return the caller's message with its concrete type.
    #[specta::specta(rename = "message")]
    pub async fn get<T>(body: T) -> T {
        body
    }
}
