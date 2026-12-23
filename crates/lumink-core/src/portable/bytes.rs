use std::collections::BTreeSet;

use crate::{ColorPatch, StylePatch};

use super::{Selector, Theme, ThemeError, VscodeSelector, validate_syntax_selector};

impl<'a> Theme<'a> {
    /// Encode this theme as portable `.lumink` bytes.
    pub fn encode(&self) -> Result<Vec<u8>, ThemeError> {
        let (version, count) = match &self.vscode_syntax {
            Some(rules) => {
                if !self.styles.is_empty() {
                    return Err(ThemeError("theme contains both Zed and VS Code syntax"));
                }
                (3_u16, rules.len())
            }
            None if self.styles.keys().any(|key| key.contains(':')) => (2, self.styles.len()),
            None => (1, self.styles.len()),
        };
        let mut bytes = Vec::from(*b"LTHM");
        bytes.extend(version.to_le_bytes());
        if version == 3 {
            bytes.push(1); // VS Code syntax
        }
        write_u32(&mut bytes, count)?;
        write_u32(&mut bytes, self.semantic_rules.len())?;
        write_patch(&mut bytes, self.document_style);
        if let Some(rules) = &self.vscode_syntax {
            let mut seen = BTreeSet::new();
            for &(selector, patch) in rules {
                if !seen.insert(selector.as_str()) {
                    return Err(ThemeError("repeated syntax selector"));
                }
                write_entry(&mut bytes, selector.as_str(), patch)?;
            }
        } else {
            for (&name, &patch) in &self.styles {
                validate_syntax_selector(name)?;
                write_entry(&mut bytes, name, patch)?;
            }
        }
        for &(selector, patch) in &self.semantic_rules {
            write_entry(&mut bytes, selector.as_str(), patch)?;
        }
        Ok(bytes)
    }

    /// Validate a complete `.lumink` file. Selector names borrow the input.
    pub fn from_bytes(mut bytes: &'a [u8]) -> Result<Self, ThemeError> {
        if take(&mut bytes, 4)? != b"LTHM" {
            return Err(ThemeError("invalid theme magic"));
        }
        let version = read_u16(&mut bytes)?;
        if !matches!(version, 1..=3) {
            return Err(ThemeError("unsupported theme version"));
        }
        let vscode_syntax = if version == 3 {
            if take(&mut bytes, 1)? != [1] {
                return Err(ThemeError("unsupported theme syntax mode"));
            }
            Some(Vec::new())
        } else {
            None
        };
        let styles = read_u32(&mut bytes)?;
        let rules = read_u32(&mut bytes)?;
        let mut theme = Self {
            document_style: read_patch(&mut bytes)?,
            vscode_syntax,
            ..Self::default()
        };
        let mut previous = None;
        let mut seen = BTreeSet::new();
        for _ in 0..styles {
            let name = read_name(&mut bytes)?;
            if let Some(selectors) = &mut theme.vscode_syntax {
                let selector = VscodeSelector::parse(name)?;
                if !seen.insert(name) {
                    return Err(ThemeError("repeated syntax selector"));
                }
                selectors.push((selector, read_patch(&mut bytes)?));
                continue;
            }
            validate_syntax_selector(name)?;
            if version == 1 && name.contains(':') {
                return Err(ThemeError(
                    "qualified syntax selectors require theme version 2",
                ));
            }
            if previous.is_some_and(|key| key >= name) {
                return Err(ThemeError("unordered or repeated style name"));
            }
            previous = Some(name);
            theme.styles.insert(name, read_patch(&mut bytes)?);
        }
        for _ in 0..rules {
            let selector = Selector::parse(read_name(&mut bytes)?)?;
            theme
                .semantic_rules
                .push((selector, read_patch(&mut bytes)?));
        }
        if !bytes.is_empty() {
            return Err(ThemeError("trailing theme data"));
        }
        Ok(theme)
    }
}

fn write_u32(bytes: &mut Vec<u8>, value: usize) -> Result<(), ThemeError> {
    bytes.extend(
        u32::try_from(value)
            .map_err(|_| ThemeError("theme exceeds format limits"))?
            .to_le_bytes(),
    );
    Ok(())
}

fn write_entry(bytes: &mut Vec<u8>, name: &str, patch: StylePatch) -> Result<(), ThemeError> {
    write_u32(bytes, name.len())?;
    bytes.extend_from_slice(name.as_bytes());
    write_patch(bytes, patch);
    Ok(())
}

fn write_patch(bytes: &mut Vec<u8>, patch: StylePatch) {
    let colors = [patch.foreground, patch.background];
    let color_tag = |color| match color {
        ColorPatch::Inherit => 0,
        ColorPatch::Document => 1,
        ColorPatch::Set(_) => 2,
    };
    let mut mask: u16 = color_tag(colors[0]) | (color_tag(colors[1]) << 2);
    for (i, field) in [
        patch.bold,
        patch.italic,
        patch.underline,
        patch.strikethrough,
    ]
    .into_iter()
    .enumerate()
    {
        mask |= field.map_or(0, |on| 1 + u16::from(on)) << (4 + i * 2);
    }
    bytes.extend(mask.to_le_bytes());
    for color in colors {
        if let ColorPatch::Set(rgba) = color {
            bytes.extend(rgba);
        }
    }
}

fn take<'a>(bytes: &mut &'a [u8], count: usize) -> Result<&'a [u8], ThemeError> {
    bytes
        .split_off(..count)
        .ok_or(ThemeError("truncated theme data"))
}

fn array<const N: usize>(bytes: &mut &[u8]) -> Result<[u8; N], ThemeError> {
    Ok(take(bytes, N)?.try_into().expect("N bytes"))
}

fn read_u16(bytes: &mut &[u8]) -> Result<u16, ThemeError> {
    Ok(u16::from_le_bytes(array(bytes)?))
}
fn read_u32(bytes: &mut &[u8]) -> Result<usize, ThemeError> {
    Ok(u32::from_le_bytes(array(bytes)?) as usize)
}
fn read_name<'a>(bytes: &mut &'a [u8]) -> Result<&'a str, ThemeError> {
    let length = read_u32(bytes)?;
    std::str::from_utf8(take(bytes, length)?).map_err(|_| ThemeError("invalid UTF-8 in theme name"))
}

fn read_patch(bytes: &mut &[u8]) -> Result<StylePatch, ThemeError> {
    let mask = read_u16(bytes)?;
    if mask >> 12 != 0 {
        return Err(ThemeError("reserved style flags"));
    }
    let mut color = |shift: u32| match (mask >> shift) & 3 {
        0 => Ok(ColorPatch::Inherit),
        1 => Ok(ColorPatch::Document),
        2 => Ok(ColorPatch::Set(array(bytes)?)),
        _ => Err(ThemeError("invalid color tag")),
    };
    let flag = |shift: u32| match (mask >> shift) & 3 {
        0 => Ok(None),
        1 => Ok(Some(false)),
        2 => Ok(Some(true)),
        _ => Err(ThemeError("invalid decoration tag")),
    };
    Ok(StylePatch {
        foreground: color(0)?,
        background: color(2)?,
        bold: flag(4)?,
        italic: flag(6)?,
        underline: flag(8)?,
        strikethrough: flag(10)?,
    })
}
