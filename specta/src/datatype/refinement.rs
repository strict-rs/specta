//! Constraints on the values of a reflected type.
//!
//! A refinement wraps its payload in a one-field newtype. Ordinary graph walkers already visit that field. This lets a formatter select a direction and lets a remapper replace the payload without teaching either operation the internal representation of every rule. The rule stays on the wrapper, so a checked exporter can reject a remap that changed the domain.

use std::{
    borrow::Cow,
    fmt,
    ops::{Bound, RangeBounds},
};

use super::{DataType, Field, Fields, NamedReferenceType, Primitive, Reference, Struct};

const ATTRIBUTE: &str = "specta:refinement";

/// A single value, for example the discriminator of a protocol message.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Literal {
    /// A boolean value, distinct from the strings `"true"` and `"false"`.
    Boolean(bool),
    /// A signed integer literal.
    Integer(i32),
    /// An exact string, including its case.
    String(Cow<'static, str>),
}

impl From<Literal> for DataType {
    fn from(value: Literal) -> Self {
        let primitive = match value {
            Literal::Boolean(_) => Primitive::bool,
            Literal::Integer(_) => Primitive::i32,
            Literal::String(_) => Primitive::str,
        };
        Self::Primitive(primitive).refined(Refinement::Literal(value))
    }
}

impl Literal {
    /// The spelling of a literal when a format uses string property names. A boolean key uses `"true"` or `"false"`, while a boolean value keeps its original type.
    pub fn property_name(&self) -> Cow<'static, str> {
        match self {
            Self::Boolean(true) => Cow::Borrowed("true"),
            Self::Boolean(false) => Cow::Borrowed("false"),
            Self::Integer(value) => Cow::Owned(value.to_string()),
            Self::String(value) => value.clone(),
        }
    }
}

/// A finite numeric bound. Equal bounds hash identically, including positive and negative zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Finite(u64);

/// A rejected bound. The original infinity or NaN is available on the error.
#[derive(Debug, Clone, Copy)]
pub struct NonFinite(pub f64);

impl fmt::Display for NonFinite {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "expected a finite bound, received {}", self.0)
    }
}

impl std::error::Error for NonFinite {}

impl TryFrom<f64> for Finite {
    type Error = NonFinite;

    fn try_from(value: f64) -> Result<Self, Self::Error> {
        if !value.is_finite() {
            return Err(NonFinite(value));
        }
        Ok(Self(if value == 0.0 { 0 } else { value.to_bits() }))
    }
}

impl From<i32> for Finite {
    fn from(value: i32) -> Self {
        Self(f64::from(value).to_bits())
    }
}

impl From<u32> for Finite {
    fn from(value: u32) -> Self {
        Self(f64::from(value).to_bits())
    }
}

impl Finite {
    /// The bound in the same precision as the supplied value.
    pub const fn get(self) -> f64 {
        f64::from_bits(self.0)
    }
}

/// How a text constraint counts a character such as `'🦀'`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LengthUnit {
    /// Four bytes for `'🦀'`, as in `str::len`.
    Utf8Bytes,
    /// One scalar for `'🦀'`, as in `str::chars().count()`.
    UnicodeScalars,
    /// Two code units for `'🦀'`, as in `str::encode_utf16().count()`.
    Utf16Units,
}

/// A domain rule attached to an existing datatype by [`DataType::refined`].
///
/// A type override describes the values at the wire boundary. The caller still supplies the serializer, constructor, or decoder that enforces the rule in Rust. A format can use different refinements for the two directions.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Refinement {
    /// Require an exact value. Use [`DataType::from`] on a [`Literal`] to infer its primitive.
    Literal(Literal),
    /// Exclude zero from an integer domain.
    NonZero,
    /// Require a finite number within the supplied bounds. Use [`Bound::Unbounded`] at both ends for a finite-only float.
    Number {
        /// The lower endpoint.
        min: Bound<Finite>,
        /// The upper endpoint.
        max: Bound<Finite>,
    },
    /// A string containing the canonical base-ten spelling of a fixed-width integer.
    ///
    /// The width and sign come from the primitive. Only zero may start with `0`, and only negative values carry a sign.
    Decimal(Primitive),
    /// Count text in the declared unit, including both endpoints.
    Text {
        /// Unit used for both limits.
        unit: LengthUnit,
        /// Minimum length.
        min: usize,
        /// Maximum length, or no upper limit.
        max: Option<usize>,
    },
    /// Require a collection length within the inclusive limits.
    Cardinality {
        /// Minimum element count.
        min: usize,
        /// Maximum element count, or no upper limit.
        max: Option<usize>,
    },
    /// Reject repeated scalar values. Two values compare by value, with both spellings of zero equal.
    ///
    /// This is an explicit wire restriction. A set can accept duplicate inputs and discard repeats during construction.
    Unique,
    /// Distinguish validated payloads that share a representation. The label adds no runtime predicate of its own.
    Brand(Cow<'static, str>),
}

impl Refinement {
    /// Preserve the rejected rule and payload when an exporter has no equivalent operation.
    pub fn unsupported(&self, subject: &DataType) -> Box<InvalidRefinement> {
        Box::new(InvalidRefinement {
            rule: self.clone(),
            subject: subject.clone(),
            issue: RefinementIssue::UnsupportedRepresentation,
        })
    }

    /// Require finite values in a Rust range. For fractional endpoints use [`Finite::try_from`] and [`Self::Number`].
    pub fn range<T: Copy + Into<Finite>>(range: impl RangeBounds<T>) -> Self {
        Self::Number {
            min: range.start_bound().map(|limit| (*limit).into()),
            max: range.end_bound().map(|limit| (*limit).into()),
        }
    }

    /// Require a finite number without further bounds.
    pub const fn finite() -> Self {
        Self::Number {
            min: Bound::Unbounded,
            max: Bound::Unbounded,
        }
    }
}

impl DataType {
    /// Restrict a wire type without hiding its payload from graph transformations.
    ///
    /// Attach the rule inside the Rust [`Type`](crate::Type) implementation or use the resulting type through a field override. Type-only exporters may only describe the underlying shape. Use a runtime exporter that supports the rule when validation is required.
    ///
    /// ```rust
    /// use specta::datatype::{DataType, LengthUnit, Literal, Primitive, Refinement};
    ///
    /// let enabled = DataType::from(Literal::Boolean(true));
    /// let priority = DataType::from(Primitive::u8).refined(Refinement::range(1..=10));
    /// let key = DataType::from(Primitive::str)
    ///     .refined(Refinement::Text { unit: LengthUnit::Utf8Bytes, min: 1, max: Some(64) })
    ///     .refined(Refinement::Brand("Key".into()));
    /// assert_ne!(enabled, DataType::Primitive(Primitive::bool));
    /// assert_ne!(priority, DataType::Primitive(Primitive::u8));
    /// assert_ne!(key, DataType::Primitive(Primitive::str));
    /// ```
    pub fn refined(self, rule: Refinement) -> Self {
        let mut wrapper = Struct::unnamed().field(Field::new(self)).build_struct();
        wrapper.attributes.insert(ATTRIBUTE, rule);
        Self::Struct(wrapper)
    }
}

/// Why a rule cannot be applied to its payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum RefinementIssue {
    /// A transformation removed or changed the newtype field.
    MissingPayload,
    /// The rule and payload describe incompatible domains.
    IncompatibleType,
    /// The interval cannot contain a value.
    EmptyRange,
    /// The decimal representation needs an integer with a fixed width.
    InvalidDecimalWidth,
    /// The exporter cannot establish scalar equality for these elements.
    UnsupportedEquality,
    /// The exporter cannot enforce this rule at this use site.
    UnsupportedRepresentation,
}

/// A failed refinement with its original rule and full payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidRefinement {
    /// The declared constraint.
    pub rule: Refinement,
    /// The subject that the rule could not validate.
    pub subject: DataType,
    /// The reason the exporter cannot enforce this rule.
    pub issue: RefinementIssue,
}

impl fmt::Display for InvalidRefinement {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let reason = match self.issue {
            RefinementIssue::MissingPayload => "the wrapper needs exactly one field",
            RefinementIssue::IncompatibleType => "the payload has an incompatible type",
            RefinementIssue::EmptyRange => "the range is empty",
            RefinementIssue::InvalidDecimalWidth => "decimal text needs a fixed-width integer",
            RefinementIssue::UnsupportedEquality => {
                "the element type has no supported scalar equality"
            }
            RefinementIssue::UnsupportedRepresentation => {
                "the exporter cannot enforce this rule here"
            }
        };
        write!(f, "cannot apply {:?} because {reason}", self.rule)
    }
}

impl std::error::Error for InvalidRefinement {}

impl Struct {
    /// Read and validate the rule after any phase selection, remapping, or generic substitution.
    ///
    /// Ordinary structs return `Ok(None)`. A checked exporter should render the returned payload recursively, then apply the rule to that value.
    ///
    /// # Errors
    ///
    /// Returns the rule and rejected subject if the wrapper or its wire domain is invalid.
    pub fn refinement(&self) -> Result<Option<(&Refinement, &DataType)>, Box<InvalidRefinement>> {
        let Some(rule) = self.attributes.get_as::<Refinement>(ATTRIBUTE) else {
            return Ok(None);
        };
        let Some(payload) = newtype(self) else {
            return Err(Box::new(InvalidRefinement {
                rule: rule.clone(),
                subject: self.clone().into(),
                issue: RefinementIssue::MissingPayload,
            }));
        };
        check_rule(rule, payload).map_err(|issue| {
            Box::new(InvalidRefinement {
                rule: rule.clone(),
                subject: payload.clone(),
                issue,
            })
        })?;
        Ok(Some((rule, payload)))
    }
}

fn newtype(st: &Struct) -> Option<&DataType> {
    let Fields::Unnamed(fields) = &st.fields else {
        return None;
    };
    let [field] = fields.fields.as_slice() else {
        return None;
    };
    field.ty.as_ref()
}

/// Follow only structural wrappers. A registry reference can be recursive or still depend on a type argument.
fn underlying(mut ty: &DataType) -> &DataType {
    loop {
        match ty {
            DataType::Struct(st) if let Some(inner) = newtype(st) => ty = inner,
            DataType::Reference(Reference::Named(r))
                if let NamedReferenceType::Inline { dt, .. } = &r.inner =>
            {
                ty = dt
            }
            _ => return ty,
        }
    }
}

fn check_rule(rule: &Refinement, payload: &DataType) -> Result<(), RefinementIssue> {
    use RefinementIssue::{EmptyRange, IncompatibleType, InvalidDecimalWidth, UnsupportedEquality};
    let ty = underlying(payload);
    match (rule, ty) {
        (Refinement::Literal(value), DataType::Primitive(p)) => {
            // A literal replaces the scalar schema. Replacing a wrapper here would silently discard its other constraints. Apply those rules outside the literal instead.
            if !matches!(payload, DataType::Primitive(_)) {
                return Err(RefinementIssue::UnsupportedRepresentation);
            }
            match (value, p) {
                (Literal::Boolean(_), Primitive::bool)
                | (Literal::Integer(_), Primitive::i32)
                | (Literal::String(_), Primitive::str) => Ok(()),
                _ => Err(IncompatibleType),
            }
        }
        (Refinement::Brand(_), _) => Ok(()),
        (Refinement::Decimal(width), DataType::Primitive(Primitive::str)) => width
            .integer_limits()
            .map(|_| ())
            .ok_or(InvalidDecimalWidth),
        (Refinement::NonZero, DataType::Primitive(p))
            if p.integer_limits().is_some() || matches!(p, Primitive::isize | Primitive::usize) =>
        {
            Ok(())
        }
        (Refinement::Number { min, max }, DataType::Primitive(p))
            if p.integer_limits().is_some()
                || matches!(
                    p,
                    Primitive::f32
                        | Primitive::f64
                        | Primitive::f16
                        | Primitive::f128
                        | Primitive::isize
                        | Primitive::usize
                ) =>
        {
            // A nonempty real interval can be empty for the declared integer width. Test integer endpoints after applying each side's inclusivity.
            if let Some((negative, positive)) = p.integer_limits()
                && let Ok(highest) = u32::try_from(positive)
            {
                let lowest = negative
                    .and_then(|limit| u32::try_from(limit).ok())
                    .map_or(0.0, |limit| -f64::from(limit));
                let lower = match min {
                    Bound::Included(value) => value.get().ceil(),
                    Bound::Excluded(value) => value.get().floor() + 1.0,
                    Bound::Unbounded => lowest,
                };
                let highest = f64::from(highest);
                let upper = match max {
                    Bound::Included(value) => value.get().floor(),
                    Bound::Excluded(value) => value.get().ceil() - 1.0,
                    Bound::Unbounded => highest,
                };
                if lower.max(lowest) > upper.min(highest) {
                    return Err(EmptyRange);
                }
            }
            match (min, max) {
                (Bound::Unbounded, _) | (_, Bound::Unbounded) => Ok(()),
                (Bound::Included(a), Bound::Included(b)) if a.get() <= b.get() => Ok(()),
                (
                    Bound::Included(a) | Bound::Excluded(a),
                    Bound::Included(b) | Bound::Excluded(b),
                ) if a.get() < b.get() => Ok(()),
                _ => Err(EmptyRange),
            }
        }
        (Refinement::Cardinality { min, max }, DataType::List(list))
            if list
                .length
                .is_some_and(|length| length < *min || max.is_some_and(|limit| length > limit)) =>
        {
            Err(EmptyRange)
        }
        (Refinement::Text { min, max, .. }, DataType::Primitive(Primitive::str))
        | (Refinement::Cardinality { min, max }, DataType::List(_)) => {
            if max.is_some_and(|limit| limit < *min) {
                Err(EmptyRange)
            } else {
                Ok(())
            }
        }
        (Refinement::Unique, DataType::List(list)) => {
            if list.has_scalar_elements() {
                Ok(())
            } else {
                Err(UnsupportedEquality)
            }
        }
        _ => Err(IncompatibleType),
    }
}

impl super::List {
    /// Check whether a validator that compares scalars by value can enforce this list's uniqueness requirement.
    ///
    /// # Errors
    ///
    /// Returns the original list if a validator would compare objects by identity or the element domain is still unknown.
    pub fn validate_scalar_equality(&self) -> Result<(), Box<InvalidRefinement>> {
        if self.unique && !self.has_scalar_elements() {
            return Err(Box::new(InvalidRefinement {
                rule: Refinement::Unique,
                subject: self.clone().into(),
                issue: RefinementIssue::UnsupportedEquality,
            }));
        }
        Ok(())
    }

    fn has_scalar_elements(&self) -> bool {
        matches!(underlying(&self.ty), DataType::Primitive(_))
    }
}

impl Primitive {
    /// The magnitudes of the most negative and most positive fixed-width integers.
    ///
    /// `None` in the first position denotes an unsigned type. Returning an unsigned magnitude represents both `i128::MIN` and `u128::MAX` exactly. Platform-sized integers have no portable width.
    pub fn integer_limits(self) -> Option<(Option<u128>, u128)> {
        Some(match self {
            Self::u8 => (None, u8::MAX.into()),
            Self::u16 => (None, u16::MAX.into()),
            Self::u32 => (None, u32::MAX.into()),
            Self::u64 => (None, u64::MAX.into()),
            Self::u128 => (None, u128::MAX),
            Self::i8 => (
                Some(i8::MIN.unsigned_abs().into()),
                i8::MAX.unsigned_abs().into(),
            ),
            Self::i16 => (
                Some(i16::MIN.unsigned_abs().into()),
                i16::MAX.unsigned_abs().into(),
            ),
            Self::i32 => (
                Some(i32::MIN.unsigned_abs().into()),
                i32::MAX.unsigned_abs().into(),
            ),
            Self::i64 => (
                Some(i64::MIN.unsigned_abs().into()),
                i64::MAX.unsigned_abs().into(),
            ),
            Self::i128 => (Some(i128::MIN.unsigned_abs()), i128::MAX.unsigned_abs()),
            _ => return None,
        })
    }
}
