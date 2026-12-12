use std::fmt;

use ag_schema::{Document, FieldValues, RequestedRelease};
use serde::{Deserialize, Deserializer, de};

pub(super) fn contributor_fields<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<FieldValues, D::Error> {
    struct FieldsVisitor;

    impl<'de> de::Visitor<'de> for FieldsVisitor {
        type Value = FieldValues;

        fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            formatter.write_str("contributor fields with unique IDs")
        }

        fn visit_map<M: de::MapAccess<'de>>(self, mut map: M) -> Result<FieldValues, M::Error> {
            let mut fields = FieldValues::new();
            while let Some((id, value)) = map.next_entry()? {
                if fields.insert(id, value).is_some() {
                    return Err(de::Error::custom("duplicate contributor field ID"));
                }
            }
            Ok(fields)
        }
    }

    deserializer.deserialize_map(FieldsVisitor)
}

pub(super) fn editable_release<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Document<RequestedRelease>, D::Error> {
    let document = Document::<EditableRelease>::deserialize(deserializer)?;
    Ok(Document {
        format_name: document.format_name,
        format_version: document.format_version,
        minimum_reader_version: document.minimum_reader_version,
        data: document.data.0,
    })
}

struct EditableRelease(RequestedRelease);

impl<'de> Deserialize<'de> for EditableRelease {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct ReleaseVisitor;

        impl<'de> de::Visitor<'de> for ReleaseVisitor {
            type Value = RequestedRelease;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("an editable release")
            }

            fn visit_map<M: de::MapAccess<'de>>(self, map: M) -> Result<Self::Value, M::Error> {
                RequestedRelease::deserialize(de::value::MapAccessDeserializer::new(
                    EditableReleaseFields(map),
                ))
            }

            fn visit_seq<S: de::SeqAccess<'de>>(self, seq: S) -> Result<Self::Value, S::Error> {
                RequestedRelease::deserialize(de::value::SeqAccessDeserializer::new(seq))
            }
        }

        deserializer
            .deserialize_struct(
                "RequestedRelease",
                &["utc", "timezone", "timelock_profile"],
                ReleaseVisitor,
            )
            .map(Self)
    }
}

/// Keep Serde's handling of ordinary release fields and reserve the build-time round.
struct EditableReleaseFields<M>(M);

impl<'de, M: de::MapAccess<'de>> de::MapAccess<'de> for EditableReleaseFields<M> {
    type Error = M::Error;

    fn next_key_seed<K: de::DeserializeSeed<'de>>(
        &mut self,
        seed: K,
    ) -> Result<Option<K::Value>, Self::Error> {
        let Some(key) = self.0.next_key::<String>()? else {
            return Ok(None);
        };
        if key == "target_round" {
            return Err(de::Error::custom("target_round is reserved for builds"));
        }
        seed.deserialize(de::value::StringDeserializer::new(key))
            .map(Some)
    }

    fn next_value_seed<V: de::DeserializeSeed<'de>>(
        &mut self,
        seed: V,
    ) -> Result<V::Value, Self::Error> {
        self.0.next_value_seed(seed)
    }
}
