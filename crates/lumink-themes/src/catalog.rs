/// A built-in theme and its display name.
pub struct ThemeEntry {
    source: &'static str,
    pub name: &'static str,
    bytes: fn() -> &'static [u8],
}

impl ThemeEntry {
    pub(crate) const fn new(
        source: &'static str,
        name: &'static str,
        bytes: fn() -> &'static [u8],
    ) -> Self {
        Self {
            source,
            name,
            bytes,
        }
    }

    /// The stable identifier used to select this theme.
    pub fn id(&self) -> &'static str {
        let filename = self.source.rsplit('/').next().unwrap_or(self.source);
        filename.trim_end_matches(".json")
    }

    /// The theme's portable `.lumink` bytes.
    pub fn bytes(&self) -> &'static [u8] {
        (self.bytes)()
    }
}
