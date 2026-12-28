use std::fmt;

use super::DataType;
use crate::{Type, Types};

/// Keep the Rust spelling, reflected value, and feature availability together.
macro_rules! primitives {
    ($($(#[$gate:meta])* $rust:ident),+ $(,)?) => {
        /// Rust built-in primitive type.
        ///
        /// Each variant has the same name as its Rust type. Exporters can match the variant directly and use [`Display`](std::fmt::Display) or [`Debug`](std::fmt::Debug) for the source spelling.
        ///
        /// ```rust
        /// use specta::{Types, datatype::{DataType, Primitive}};
        ///
        /// let ty = Types::default().define::<u32>();
        /// assert!(matches!(ty, DataType::Primitive(Primitive::u32)));
        /// assert_eq!(Primitive::u32.to_string(), "u32");
        /// ```
        ///
        /// The enum can describe [`Primitive::f16`] and [`Primitive::f128`] on stable Rust. Reflecting the corresponding Rust types through [`Type`] requires a nightly compiler.
        #[allow(non_camel_case_types)]
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum Primitive {
            $(
                #[doc = concat!("The [`", stringify!($rust), "`] primitive.")]
                $rust,
            )+
        }

        impl Primitive {
            /// Source spelling shared by diagnostics and recursive type paths.
            pub(super) const fn spelling(self) -> &'static str {
                match self {
                    $(Self::$rust => stringify!($rust),)+
                }
            }
        }

        impl fmt::Display for Primitive {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str(self.spelling())
            }
        }

        $(
            $(#[$gate])*
            impl Type for $rust {
                fn definition(_: &mut Types) -> DataType {
                    DataType::Primitive(Primitive::$rust)
                }
            }
        )+
    };
}

primitives! {
    i8, i16, i32, i64, i128, isize,
    u8, u16, u32, u64, u128, usize,
    #[cfg(is_nightly)]
    #[cfg_attr(docsrs, doc(cfg(is_nightly)))]
    f16,
    f32, f64,
    #[cfg(is_nightly)]
    #[cfg_attr(docsrs, doc(cfg(is_nightly)))]
    f128,
    bool, char, str,
}

impl From<Primitive> for DataType {
    fn from(t: Primitive) -> Self {
        Self::Primitive(t)
    }
}
