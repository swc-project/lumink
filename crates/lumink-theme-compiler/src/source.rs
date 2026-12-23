use indexmap::IndexMap;
use std::collections::HashSet;

use lumink_core::{
    ColorPatch, Selector, StylePatch, SyntaxMode, Theme, VscodeSelector, validate_syntax_selector,
};
use serde_json::{Map, Value, json};

pub type Error = Box<dyn std::error::Error + Send + Sync>;
pub type Result<T> = std::result::Result<T, Error>;

const FLAGS: [&str; 4] = ["bold", "italic", "underline", "strikethrough"];

/// An editable theme. Both output methods validate edits to the public fields.
#[derive(Default, Debug, Eq, PartialEq)]
pub struct ThemeSource {
    /// Display name of this variant in the source catalog.
    pub name: String,
    pub document_style: StylePatch,
    pub syntax_mode: SyntaxMode,
    pub styles: IndexMap<String, StylePatch>,
    pub semantic_rules: Vec<(String, StylePatch)>,
}

impl ThemeSource {
    /// Read a Lumink theme. Omitting `syntax.mode` selects Zed. Set it to
    /// `"vscode"` for TextMate selectors. An omitted color inherits the
    /// layer below. An explicit `null` restores the document color.
    pub fn from_json(input: &[u8]) -> Result<Self> {
        let value: Value = serde_json::from_slice(input)?;
        let root = object(&value, "theme")?;
        fields(
            root,
            &["name", "document", "syntax.mode", "syntax", "semantic"],
        )?;
        let mut source = Self {
            name: theme_name(root.get("name"))?,
            syntax_mode: match root.get("syntax.mode").map(Value::as_str) {
                None | Some(Some("zed")) => SyntaxMode::Zed,
                Some(Some("vscode")) => SyntaxMode::Vscode,
                _ => return Err("syntax.mode must be zed or vscode".into()),
            },
            document_style: parse_patch(&value["document"])?,
            ..Self::default()
        };
        for (name, style) in object(&value["syntax"], "syntax")? {
            source.styles.insert(name.clone(), entry_style(style)?);
        }
        if let Some(rules) = root.get("semantic") {
            for (name, style) in object(rules, "semantic")? {
                source
                    .semantic_rules
                    .push((name.clone(), entry_style(style)?));
            }
        }
        source.validate()?;
        Ok(source)
    }

    /// Sort Zed capture names while preserving the order of TextMate selectors
    /// and semantic rules, where order affects precedence.
    pub fn to_json(&self) -> Result<String> {
        self.validate()?;
        let mut styles = self
            .styles
            .iter()
            .map(|(name, patch)| (name.clone(), entry_json(*patch)))
            .collect::<Map<_, _>>();
        let mut root = json!({ "name": self.name, "document": patch_json(self.document_style) });
        match self.syntax_mode {
            SyntaxMode::Zed => styles.sort_keys(),
            SyntaxMode::Vscode => root["syntax.mode"] = "vscode".into(),
        }
        root["syntax"] = Value::Object(styles);
        if !self.semantic_rules.is_empty() {
            let mut rules = Map::with_capacity(self.semantic_rules.len());
            for (selector, patch) in &self.semantic_rules {
                rules.insert(selector.clone(), entry_json(*patch));
            }
            root["semantic"] = Value::Object(rules);
        }
        Ok(serde_json::to_string_pretty(&root)?)
    }

    /// Encode the styles for [`Theme::from_bytes`]. The display name stays
    /// in the source catalog.
    pub fn compile(&self) -> Result<Vec<u8>> {
        self.validate()?;
        let mut theme = Theme {
            document_style: self.document_style,
            semantic_rules: self
                .semantic_rules
                .iter()
                .map(|(name, patch)| {
                    Ok((
                        Selector::parse(name).map_err(|e| format!("{name:?}: {e}"))?,
                        *patch,
                    ))
                })
                .collect::<Result<_>>()?,
            ..Theme::default()
        };
        match self.syntax_mode {
            SyntaxMode::Zed => {
                theme.styles.extend(
                    self.styles
                        .iter()
                        .map(|(name, &patch)| (name.as_str(), patch)),
                );
            }
            SyntaxMode::Vscode => {
                theme.vscode_syntax = Some(
                    self.styles
                        .iter()
                        .map(|(name, &patch)| Ok((VscodeSelector::parse(name)?, patch)))
                        .collect::<Result<_>>()?,
                );
            }
        }
        Ok(theme.encode()?)
    }

    fn validate(&self) -> Result<()> {
        if self.name.trim().is_empty() {
            return Err("theme name must be a nonempty string".into());
        }
        for name in self.styles.keys() {
            match self.syntax_mode {
                SyntaxMode::Zed => validate_syntax_selector(name),
                SyntaxMode::Vscode => VscodeSelector::parse(name).map(|_| ()),
            }
            .map_err(|e| format!("{name:?}: {e}"))?;
        }
        let mut selectors = HashSet::with_capacity(self.semantic_rules.len());
        for (name, _) in &self.semantic_rules {
            Selector::parse(name).map_err(|e| format!("{name:?}: {e}"))?;
            if !selectors.insert(name.as_str()) {
                return Err(format!("duplicate semantic selector {name:?}").into());
            }
        }
        Ok(())
    }
}

fn theme_name(value: Option<&Value>) -> Result<String> {
    let name = value.and_then(Value::as_str);
    name.filter(|s| !s.trim().is_empty())
        .map(str::to_owned)
        .ok_or_else(|| "theme name must be a nonempty string".into())
}

fn entry_style(value: &Value) -> Result<StylePatch> {
    if value.is_string() {
        Ok(StylePatch {
            foreground: color(Some(value))?,
            ..StylePatch::default()
        })
    } else {
        parse_patch(value)
    }
}

fn parse_patch(value: &Value) -> Result<StylePatch> {
    let map = object(value, "style")?;
    fields(
        map,
        &[
            "foreground",
            "background",
            "bold",
            "italic",
            "underline",
            "strikethrough",
        ],
    )?;
    let flag = |key| -> Result<_> {
        map.get(key)
            .map(|v| {
                v.as_bool()
                    .ok_or_else(|| format!("{key} must be a boolean").into())
            })
            .transpose()
    };
    Ok(StylePatch {
        foreground: color(map.get("foreground"))?,
        background: color(map.get("background"))?,
        bold: flag("bold")?,
        italic: flag("italic")?,
        underline: flag("underline")?,
        strikethrough: flag("strikethrough")?,
    })
}

fn color(value: Option<&Value>) -> Result<ColorPatch> {
    let Some(value) = value else {
        return Ok(ColorPatch::Inherit);
    };
    if value.is_null() {
        return Ok(ColorPatch::Document);
    }
    let hex = value
        .as_str()
        .and_then(|v| v.strip_prefix('#'))
        .ok_or_else(|| format!("expected a hex color, got {value}"))?;
    if !matches!(hex.len(), 3 | 4 | 6 | 8) || !hex.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!("invalid hex color {value}").into());
    }
    let width = if hex.len() <= 4 { 1 } else { 2 };
    let mut rgba = [255; 4];
    for (i, channel) in rgba.iter_mut().take(hex.len() / width).enumerate() {
        let n = u8::from_str_radix(&hex[i * width..(i + 1) * width], 16)?;
        *channel = if width == 1 { n * 17 } else { n };
    }
    Ok(ColorPatch::Set(rgba))
}

fn patch_json(p: StylePatch) -> Value {
    let mut map = Map::new();
    for (key, color) in [("foreground", p.foreground), ("background", p.background)] {
        let value = match color {
            ColorPatch::Inherit => continue,
            ColorPatch::Document => Value::Null,
            ColorPatch::Set([r, g, b, 255]) => format!("#{r:02x}{g:02x}{b:02x}").into(),
            ColorPatch::Set([r, g, b, a]) => format!("#{r:02x}{g:02x}{b:02x}{a:02x}").into(),
        };
        map.insert(key.into(), value);
    }
    for (key, value) in FLAGS
        .into_iter()
        .zip([p.bold, p.italic, p.underline, p.strikethrough])
    {
        if let Some(on) = value {
            map.insert(key.into(), on.into());
        }
    }
    Value::Object(map)
}

fn entry_json(p: StylePatch) -> Value {
    let mut value = patch_json(p);
    if let Value::Object(map) = &mut value
        && map.len() == 1
        && let Some(fg @ Value::String(_)) = map.get_mut("foreground")
    {
        return fg.take();
    }
    value
}

fn object<'a>(value: &'a Value, path: &str) -> Result<&'a Map<String, Value>> {
    value
        .as_object()
        .ok_or_else(|| format!("{path} must be an object").into())
}

fn fields(map: &Map<String, Value>, allowed: &[&str]) -> Result<()> {
    for key in map.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err(format!("unknown theme field {key:?}").into());
        }
    }
    Ok(())
}
