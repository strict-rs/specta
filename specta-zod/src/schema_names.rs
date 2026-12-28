/// Names the runtime values that accompany TypeScript declarations.
///
/// A concrete type exports a schema constant. A generic type exports a factory that takes a schema for each type parameter. [`Zod::schema_names`](crate::Zod::schema_names) applies the same rule to declarations, references, and namespace reexports.
///
/// | Policy | Constant for `UserProfile` | Factory for `Page<T>` |
/// | --- | --- | --- |
/// | [`AfterType`](Self::AfterType) | `UserProfileSchema` | `PageSchema` |
/// | [`ByDeclaration`](Self::ByDeclaration) | `USER_PROFILE_SCHEMA` | `pageSchema` |
///
/// The layout determines the name before this rule runs. For example, [`ModulePrefixedName`](crate::Layout::ModulePrefixedName) includes the module path in the input name.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SchemaNames {
    /// Every schema has the name of its type followed by `Schema`, such as `UserProfileSchema`.
    #[default]
    AfterType,
    /// Uppercase the words of a constant name and lowercase the first character of a factory name.
    ///
    /// `UserProfile` and `User_Profile` both produce `USER_PROFILE_SCHEMA`. If they share an output scope, export fails with both declaration locations. Choose separate modules or use [`AfterType`](Self::AfterType) to retain both spellings.
    ByDeclaration,
}

impl SchemaNames {
    /// Compute the binding for a non-generic type given its exported name.
    ///
    /// ```rust
    /// use specta_zod::SchemaNames;
    ///
    /// let names = SchemaNames::ByDeclaration;
    /// assert_eq!(names.constant("HTTPServer"), "HTTP_SERVER_SCHEMA");
    /// assert_eq!(names.constant("_2DPoint"), "_2_D_POINT_SCHEMA");
    /// ```
    pub fn constant(self, type_name: &str) -> String {
        match self {
            Self::AfterType => format!("{type_name}Schema"),
            Self::ByDeclaration => {
                let mut name = capital_words(type_name);
                if !name.is_empty() {
                    name.push('_');
                }
                name.push_str("SCHEMA");
                name
            }
        }
    }

    /// Compute the factory name from the exported name without its type parameters.
    ///
    /// [`ByDeclaration`](Self::ByDeclaration) preserves the rest of the name, including underscores and consecutive capitals.
    ///
    /// ```rust
    /// use specta_zod::SchemaNames;
    ///
    /// assert_eq!(SchemaNames::ByDeclaration.function("HTTPResponse"), "hTTPResponseSchema");
    /// ```
    pub fn function(self, type_name: &str) -> String {
        match self {
            Self::AfterType => format!("{type_name}Schema"),
            Self::ByDeclaration => {
                let mut chars = type_name.chars();
                let mut name =
                    String::with_capacity(type_name.len().saturating_add("Schema".len()));
                if let Some(first) = chars.next() {
                    name.extend(first.to_lowercase());
                }
                name.push_str(chars.as_str());
                name.push_str("Schema");
                name
            }
        }
    }
}

/// Writes the words of `name` in capital letters and joins them with underscores.
///
/// Split at underscores, before a capital that follows a lowercase letter or digit, and before the last capital of an acronym. In `HTTPServer`, the lowercase `e` marks `S` as the start of the next word. Keep one leading underscore when dropping it would leave a digit at the start of the identifier.
fn capital_words(name: &str) -> String {
    let mut words = String::with_capacity(name.len());
    let mut previous = None;
    let mut between_words = false;
    let mut chars = name.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '_' {
            between_words = true;
        } else {
            let follows_word = previous.is_some_and(|before: char| {
                before.is_lowercase()
                    || before.is_numeric()
                    || (before.is_uppercase()
                        && chars.peek().copied().is_some_and(char::is_lowercase))
            });
            if (words.is_empty() && ch.is_numeric())
                || (!words.is_empty() && (between_words || (ch.is_uppercase() && follows_word)))
            {
                words.push('_');
            }
            between_words = false;
            words.extend(ch.to_uppercase());
        }
        previous = Some(ch);
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn after_type_appends_schema_to_the_type_name() {
        for name in ["UserProfile", "HTTPServer", "foo_Bar"] {
            assert_eq!(
                SchemaNames::AfterType.constant(name),
                format!("{name}Schema")
            );
            assert_eq!(
                SchemaNames::AfterType.function(name),
                format!("{name}Schema")
            );
        }
    }

    #[test]
    fn by_declaration_writes_a_constant_in_capital_words() {
        for (name, constant) in [
            ("UserProfile", "USER_PROFILE_SCHEMA"),
            ("User", "USER_SCHEMA"),
            ("HTTPServer", "HTTP_SERVER_SCHEMA"),
            ("Ipv4Address", "IPV4_ADDRESS_SCHEMA"),
            ("User2FA", "USER2_FA_SCHEMA"),
            ("_2DPoint", "_2_D_POINT_SCHEMA"),
            ("foo_type_Thing", "FOO_TYPE_THING_SCHEMA"),
            ("_Hidden__Name_", "HIDDEN_NAME_SCHEMA"),
            ("\u{c9}tatCivil", "\u{c9}TAT_CIVIL_SCHEMA"),
            ("__", "SCHEMA"),
        ] {
            assert_eq!(SchemaNames::ByDeclaration.constant(name), constant);
        }
    }

    #[test]
    fn by_declaration_writes_a_function_with_a_small_first_letter() {
        for (name, function) in [
            ("UserProfile", "userProfileSchema"),
            ("HTTPServer", "hTTPServerSchema"),
            ("foo_Bar", "foo_BarSchema"),
            ("\u{c9}tat", "\u{e9}tatSchema"),
        ] {
            assert_eq!(SchemaNames::ByDeclaration.function(name), function);
        }
    }

    #[test]
    fn by_declaration_gives_two_spellings_of_the_same_words_one_constant() {
        assert_eq!(
            SchemaNames::ByDeclaration.constant("UserProfile"),
            SchemaNames::ByDeclaration.constant("User_Profile")
        );
        assert_ne!(
            SchemaNames::ByDeclaration.function("UserProfile"),
            SchemaNames::ByDeclaration.function("User_Profile")
        );
    }
}
