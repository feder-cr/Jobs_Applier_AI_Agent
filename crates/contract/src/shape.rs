//! One declaration for each shape gives its JSON, its limits (garde) and its JSON Schema (schemars, which reads the same
//! limits). The fields are written as TypeScript has them, because three things differ in JSON that `Option` alone mixes up:
//!
//! | Written | In Rust | In JSON |
//! |---|---|---|
//! | `city: String` | `String` | has to be there |
//! | `city: String \| null` | `Option<String>` | has to be there, and is `null` for nothing |
//! | `city?: String` | `Option<String>` | is left out for nothing, and `null` is refused |
//! | `city?: String \| null` | `Option<Option<String>>` | `None` is left out, `Some(None)` is `null` |

use schemars::Schema;
use serde::{Deserialize, Deserializer};
use serde_json::Value;

macro_rules! shape {
    ($($(#[$about:meta])* $name:ident { $($fields:tt)* })*) => {
        $($crate::shape::fields! { ($(#[$about])*) $name { } $($fields)* })*
    };
}

/// Turns the fields into Rust's one by one. What is done stands in the braces.
macro_rules! fields {
    ($about:tt $name:ident { $($done:tt)* }
        $(#[$meta:meta])* $field:ident ? : $type:ty | null $(, $($rest:tt)*)?) => {
        $crate::shape::fields! { $about $name { $($done)*
            $(#[$meta])*
            #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "crate::shape::given")]
            #[schemars(description = "")]
            pub $field: Option<Option<$type>>,
        } $($($rest)*)? }
    };
    ($about:tt $name:ident { $($done:tt)* }
        $(#[$meta:meta])* $field:ident ? : $type:ty $(, $($rest:tt)*)?) => {
        $crate::shape::fields! { $about $name { $($done)*
            $(#[$meta])*
            #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "crate::shape::given")]
            #[schemars(description = "", transform = crate::shape::never_null)]
            pub $field: Option<$type>,
        } $($($rest)*)? }
    };
    ($about:tt $name:ident { $($done:tt)* }
        $(#[$meta:meta])* $field:ident : $type:ty | null $(, $($rest:tt)*)?) => {
        $crate::shape::fields! { $about $name { $($done)*
            $(#[$meta])*
            #[serde(deserialize_with = "crate::shape::or_null")]
            #[schemars(description = "")]
            pub $field: Option<$type>,
        } $($($rest)*)? }
    };
    ($about:tt $name:ident { $($done:tt)* }
        $(#[$meta:meta])* $field:ident : $type:ty $(, $($rest:tt)*)?) => {
        $crate::shape::fields! { $about $name { $($done)*
            $(#[$meta])*
            #[schemars(description = "")]
            pub $field: $type,
        } $($($rest)*)? }
    };
    (($(#[$about:meta])*) $name:ident { $($done:tt)* }) => {
        $(#[$about])*
        #[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, garde::Validate, schemars::JsonSchema)]
        #[garde(allow_unvalidated)]
        #[serde(rename_all = "camelCase")]
        #[schemars(description = "")]
        pub struct $name { $($done)* }
    };
}

/// One of a few names, written in snake_case.
macro_rules! names {
    ($($(#[$about:meta])* $name:ident { $($(#[$meta:meta])* $one:ident),* $(,)? })*) => { $(
        $(#[$about])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
        #[serde(rename_all = "snake_case")]
        #[schemars(description = "")]
        pub enum $name { $($(#[$meta])* $one),* }

        impl $name {
            /// All of them, in the order they are shown.
            pub const ALL: &[Self] = &[$(Self::$one),*];
        }
    )* };
}

pub(crate) use {fields, names, shape};

/// A field that may be left out: what is there has to fit, so `null` is refused where the shape does not name it.
pub(crate) fn given<'de, T: Deserialize<'de>, D: Deserializer<'de>>(from: D) -> Result<Option<T>, D::Error> {
    T::deserialize(from).map(Some)
}

/// A field that may be `null` and may not be left out: serde takes a missing `Option` for `None` only without this.
pub(crate) fn or_null<'de, T: Deserialize<'de>, D: Deserializer<'de>>(from: D) -> Result<Option<T>, D::Error> {
    Option::deserialize(from)
}

/// The JSON Schema of a field that may be left out. schemars reads `Option` as "or null", which would be refused.
pub(crate) fn never_null(schema: &mut Schema) {
    let Some(fields) = schema.as_object_mut() else { return };
    if let Some(Value::Array(kinds)) = fields.get_mut("type") {
        kinds.retain(|kind| kind != "null");
        if let [only] = kinds.as_mut_slice() {
            let only = only.take();
            fields.insert("type".into(), only);
        }
    }
    if let Some(Value::Array(names)) = fields.get_mut("enum") {
        names.retain(|name| !name.is_null());
    }
    if fields.get("default").is_some_and(Value::is_null) {
        fields.remove("default");
    }
    if let Some(Value::Array(ways)) = fields.get_mut("anyOf") {
        ways.retain(|way| way["type"] != "null");
        if let [Value::Object(only)] = ways.as_mut_slice() {
            let only = std::mem::take(only);
            fields.remove("anyOf");
            fields.extend(only);
        }
    }
}
