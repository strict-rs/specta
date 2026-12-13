use std::fmt;

use super::DataType;
use crate::{Type, Types};

/// Keep the Rust spelling, reflected value, and feature availability together.
macro_rules! primitives {
    ($($(#[$gate:meta])* $rust:ident => $variant:ident),+ $(,)?) => {
        /// Rust built-in primitive type.
        #[derive(Clone, Copy, PartialEq, Eq, Hash)]
        pub enum Primitive {
            $(
                #[doc = concat!("The `", stringify!($rust), "` primitive.")]
                $variant,
            )+
        }

        impl fmt::Display for Primitive {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str(match *self {
                    $(Self::$variant => stringify!($rust),)+
                })
            }
        }

        $(
            $(#[$gate])*
            impl Type for $rust {
                fn definition(_: &mut Types) -> DataType {
                    DataType::Primitive(Primitive::$variant)
                }
            }
        )+
    };
}

primitives! {
    i8 => I8, i16 => I16, i32 => I32, i64 => I64, i128 => I128, isize => Isize,
    u8 => U8, u16 => U16, u32 => U32, u64 => U64, u128 => U128, usize => Usize,
    #[cfg(is_nightly)]
    #[cfg_attr(docsrs, doc(cfg(is_nightly)))]
    f16 => F16,
    f32 => F32, f64 => F64,
    #[cfg(is_nightly)]
    #[cfg_attr(docsrs, doc(cfg(is_nightly)))]
    f128 => F128,
    bool => Bool, char => Char, str => Str,
}

impl fmt::Debug for Primitive {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, formatter)
    }
}

impl From<Primitive> for DataType {
    fn from(t: Primitive) -> Self {
        Self::Primitive(t)
    }
}
