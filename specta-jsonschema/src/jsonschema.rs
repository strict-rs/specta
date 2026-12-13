use std::{borrow::Cow, path::Path};

use serde_json::{Map, Value};
use specta::{Format, Type, Types};

use crate::{Error, SchemaVersion, render::Renderer};

/// JSON Schema exporter.
#[derive(Debug, Default, Clone)]
#[non_exhaustive]
pub struct JsonSchema {
    schema_version: SchemaVersion,
    id: Option<Cow<'static, str>>,
    title: Option<Cow<'static, str>>,
    description: Option<Cow<'static, str>>,
    comment: Option<Cow<'static, str>>,
    allow_additional_properties: bool,
    number_formats: bool,
    string_formats: bool,
}

impl JsonSchema {
    #[must_use]
    /// Construct a new exporter with default options.
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    /// Configure the JSON Schema draft version.
    pub const fn schema_version(mut self, version: SchemaVersion) -> Self {
        self.schema_version = version;
        self
    }

    /// Configure the root schema `$id` URI.
    pub fn id(mut self, id: impl Into<Cow<'static, str>>) -> Self {
        self.id = Some(id.into());
        self
    }

    /// Configure the root schema title.
    pub fn title(mut self, title: impl Into<Cow<'static, str>>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// Configure the root schema description.
    pub fn description(mut self, description: impl Into<Cow<'static, str>>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Configure a root `$comment` value.
    pub fn comment(mut self, comment: impl Into<Cow<'static, str>>) -> Self {
        self.comment = Some(comment.into());
        self
    }

    #[must_use]
    /// Allow properties not declared by named structs.
    ///
    /// By default, exported object schemas describe exact serialized shapes and
    /// set `additionalProperties` to `false`. Enable this when the schema is
    /// primarily used for deserialization compatible with Serde's default of
    /// ignoring unknown fields.
    ///
    /// This is a default, not an override: an object marked with
    /// `#[serde(deny_unknown_fields)]` stays closed either way, because Serde
    /// itself rejects the extra keys. Synthetic externally-tagged variant
    /// wrappers are also always closed, since they accept exactly one key.
    pub const fn allow_additional_properties(mut self, allow: bool) -> Self {
        self.allow_additional_properties = allow;
        self
    }

    #[must_use]
    /// Annotate numeric schemas with OpenAPI-style `format` values: `int32`
    /// for integers that fit a signed 32-bit value, `int64` for wider ones,
    /// and `float`/`double` for `f32`/`f64`.
    ///
    /// Off by default: `format` is an annotation keyword in JSON Schema, and
    /// the numeric bounds already state the exact range. Generators that map
    /// formats to language types (OpenAPI tooling in particular) can opt in.
    pub const fn number_formats(mut self, enabled: bool) -> Self {
        self.number_formats = enabled;
        self
    }

    #[must_use]
    /// Emit JSON Schema string `format` annotations for well-known named
    /// types, keyed by the same name and module-path identity that
    /// `specta_typescript::semantic`'s default rules match on:
    /// `chrono::DateTime` and `jiff::Timestamp` as `date-time`,
    /// `chrono::NaiveDate` and `jiff::civil::Date` as `date`, `url::Url` as
    /// `uri`, and `uuid::Uuid` as `uuid`. Only types whose wire form
    /// satisfies the format are listed (`chrono::NaiveDateTime` serializes
    /// without an offset, so it carries no format). Off by default so plain
    /// JSON Schema output is unchanged.
    pub const fn string_formats(mut self, enabled: bool) -> Self {
        self.string_formats = enabled;
        self
    }

    /// Export the schema document as a pretty-printed JSON string.
    pub fn export(&self, types: &Types, format: impl Format) -> Result<String, Error> {
        Ok(serde_json::to_string_pretty(
            &self.export_value(types, format)?,
        )?)
    }

    /// Export the schema document as a [`serde_json::Value`].
    pub fn export_value(&self, types: &Types, format: impl Format) -> Result<Value, Error> {
        let (definitions, _) = self.render(types, &format)?;
        Ok(self.document(Map::new(), definitions))
    }

    /// Project the registered roots against the same graph used to render definitions.
    fn render(
        &self,
        types: &Types,
        format: &impl Format,
    ) -> Result<(Map<String, Value>, Vec<Value>), Error> {
        let mapped = format
            .map_types(types)
            .map_err(|err| Error::format("type graph formatter failed", err))?;
        let mapped = mapped.as_ref();
        let roots = types
            .roots()
            .map(|root| {
                format
                    .map_type(mapped, root)
                    .map(Cow::into_owned)
                    .map_err(|err| Error::format("root type formatter failed", err))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let renderer = Renderer::new(
            self.schema_version,
            mapped,
            self.allow_additional_properties,
            self.number_formats,
            self.string_formats,
        );
        renderer.render_definitions(&roots)
    }

    /// Export `T` as the document's root schema.
    ///
    /// Unlike [`Self::export_value`], this preserves the concrete registered
    /// root itself, including anonymous collection and tuple types, while
    /// still placing named dependencies in the definitions object.
    ///
    /// # Errors
    ///
    /// Returns an error when the format or schema renderer rejects the registered type.
    pub fn export_type_value<T: Type>(&self, format: impl Format) -> Result<Value, Error> {
        let types = Types::default().register::<T>();
        let (definitions, mut roots) = self.render(&types, &format)?;
        let root_schema = roots.pop().unwrap_or(Value::Bool(true));

        let mut document = match root_schema {
            Value::Object(schema) => schema,
            schema => Map::from_iter([("allOf".to_string(), Value::Array(vec![schema]))]),
        };
        if matches!(self.schema_version, SchemaVersion::Draft7)
            && let Some(reference) = document.remove("$ref")
        {
            document.extend([(
                "allOf".to_string(),
                Value::Array(vec![Value::Object(Map::from_iter([(
                    "$ref".to_string(),
                    reference,
                )]))]),
            )]);
        }
        Ok(self.document(document, definitions))
    }

    /// Apply configured annotations and the draft-specific definitions key to a root.
    fn document(&self, mut document: Map<String, Value>, definitions: Map<String, Value>) -> Value {
        document.extend([(
            "$schema".to_string(),
            Value::String(self.schema_version.uri().to_string()),
        )]);
        let annotations = [
            ("$id", &self.id),
            ("title", &self.title),
            ("description", &self.description),
            ("$comment", &self.comment),
        ];
        document.extend(annotations.into_iter().filter_map(|(key, value)| {
            value
                .as_ref()
                .map(|text| (key.to_owned(), Value::String(text.to_string())))
        }));
        document.extend([(
            self.schema_version.definitions_key().to_string(),
            Value::Object(definitions),
        )]);
        Value::Object(document)
    }

    /// Export `T` as a pretty-printed root schema document.
    pub fn export_type<T: Type>(&self, format: impl Format) -> Result<String, Error> {
        Ok(serde_json::to_string_pretty(
            &self.export_type_value::<T>(format)?,
        )?)
    }

    /// Export the schema document as a [`serde_json::Value`] with a root `$ref` into the definitions.
    pub fn export_ref_value(
        &self,
        types: &Types,
        format: impl Format,
        definition: impl AsRef<str>,
    ) -> Result<Value, Error> {
        let mut schema = self.export_value(types, format)?;
        if let Value::Object(root) = &mut schema {
            let definition = definition.as_ref();
            let definitions = root
                .get(self.schema_version.definitions_key())
                .and_then(Value::as_object);
            if !definitions.is_some_and(|definitions| definitions.contains_key(definition)) {
                return Err(Error::MissingDefinition {
                    definition: definition.to_string(),
                });
            }
            root.extend([(
                "$ref".to_string(),
                Value::String(format!(
                    "#/{}/{}",
                    self.schema_version.definitions_key(),
                    crate::render::encode_ref_token(definition)
                )),
            )]);
        }

        Ok(schema)
    }

    /// Export the schema document as a pretty-printed JSON string with a root `$ref` into the definitions.
    pub fn export_ref(
        &self,
        types: &Types,
        format: impl Format,
        definition: impl AsRef<str>,
    ) -> Result<String, Error> {
        Ok(serde_json::to_string_pretty(
            &self.export_ref_value(types, format, definition)?,
        )?)
    }

    /// Export the schema document to a single JSON file.
    pub fn export_to(
        &self,
        path: impl AsRef<Path>,
        types: &Types,
        format: impl Format,
    ) -> Result<(), Error> {
        let path = path.as_ref();
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            std::fs::create_dir_all(parent).map_err(|source| Error::CreateDir {
                path: parent.to_path_buf(),
                source,
            })?;
        }

        std::fs::write(path, self.export(types, format)?).map_err(|source| Error::WriteFile {
            path: path.to_path_buf(),
            source,
        })?;
        Ok(())
    }
}
