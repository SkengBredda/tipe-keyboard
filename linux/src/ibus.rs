//! IBus's serialised objects (IBusText, IBusLookupTable, IBusProperty, ...). IBus sends
//! each as a D-Bus variant holding a struct: its type name, an empty attachments
//! dictionary, then the object's own fields.

use std::collections::HashMap;

use zbus::zvariant::{StructureBuilder, Value};

fn object(name: &'static str) -> StructureBuilder<'static> {
    StructureBuilder::new()
        .add_field(name)
        .add_field(HashMap::<String, Value<'static>>::new())
}

fn build(b: StructureBuilder<'static>) -> Value<'static> {
    Value::Structure(b.build().expect("IBus objects always have fields"))
}

pub fn text(s: &str) -> Value<'static> {
    let attrs = build(object("IBusAttrList").add_field(Vec::<Value<'static>>::new()));
    build(object("IBusText").add_field(s.to_string()).add_field(attrs))
}

/// A vertical list of clickable lines, each with a label beside it.
pub fn lookup_table(lines: &[(String, String)]) -> Value<'static> {
    let candidates: Vec<Value<'static>> = lines.iter().map(|(_, t)| text(t)).collect();
    let labels: Vec<Value<'static>> = lines.iter().map(|(l, _)| text(l)).collect();
    build(
        object("IBusLookupTable")
            .add_field(lines.len().clamp(1, 16) as u32) // page size: everything on one page
            .add_field(0u32) // cursor position
            .add_field(false) // cursor visible: Tipe has no selection, only clicks
            .add_field(false) // round
            .add_field(1i32) // orientation: vertical
            .add_field(candidates)
            .add_field(labels),
    )
}

pub const PROP_NORMAL: u32 = 0;
pub const PROP_TOGGLE: u32 = 1;
pub const PROP_RADIO: u32 = 2;
pub const PROP_MENU: u32 = 3;

pub struct Prop {
    pub key: &'static str,
    pub kind: u32,
    pub label: String,
    pub checked: bool,
    pub sensitive: bool,
    pub sub: Vec<Prop>,
}

impl Prop {
    pub fn new(key: &'static str, kind: u32, label: impl Into<String>) -> Prop {
        Prop {
            key,
            kind,
            label: label.into(),
            checked: false,
            sensitive: true,
            sub: Vec::new(),
        }
    }

    pub fn toggle(key: &'static str, label: &str, on: bool) -> Prop {
        Prop {
            checked: on,
            ..Prop::new(key, PROP_TOGGLE, label)
        }
    }

    pub fn value(&self) -> Value<'static> {
        build(
            object("IBusProperty")
                .add_field(self.key.to_string())
                .add_field(self.kind)
                .add_field(text(&self.label))
                .add_field(String::new()) // icon
                .add_field(text("")) // tooltip
                .add_field(self.sensitive)
                .add_field(true) // visible
                .add_field(self.checked as u32)
                .add_field(prop_list(&self.sub))
                .add_field(text("")), // symbol
        )
    }
}

pub fn prop_list(props: &[Prop]) -> Value<'static> {
    let items: Vec<Value<'static>> = props.iter().map(Prop::value).collect();
    build(object("IBusPropList").add_field(items))
}

/// The string inside an IBusText variant, as sent with SetSurroundingText.
pub fn text_of(v: &Value<'_>) -> Option<String> {
    let mut v = v;
    while let Value::Value(inner) = v {
        v = inner;
    }
    let Value::Structure(s) = v else { return None };
    match s.fields().get(2)? {
        Value::Str(t) => Some(t.to_string()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_has_ibus_layout() {
        let v = text("いく");
        assert_eq!(v.value_signature().to_string(), "(sa{sv}sv)");
        assert_eq!(text_of(&v).as_deref(), Some("いく"));
    }

    #[test]
    fn table_and_props_have_ibus_layout() {
        let t = lookup_table(&[("kana".into(), "いく".into())]);
        assert_eq!(t.value_signature().to_string(), "(sa{sv}uubbiavav)");
        let p = Prop::toggle("pause", "Pause Tipe", true).value();
        assert_eq!(p.value_signature().to_string(), "(sa{sv}suvsvbbuvv)");
    }
}
