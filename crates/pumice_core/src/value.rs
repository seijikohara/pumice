//! The values of hidden settings.

use std::fmt;

use serde::{Deserialize, Serialize};

/// A value in the user defaults.
///
/// The types stay as they are, so a restored value is the same as before. A user
/// can store the text "YES" where an app expects a Boolean value.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Value {
    /// A Boolean value.
    Boolean(bool),
    /// A whole number.
    Integer(i64),
    /// A number with a fraction.
    Real(f64),
    /// A text.
    Text(String),
    /// Another type, as a part of an XML property list.
    Other(String),
}

impl Value {
    /// Reads the value as macOS does for a switch.
    pub fn as_switch(&self) -> Option<bool> {
        match self {
            Self::Boolean(is_on) => Some(*is_on),
            Self::Integer(number) => Some(*number != 0),
            Self::Real(number) => Some(*number != 0.0),
            Self::Text(text) => match text.to_ascii_lowercase().as_str() {
                "yes" | "true" | "1" => Some(true),
                "no" | "false" | "0" => Some(false),
                _ => None,
            },
            Self::Other(_) => None,
        }
    }

    /// Returns whether both values have the same effect. The types can differ,
    /// because macOS converts numbers.
    pub fn is_equivalent(&self, other: &Self) -> bool {
        match (self.as_number(), other.as_number()) {
            (Some(a), Some(b)) => (a - b).abs() < f64::from(f32::EPSILON),
            _ => self == other,
        }
    }

    fn as_number(&self) -> Option<f64> {
        match self {
            Self::Boolean(is_on) => Some(f64::from(u8::from(*is_on))),
            Self::Integer(number) => Some(*number as f64),
            Self::Real(number) => Some(*number),
            Self::Text(_) | Self::Other(_) => None,
        }
    }

    /// Returns the arguments that `defaults write` needs after the key.
    pub fn arguments(&self) -> Vec<String> {
        let typed = |option: &str, value: String| vec![option.to_owned(), value];
        match self {
            Self::Boolean(is_on) => typed("-bool", is_on.to_string()),
            Self::Integer(number) => typed("-int", number.to_string()),
            // `-float` stores 32 bits. The XML text keeps the other numbers exact.
            Self::Real(number) if f64::from(*number as f32) == *number => {
                typed("-float", number.to_string())
            }
            Self::Real(number) => vec![format!("<real>{number}</real>")],
            Self::Text(text) => typed("-string", text.clone()),
            Self::Other(xml) => vec![xml.clone()],
        }
    }
}

impl From<&plist::Value> for Value {
    fn from(value: &plist::Value) -> Self {
        match value {
            plist::Value::Boolean(is_on) => Self::Boolean(*is_on),
            plist::Value::Real(number) => Self::Real(*number),
            plist::Value::String(text) => Self::Text(text.clone()),
            plist::Value::Integer(number) => match number.as_signed() {
                Some(number) => Self::Integer(number),
                None => Self::Other(xml_fragment(value)),
            },
            _ => Self::Other(xml_fragment(value)),
        }
    }
}

/// Returns the XML of a value without the header of the property list.
fn xml_fragment(value: &plist::Value) -> String {
    let mut xml = Vec::new();
    if let Err(error) = value.to_writer_xml(&mut xml) {
        log::error!("A value has no XML form: {error}");
        return String::new();
    }
    let xml = String::from_utf8_lossy(&xml);
    let start = xml
        .find("<plist")
        .and_then(|start| Some(start + xml[start..].find('>')? + 1))
        .unwrap_or(0);
    let end = xml.rfind("</plist>").unwrap_or(xml.len());
    xml[start..end].trim().to_owned()
}

impl fmt::Display for Value {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Boolean(true) => formatter.write_str("on"),
            Self::Boolean(false) => formatter.write_str("off"),
            Self::Integer(number) => number.fmt(formatter),
            Self::Real(number) => number.fmt(formatter),
            Self::Text(text) | Self::Other(text) => formatter.write_str(text),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_of_different_types_are_equivalent() {
        assert!(Value::Boolean(true).is_equivalent(&Value::Integer(1)));
        assert!(Value::Real(0.200_000_002_980_232_24).is_equivalent(&Value::Real(0.2)));
        assert!(!Value::Real(0.25).is_equivalent(&Value::Real(0.2)));
        assert!(!Value::Text("1".into()).is_equivalent(&Value::Integer(1)));
        assert!(Value::Text("png".into()).is_equivalent(&Value::Text("png".into())));
    }

    #[test]
    fn a_switch_accepts_the_spellings_of_macos() {
        assert_eq!(Value::Text("YES".into()).as_switch(), Some(true));
        assert_eq!(Value::Text("false".into()).as_switch(), Some(false));
        assert_eq!(Value::Integer(1).as_switch(), Some(true));
        assert_eq!(Value::Text("png".into()).as_switch(), None);
    }

    #[test]
    fn other_types_become_a_part_of_a_property_list() {
        let list = plist::Value::Array(vec![1.into(), "a<b".into()]);
        let Value::Other(xml) = Value::from(&list) else {
            panic!("an array is not a simple value");
        };
        let document = format!("<plist version=\"1.0\">{xml}</plist>");
        assert_eq!(
            plist::Value::from_reader_xml(document.as_bytes()).unwrap(),
            list
        );
    }

    #[test]
    fn an_exact_number_stays_exact() {
        assert_eq!(Value::Real(0.5).arguments(), ["-float", "0.5"]);
        assert_eq!(Value::Real(0.2).arguments(), ["<real>0.2</real>"]);
    }
}
