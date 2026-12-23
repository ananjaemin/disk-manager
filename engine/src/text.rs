//! Sentences that can be shown in another language. The English sentence is its own key, with `{}` where
//! values go, so a translation is a list of sentence pairs and a missing one still reads well.

use serde::{Deserialize, Deserializer, Serialize, Serializer, ser::SerializeStruct};
use std::borrow::Cow;
use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Text {
    pub key: Cow<'static, str>,
    pub args: Vec<String>,
}

/// `say!("in use by {}", name)`
#[macro_export]
macro_rules! say {
    ($key:literal $(, $arg:expr)* $(,)?) => {
        $crate::text::Text { key: std::borrow::Cow::Borrowed($key), args: vec![$($arg.to_string()),*] }
    };
}

impl fmt::Display for Text {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut args = self.args.iter();
        let mut rest: &str = &self.key;
        while let Some((before, after)) = rest.split_once("{}") {
            write!(f, "{before}{}", args.next().map_or("", String::as_str))?;
            rest = after;
        }
        f.write_str(rest)
    }
}

/// A message from another program, which has no translation.
impl From<String> for Text {
    fn from(text: String) -> Text {
        Text { key: "{}".into(), args: vec![text] }
    }
}

/// `text` is for readers, `key` and `args` for translating.
impl Serialize for Text {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        let mut out = to.serialize_struct("Text", 3)?;
        out.serialize_field("text", &self.to_string())?;
        out.serialize_field("key", &self.key)?;
        out.serialize_field("args", &self.args)?;
        out.end()
    }
}

impl<'de> Deserialize<'de> for Text {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Text, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Written {
            Parts { key: String, args: Vec<String> },
            // The log of the first version holds plain sentences.
            Plain(String),
        }
        Ok(match Written::deserialize(from)? {
            Written::Parts { key, args } => Text { key: key.into(), args },
            Written::Plain(text) => text.into(),
        })
    }
}

pub fn join(list: &[Text]) -> String {
    list.iter().map(Text::to_string).collect::<Vec<_>>().join("; ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sentence_survives_a_round_trip_and_values_are_not_templates() {
        let text = say!("in use by {} and {}", "a {} b", 2);
        assert_eq!(text.to_string(), "in use by a {} b and 2");
        assert_eq!(serde_json::from_str::<Text>(&serde_json::to_string(&text).unwrap()).unwrap(), text);
        assert_eq!(serde_json::from_str::<Text>("\"old {}\"").unwrap().to_string(), "old {}");
    }
}
