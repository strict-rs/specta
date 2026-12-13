//! Field and variant renaming adapted from [Serde's casing rules](https://github.com/serde-rs/serde/blob/master/serde_derive/src/internals/case.rs), licensed by their original authors under MIT or Apache-2.0.

/// The different possible ways to change case of fields in a struct, or variants in an enum.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub(super) enum RenameRule {
    /// Rename direct children to "lowercase" style.
    LowerCase,
    /// Rename direct children to "UPPERCASE" style.
    UpperCase,
    /// Rename direct children to "PascalCase" style, as typically used for
    /// enum variants.
    PascalCase,
    /// Rename direct children to "camelCase" style.
    CamelCase,
    /// Rename direct children to "snake_case" style, as commonly used for
    /// fields.
    SnakeCase,
    /// Rename direct children to "SCREAMING_SNAKE_CASE" style, as commonly
    /// used for constants.
    ScreamingSnakeCase,
    /// Rename direct children to "kebab-case" style.
    KebabCase,
    /// Rename direct children to "SCREAMING-KEBAB-CASE" style.
    ScreamingKebabCase,
}

/// Serde changes ASCII case only. An empty string or a multibyte first scalar
/// has no initial ASCII letter to lowercase.
fn lowercase_initial(mut name: String) -> String {
    if let Some(initial) = name.get_mut(..1) {
        initial.make_ascii_lowercase();
    }
    name
}

impl RenameRule {
    /// Recognize Serde's `rename_all` and `rename_all_fields` spellings.
    pub(super) fn parse(rule: &str) -> Option<Self> {
        Some(match rule {
            "lowercase" => Self::LowerCase,
            "UPPERCASE" => Self::UpperCase,
            "PascalCase" => Self::PascalCase,
            "camelCase" => Self::CamelCase,
            "snake_case" => Self::SnakeCase,
            "SCREAMING_SNAKE_CASE" => Self::ScreamingSnakeCase,
            "kebab-case" => Self::KebabCase,
            "SCREAMING-KEBAB-CASE" => Self::ScreamingKebabCase,
            _ => return None,
        })
    }

    /// Apply a renaming rule to an enum variant, returning the version expected in the source.
    pub(super) fn apply_to_variant(self, variant: &str) -> String {
        match self {
            Self::PascalCase => variant.to_owned(),
            Self::LowerCase => variant.to_ascii_lowercase(),
            Self::UpperCase => variant.to_ascii_uppercase(),
            Self::CamelCase => lowercase_initial(variant.to_owned()),
            Self::SnakeCase => {
                let mut snake = String::new();
                for (offset, ch) in variant.char_indices() {
                    if offset > 0 && ch.is_uppercase() {
                        snake.push('_');
                    }
                    snake.push(ch.to_ascii_lowercase());
                }
                snake
            }
            Self::ScreamingSnakeCase => Self::SnakeCase
                .apply_to_variant(variant)
                .to_ascii_uppercase(),
            Self::KebabCase => Self::SnakeCase.apply_to_variant(variant).replace('_', "-"),
            Self::ScreamingKebabCase => Self::ScreamingSnakeCase
                .apply_to_variant(variant)
                .replace('_', "-"),
        }
    }

    /// Apply a renaming rule to a struct field, returning the version expected in the source.
    pub(super) fn apply_to_field(self, field: &str) -> String {
        match self {
            Self::LowerCase | Self::SnakeCase => field.to_owned(),
            Self::UpperCase => field.to_ascii_uppercase(),
            Self::PascalCase => {
                let mut pascal = String::new();
                let mut capitalize = true;
                for ch in field.chars() {
                    if ch == '_' {
                        capitalize = true;
                    } else if capitalize {
                        pascal.push(ch.to_ascii_uppercase());
                        capitalize = false;
                    } else {
                        pascal.push(ch);
                    }
                }
                pascal
            }
            Self::CamelCase => lowercase_initial(Self::PascalCase.apply_to_field(field)),
            Self::ScreamingSnakeCase => field.to_ascii_uppercase(),
            Self::KebabCase => field.replace('_', "-"),
            Self::ScreamingKebabCase => Self::ScreamingSnakeCase
                .apply_to_field(field)
                .replace('_', "-"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::RenameRule;
    use strict_test_support::{ComparisonFailure, ensure_eq};

    #[test]
    fn camel_case_preserves_complete_scalars_and_empty_names()
    -> Result<(), ComparisonFailure<[String; 6], [&'static str; 6]>> {
        let rule = RenameRule::CamelCase;
        ensure_eq(
            [
                rule.apply_to_field("user_id"),
                rule.apply_to_field("__"),
                rule.apply_to_field("\u{e9}tat_actuel"),
                rule.apply_to_variant("UserId"),
                rule.apply_to_variant(""),
                rule.apply_to_variant("\u{c9}tatActuel"),
            ],
            [
                "userId",
                "",
                "\u{e9}tatActuel",
                "userId",
                "",
                "\u{c9}tatActuel",
            ],
            "only an initial ASCII letter changes case",
        )
        .map(drop)
    }
}
