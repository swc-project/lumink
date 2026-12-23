/// Resolved colors use RGBA byte order. A flag set to `Some(false)`
/// explicitly disables the attribute.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Style {
    pub foreground: Option<[u8; 4]>,
    pub background: Option<[u8; 4]>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<bool>,
    pub strikethrough: Option<bool>,
}

/// [`Self::Inherit`] keeps the underlying color. [`Self::Document`] resets
/// it to the document color even when a lower rule set a different one.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ColorPatch {
    #[default]
    Inherit,
    Document,
    Set([u8; 4]),
}

impl ColorPatch {
    fn over(self, lower: Self) -> Self {
        match self {
            Self::Inherit => lower,
            _ => self,
        }
    }

    fn resolve(self, lower: Option<[u8; 4]>, document: Option<[u8; 4]>) -> Option<[u8; 4]> {
        match self {
            Self::Inherit => lower,
            Self::Document => document,
            Self::Set(color) => Some(color),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct StylePatch {
    pub foreground: ColorPatch,
    pub background: ColorPatch,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<bool>,
    pub strikethrough: Option<bool>,
}

impl From<Style> for StylePatch {
    fn from(style: Style) -> Self {
        Self {
            foreground: style
                .foreground
                .map_or(ColorPatch::Inherit, ColorPatch::Set),
            background: style
                .background
                .map_or(ColorPatch::Inherit, ColorPatch::Set),
            bold: style.bold,
            italic: style.italic,
            underline: style.underline,
            strikethrough: style.strikethrough,
        }
    }
}

impl StylePatch {
    /// Merge two sparse theme rules while retaining explicit resets.
    pub fn overlay(self, upper: Self) -> Self {
        Self {
            foreground: upper.foreground.over(self.foreground),
            background: upper.background.over(self.background),
            bold: upper.bold.or(self.bold),
            italic: upper.italic.or(self.italic),
            underline: upper.underline.or(self.underline),
            strikethrough: upper.strikethrough.or(self.strikethrough),
        }
    }

    pub(crate) fn apply(self, lower: Style, document: Style) -> Style {
        Style {
            foreground: self
                .foreground
                .resolve(lower.foreground, document.foreground),
            background: self
                .background
                .resolve(lower.background, document.background),
            bold: self.bold.or(lower.bold),
            italic: self.italic.or(lower.italic),
            underline: self.underline.or(lower.underline),
            strikethrough: self.strikethrough.or(lower.strikethrough),
        }
    }
}
