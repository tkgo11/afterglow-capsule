use serde::{Deserialize, Deserializer, Serialize, de::DeserializeOwned};

use crate::{SchemaError, Validate};

pub const READER_VERSION: u16 = 1;
pub const MAX_JSON_BYTES: usize = 16 * 1024 * 1024;

pub fn check_version(
    format_name: &str,
    expected_name: &str,
    format_version: u16,
    minimum_reader_version: u16,
) -> Result<(), SchemaError> {
    crate::nonempty(format_name, "format name")?;
    if format_name != expected_name {
        return Err(SchemaError::Format(format_name.to_owned()));
    }
    if format_version != 1 {
        return Err(SchemaError::Version(format_version));
    }
    if minimum_reader_version == 0 {
        return Err(SchemaError::Invalid("minimum reader version"));
    }
    if minimum_reader_version > READER_VERSION {
        return Err(SchemaError::Reader {
            required: minimum_reader_version,
            current: READER_VERSION,
        });
    }
    Ok(())
}

/// Builder documents use an explicit envelope. Capsule manifests have their own
/// top-level shape matching SPEC.md §15.
///
/// ```compile_fail
/// use ag_schema::{Document, Terminology};
///
/// let _ = Document {
///     format_name: String::new(),
///     format_version: 0,
///     minimum_reader_version: 0,
///     data: Terminology::default(),
/// };
/// ```
#[derive(Clone, Debug, PartialEq, Serialize)]
#[non_exhaustive]
pub struct Document<T> {
    pub format_name: String,
    pub format_version: u16,
    pub minimum_reader_version: u16,
    pub data: T,
}

#[derive(Deserialize)]
struct DocumentWire<T> {
    format_name: String,
    format_version: u16,
    minimum_reader_version: u16,
    data: T,
}

impl<T: Validate> DocumentWire<T> {
    fn validate_as(self, expected_name: Option<&str>) -> Result<Document<T>, SchemaError> {
        check_version(
            &self.format_name,
            expected_name.unwrap_or(&self.format_name),
            self.format_version,
            self.minimum_reader_version,
        )?;
        self.data.validate()?;
        Ok(Document {
            format_name: self.format_name,
            format_version: self.format_version,
            minimum_reader_version: self.minimum_reader_version,
            data: self.data,
        })
    }
}

impl<'de, T: Validate + Deserialize<'de>> Deserialize<'de> for Document<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        DocumentWire::deserialize(deserializer)?
            .validate_as(None)
            .map_err(serde::de::Error::custom)
    }
}

impl<T: Validate> Document<T> {
    pub fn new(format_name: &str, data: T) -> Result<Self, SchemaError> {
        crate::nonempty(format_name, "format name")?;
        data.validate()?;
        Ok(Self {
            format_name: format_name.to_owned(),
            format_version: 1,
            minimum_reader_version: READER_VERSION,
            data,
        })
    }

    pub fn validate_as(&self, expected_name: &str) -> Result<(), SchemaError> {
        check_version(
            &self.format_name,
            expected_name,
            self.format_version,
            self.minimum_reader_version,
        )?;
        self.data.validate()
    }
}

impl<T: Validate + Serialize + DeserializeOwned> Document<T> {
    pub fn from_json(bytes: &[u8], expected_name: &str) -> Result<Self, SchemaError> {
        bounded_json::<DocumentWire<T>>(bytes)?.validate_as(Some(expected_name))
    }

    pub fn to_json(&self, expected_name: &str) -> Result<Vec<u8>, SchemaError> {
        self.validate_as(expected_name)?;
        let bytes = serde_json::to_vec(self)?;
        if bytes.len() > MAX_JSON_BYTES {
            return Err(SchemaError::TooLarge(MAX_JSON_BYTES));
        }
        Ok(bytes)
    }
}

pub fn bounded_json<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, SchemaError> {
    if bytes.len() > MAX_JSON_BYTES {
        return Err(SchemaError::TooLarge(MAX_JSON_BYTES));
    }
    // serde_json's default recursion limit remains enabled.
    Ok(serde_json::from_slice(bytes)?)
}
