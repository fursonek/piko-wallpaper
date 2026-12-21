//! Values of the properties a wallpaper declares in its manifest.
//!
//! The manifest says which properties exist and what they may hold; the user's choices are
//! kept in the engine's configuration as plain TOML values. Everything that reads those
//! values goes through [`Property::resolve`], so a value that no longer fits its declaration
//! (the wallpaper was updated, the file was edited by hand) falls back to the default
//! instead of reaching a shader.

use crate::manifest::Property;

/// Longest text value that is stored.
const MAX_TEXT: usize = 1024;

/// A property's value, checked against its declaration.
#[derive(Debug, Clone, PartialEq)]
pub enum PropertyValue {
    Number(f64),
    /// Red, green and blue in `0.0..=1.0`, sRGB-encoded.
    Color([f32; 3]),
    Bool(bool),
    /// Index of the chosen option of a `select`.
    Choice(usize),
    Text(String),
}

/// Parses a `#rrggbb` colour.
pub fn parse_color(text: &str) -> Option<[f32; 3]> {
    let hex = text.strip_prefix('#')?;
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let channel = |at: usize| u8::from_str_radix(&hex[at..at + 2], 16).ok();
    Some([channel(0)?, channel(2)?, channel(4)?].map(|c| f32::from(c) / 255.0))
}

impl Property {
    /// The name shown to the user.
    pub fn label(&self) -> &str {
        match self {
            Self::Slider { label, .. }
            | Self::Color { label, .. }
            | Self::Bool { label, .. }
            | Self::Select { label, .. }
            | Self::Text { label, .. } => label,
        }
    }

    /// The declared default, repaired where the declaration is inconsistent: a slider default
    /// is clamped, a select falls back to its first option and a bad colour to black.
    pub fn default_value(&self) -> toml::Value {
        match self {
            Self::Slider { min, max, default, .. } => {
                toml::Value::Float(clamp(*default, *min, *max))
            }
            Self::Color { default, .. } => {
                let valid = parse_color(default).is_some();
                toml::Value::String(if valid {
                    default.to_ascii_lowercase()
                } else {
                    "#000000".into()
                })
            }
            Self::Bool { default, .. } => toml::Value::Boolean(*default),
            Self::Select { options, default, .. } => {
                let chosen =
                    if options.contains(default) { Some(default) } else { options.first() };
                toml::Value::String(chosen.cloned().unwrap_or_default())
            }
            Self::Text { default, .. } => toml::Value::String(truncated(default)),
        }
    }

    /// Checks a value someone wants to store for this property and returns it in the form it
    /// is stored in, or `None` when it is of the wrong kind. Numbers are clamped to the
    /// slider's range.
    pub fn accept(&self, value: &toml::Value) -> Option<toml::Value> {
        match (self, value) {
            (Self::Slider { min, max, .. }, toml::Value::Float(number)) if number.is_finite() => {
                Some(toml::Value::Float(clamp(*number, *min, *max)))
            }
            (Self::Slider { min, max, .. }, toml::Value::Integer(number)) => {
                Some(toml::Value::Float(clamp(*number as f64, *min, *max)))
            }
            (Self::Color { .. }, toml::Value::String(text)) => {
                parse_color(text).map(|_| toml::Value::String(text.to_ascii_lowercase()))
            }
            (Self::Bool { .. }, toml::Value::Boolean(on)) => Some(toml::Value::Boolean(*on)),
            (Self::Select { options, .. }, toml::Value::String(text)) => {
                options.contains(text).then(|| value.clone())
            }
            (Self::Text { .. }, toml::Value::String(text)) => {
                Some(toml::Value::String(truncated(text)))
            }
            _ => None,
        }
    }

    /// Like [`Property::accept`], for a value typed as text (on the command line): `1.5`,
    /// `#ff8800`, `on`, an option's name.
    pub fn accept_text(&self, text: &str) -> Option<toml::Value> {
        let value = match self {
            Self::Slider { .. } => toml::Value::Float(text.trim().parse().ok()?),
            Self::Bool { .. } => {
                toml::Value::Boolean(match text.trim().to_ascii_lowercase().as_str() {
                    "true" | "on" | "yes" | "1" => true,
                    "false" | "off" | "no" | "0" => false,
                    _ => return None,
                })
            }
            Self::Color { .. } | Self::Select { .. } | Self::Text { .. } => {
                toml::Value::String(text.to_owned())
            }
        };
        self.accept(&value)
    }

    /// The value in effect, in the form it is stored in: the stored one when it fits the
    /// declaration, the default otherwise.
    pub fn current(&self, stored: Option<&toml::Value>) -> toml::Value {
        stored.and_then(|value| self.accept(value)).unwrap_or_else(|| self.default_value())
    }

    /// The value in effect, typed (see [`Property::current`]).
    pub fn resolve(&self, stored: Option<&toml::Value>) -> PropertyValue {
        match (self, self.current(stored)) {
            (Self::Slider { .. }, toml::Value::Float(number)) => PropertyValue::Number(number),
            (Self::Color { .. }, toml::Value::String(text)) => {
                PropertyValue::Color(parse_color(&text).unwrap_or_default())
            }
            (Self::Bool { .. }, toml::Value::Boolean(on)) => PropertyValue::Bool(on),
            (Self::Select { options, .. }, toml::Value::String(text)) => PropertyValue::Choice(
                options.iter().position(|option| *option == text).unwrap_or(0),
            ),
            (_, toml::Value::String(text)) => PropertyValue::Text(text),
            // `accept` and `default_value` only produce the pairs above.
            (_, other) => PropertyValue::Text(other.to_string()),
        }
    }
}

/// `f64::clamp` that tolerates a declaration with `min > max`.
fn clamp(value: f64, min: f64, max: f64) -> f64 {
    if min <= max && !value.is_nan() { value.clamp(min, max) } else { min }
}

fn truncated(text: &str) -> String {
    text.chars().take(MAX_TEXT).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slider() -> Property {
        Property::Slider { label: "Speed".into(), min: 0.5, max: 2.0, default: 1.0, step: None }
    }

    fn select() -> Property {
        Property::Select {
            label: "Quality".into(),
            options: vec!["low".into(), "high".into()],
            default: "high".into(),
        }
    }

    #[test]
    fn sliders_clamp_and_take_integers() {
        assert_eq!(slider().accept(&toml::Value::Integer(9)), Some(toml::Value::Float(2.0)));
        assert_eq!(slider().accept(&toml::Value::Float(0.1)), Some(toml::Value::Float(0.5)));
        assert_eq!(slider().accept(&toml::Value::Float(f64::NAN)), None);
        assert_eq!(slider().accept(&toml::Value::String("fast".into())), None);
    }

    #[test]
    fn values_that_no_longer_fit_fall_back_to_the_default() {
        assert_eq!(slider().resolve(Some(&toml::Value::Boolean(true))), PropertyValue::Number(1.0));
        assert_eq!(slider().resolve(None), PropertyValue::Number(1.0));
        let gone = toml::Value::String("medium".into());
        assert_eq!(select().resolve(Some(&gone)), PropertyValue::Choice(1));
        assert_eq!(
            select().resolve(Some(&toml::Value::String("low".into()))),
            PropertyValue::Choice(0)
        );
    }

    #[test]
    fn colours_are_hex_only() {
        let color = Property::Color { label: "Tint".into(), default: "#FF8000".into() };
        assert_eq!(color.resolve(None), PropertyValue::Color([1.0, 128.0 / 255.0, 0.0]));
        assert_eq!(color.accept(&toml::Value::String("red".into())), None);
        assert_eq!(color.accept(&toml::Value::String("#12345".into())), None);
        assert_eq!(
            color.accept(&toml::Value::String("#ABCDEF".into())),
            Some(toml::Value::String("#abcdef".into()))
        );
    }

    #[test]
    fn inconsistent_declarations_get_a_usable_default() {
        let slider =
            Property::Slider { label: "S".into(), min: 0.0, max: 1.0, default: 5.0, step: None };
        assert_eq!(slider.default_value(), toml::Value::Float(1.0));
        let select =
            Property::Select { label: "Q".into(), options: vec!["a".into()], default: "z".into() };
        assert_eq!(select.default_value(), toml::Value::String("a".into()));
        let color = Property::Color { label: "C".into(), default: "blue".into() };
        assert_eq!(color.default_value(), toml::Value::String("#000000".into()));
    }

    #[test]
    fn text_from_the_command_line() {
        assert_eq!(slider().accept_text(" 1.5 "), Some(toml::Value::Float(1.5)));
        let switch = Property::Bool { label: "Rain".into(), default: false };
        assert_eq!(switch.accept_text("on"), Some(toml::Value::Boolean(true)));
        assert_eq!(switch.accept_text("maybe"), None);
        assert_eq!(select().accept_text("low"), Some(toml::Value::String("low".into())));
    }
}
