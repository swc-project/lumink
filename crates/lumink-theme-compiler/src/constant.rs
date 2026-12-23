//! Compile a Zed theme during constant evaluation. Use [`layout`] to size
//! the output and scratch arrays for [`compile`]. Object keys must be unique.

use lumink_core::{ColorPatch, Selector, StylePatch, validate_syntax_selector};

mod json;

use json::{JsonString, Reader};

const EMPTY_PATCH: StylePatch = StylePatch {
    foreground: ColorPatch::Inherit,
    background: ColorPatch::Inherit,
    bold: None,
    italic: None,
    underline: None,
    strikethrough: None,
};

/// Exact output size and scratch capacities for a native theme source.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Layout {
    pub bytes: usize,
    pub entries: usize,
    /// Decoded UTF-8 bytes in syntax and semantic selectors.
    pub text: usize,
    /// Decoded UTF-8 bytes in the display name.
    pub name: usize,
}

/// Measure a native theme without allocating.
///
/// # Panics
///
/// Panics on malformed source. Selector validation and duplicate selector checks
/// take place in [`compile`], where the decoded names are available together.
///
/// ```compile_fail
/// use lumink_theme_compiler::constant::{self, Layout};
/// const INVALID: Layout = constant::layout(
///     r#"{"name":"n","document":{"bold":"yes"},"syntax":{}}"#,
/// );
/// ```
pub const fn layout(source: &str) -> Layout {
    let mut workspace = Workspace::<0, 0>::new(true);
    read_theme(source, &mut workspace).layout
}

/// Compile a theme with the capacities returned by [`layout`] for the
/// same source. Syntax keys are sorted by decoded name. Semantic rules
/// keep their original order.
///
/// # Panics
///
/// Panics on malformed input, invalid or repeated selectors, or a layout
/// mismatch. In a `const` initializer these errors surface at compile time.
///
/// ```compile_fail
/// use lumink_theme_compiler::constant::{self, Layout};
/// const SOURCE: &str = r#"{"name":"n","document":{},"syntax":{"a..b":{}}}"#;
/// const LAYOUT: Layout = constant::layout(SOURCE);
/// const INVALID: [u8; LAYOUT.bytes] =
///     constant::compile::<{ LAYOUT.bytes }, { LAYOUT.entries }, { LAYOUT.text }>(SOURCE);
/// ```
pub const fn compile<const BYTES: usize, const ENTRIES: usize, const TEXT: usize>(
    source: &str,
) -> [u8; BYTES] {
    let mut workspace = Workspace::<ENTRIES, TEXT>::new(false);
    let info = read_theme(source, &mut workspace);
    assert!(
        info.layout.bytes == BYTES,
        "theme output size does not match layout"
    );
    assert!(
        info.layout.entries == ENTRIES,
        "theme entry count does not match layout"
    );
    assert!(
        info.layout.text == TEXT,
        "theme selector storage does not match layout"
    );

    workspace.sort(true);
    let mut i = 0;
    while i < ENTRIES {
        let entry = workspace.entries[i];
        let key = workspace.key(entry);
        let valid = if entry.semantic {
            Selector::parse(key).is_ok()
        } else {
            validate_syntax_selector(key).is_ok()
        };
        assert!(valid, "invalid theme selector");
        if i > 0 {
            let previous = workspace.entries[i - 1];
            assert!(
                previous.semantic != entry.semantic || compare(workspace.key(previous), key) != 0,
                "repeated theme selector"
            );
        }
        i += 1;
    }
    workspace.sort(false);

    let mut writer = Writer {
        bytes: [0; BYTES],
        position: 0,
    };
    writer.byte(b'L');
    writer.byte(b'T');
    writer.byte(b'H');
    writer.byte(b'M');
    writer.u16(info.version);
    writer.u32(info.syntax);
    writer.u32(ENTRIES - info.syntax);
    writer.patch(info.document);
    i = 0;
    while i < ENTRIES {
        let entry = workspace.entries[i];
        writer.u32(entry.length);
        let key = workspace.key(entry).as_bytes();
        let mut j = 0;
        while j < key.len() {
            writer.byte(key[j]);
            j += 1;
        }
        writer.patch(entry.patch);
        i += 1;
    }
    assert!(
        writer.position == BYTES,
        "theme writer did not fill the output"
    );
    writer.bytes
}

/// Decode the display name into an array sized by [`layout`].
pub const fn display_name<const N: usize>(source: &str) -> [u8; N] {
    let mut workspace = Workspace::<0, 0>::new(true);
    let info = read_theme(source, &mut workspace);
    assert!(
        info.layout.name == N,
        "theme name size does not match layout"
    );
    let mut bytes = [0; N];
    info.name.write(&mut bytes, 0);
    bytes
}

struct ThemeInfo<'source> {
    layout: Layout,
    name: JsonString<'source>,
    document: StylePatch,
    syntax: usize,
    version: u16,
}

const fn read_theme<'source, const E: usize, const T: usize>(
    source: &'source str,
    workspace: &mut Workspace<E, T>,
) -> ThemeInfo<'source> {
    let mut reader = Reader::new(source);
    reader.expect(b'{');
    let mut first = true;
    let mut seen = 0;
    let mut name = None;
    let mut document = EMPTY_PATCH;
    let mut syntax = 0;
    let mut qualified = false;
    while let Some(key) = reader.key(&mut first) {
        let field = if key.matches("name") {
            1
        } else if key.matches("document") {
            2
        } else if key.matches("syntax") {
            4
        } else if key.matches("semantic") {
            8
        } else if key.matches("syntax.mode") {
            16
        } else {
            panic!("unknown theme field")
        };
        assert!(seen & field == 0, "repeated theme field");
        seen |= field;
        match field {
            1 => {
                let value = reader.string();
                assert!(!value.is_blank(), "theme name must be nonempty");
                name = Some(value);
            }
            2 => document = read_patch(&mut reader),
            4 | 8 => {
                reader.expect(b'{');
                let mut first = true;
                while let Some(name) = reader.key(&mut first) {
                    let patch = if matches!(reader.peek(), Some(b'"')) {
                        StylePatch {
                            foreground: read_color(&mut reader),
                            ..EMPTY_PATCH
                        }
                    } else {
                        read_patch(&mut reader)
                    };
                    workspace.push(name, patch, field == 8);
                    if field == 4 {
                        syntax += 1;
                        qualified |= name.contains(b':');
                    }
                }
            }
            16 => assert!(
                reader.string().matches("zed"),
                "const theme prototype requires Zed syntax"
            ),
            _ => panic!("unknown theme field"),
        }
    }
    assert!(seen & 7 == 7, "theme requires name, document and syntax");
    assert!(reader.peek().is_none(), "trailing theme JSON");
    let Some(name) = name else {
        panic!("missing theme name");
    };
    ThemeInfo {
        name,
        layout: Layout {
            bytes: 14 + patch_len(document) + workspace.entry_bytes,
            entries: workspace.count,
            text: workspace.text_length,
            name: name.decoded_len(),
        },
        document,
        syntax,
        version: if qualified { 2 } else { 1 },
    }
}

const fn read_patch(reader: &mut Reader<'_>) -> StylePatch {
    reader.expect(b'{');
    let mut patch = EMPTY_PATCH;
    let mut first = true;
    let mut seen = 0;
    while let Some(key) = reader.key(&mut first) {
        let field = if key.matches("foreground") {
            1
        } else if key.matches("background") {
            2
        } else if key.matches("bold") {
            4
        } else if key.matches("italic") {
            8
        } else if key.matches("underline") {
            16
        } else if key.matches("strikethrough") {
            32
        } else {
            panic!("unknown theme style field")
        };
        assert!(seen & field == 0, "repeated theme style field");
        seen |= field;
        match field {
            1 => patch.foreground = read_color(reader),
            2 => patch.background = read_color(reader),
            _ => {
                let value = match reader.peek() {
                    Some(b't') => {
                        reader.literal("true");
                        true
                    }
                    Some(b'f') => {
                        reader.literal("false");
                        false
                    }
                    _ => panic!("theme decoration must be a boolean"),
                };
                match field {
                    4 => patch.bold = Some(value),
                    8 => patch.italic = Some(value),
                    16 => patch.underline = Some(value),
                    32 => patch.strikethrough = Some(value),
                    _ => panic!("unknown theme decoration"),
                }
            }
        }
    }
    patch
}

const fn read_color(reader: &mut Reader<'_>) -> ColorPatch {
    if matches!(reader.peek(), Some(b'n')) {
        reader.literal("null");
        return ColorPatch::Document;
    }
    let mut chars = reader.string().chars();
    assert!(
        matches!(chars.next(), Some(35)),
        "theme color requires a leading #"
    );
    let mut digits = [0; 8];
    let mut length = 0;
    while let Some(code) = chars.next() {
        assert!(length < 8 && code < 128, "invalid theme hex color");
        digits[length] = json::hex(code as u8);
        length += 1;
    }
    assert!(
        matches!(length, 3 | 4 | 6 | 8),
        "invalid theme hex color length"
    );
    let width = if length <= 4 { 1 } else { 2 };
    let mut rgba = [255; 4];
    let mut i = 0;
    while i < length / width {
        rgba[i] = if width == 1 {
            digits[i] * 17
        } else {
            digits[i * 2] * 16 + digits[i * 2 + 1]
        };
        i += 1;
    }
    ColorPatch::Set(rgba)
}

const fn patch_len(patch: StylePatch) -> usize {
    2 + if matches!(patch.foreground, ColorPatch::Set(_)) {
        4
    } else {
        0
    } + if matches!(patch.background, ColorPatch::Set(_)) {
        4
    } else {
        0
    }
}

#[derive(Clone, Copy)]
struct Entry {
    start: usize,
    length: usize,
    semantic: bool,
    order: usize,
    patch: StylePatch,
}

struct Workspace<const E: usize, const T: usize> {
    entries: [Entry; E],
    text: [u8; T],
    count: usize,
    text_length: usize,
    entry_bytes: usize,
    measuring: bool,
}

impl<const E: usize, const T: usize> Workspace<E, T> {
    const fn new(measuring: bool) -> Self {
        Self {
            entries: [Entry {
                start: 0,
                length: 0,
                semantic: false,
                order: 0,
                patch: EMPTY_PATCH,
            }; E],
            text: [0; T],
            count: 0,
            text_length: 0,
            entry_bytes: 0,
            measuring,
        }
    }

    const fn push(&mut self, name: JsonString<'_>, patch: StylePatch, semantic: bool) {
        let length = name.decoded_len();
        if !self.measuring {
            assert!(
                self.count < E && length <= T - self.text_length,
                "theme workspace too small"
            );
            self.entries[self.count] = Entry {
                start: self.text_length,
                length,
                semantic,
                order: self.count,
                patch,
            };
            name.write(&mut self.text, self.text_length);
        }
        self.count += 1;
        self.text_length += length;
        self.entry_bytes += 4 + length + patch_len(patch);
    }

    const fn key(&self, entry: Entry) -> &str {
        let bytes = self.text.split_at(entry.start).1.split_at(entry.length).0;
        match std::str::from_utf8(bytes) {
            Ok(text) => text,
            Err(_) => panic!("theme decoder produced invalid UTF-8"),
        }
    }

    const fn greater(&self, left: Entry, right: Entry, by_key: bool) -> bool {
        if left.semantic != right.semantic {
            return left.semantic;
        }
        if by_key || !left.semantic {
            compare(self.key(left), self.key(right)) > 0
        } else {
            left.order > right.order
        }
    }

    /// Heapsort bounds both passes by O(entries * log(entries)), even for
    /// reverse-sorted sources. Semantic source order is restored in pass two.
    const fn sort(&mut self, by_key: bool) {
        let mut start = E / 2;
        while start > 0 {
            start -= 1;
            self.sift(start, E, by_key);
        }
        let mut end = E;
        while end > 1 {
            end -= 1;
            self.entries.swap(0, end);
            self.sift(0, end, by_key);
        }
    }

    const fn sift(&mut self, mut root: usize, end: usize, by_key: bool) {
        while root < end / 2 {
            let mut child = root * 2 + 1;
            if child + 1 < end && self.greater(self.entries[child + 1], self.entries[child], by_key)
            {
                child += 1;
            }
            if !self.greater(self.entries[child], self.entries[root], by_key) {
                break;
            }
            self.entries.swap(root, child);
            root = child;
        }
    }
}

const fn compare(left: &str, right: &str) -> i8 {
    let mut i = 0;
    while i < left.len() && i < right.len() {
        if left.as_bytes()[i] != right.as_bytes()[i] {
            return if left.as_bytes()[i] < right.as_bytes()[i] {
                -1
            } else {
                1
            };
        }
        i += 1;
    }
    if left.len() == right.len() {
        0
    } else if left.len() < right.len() {
        -1
    } else {
        1
    }
}

struct Writer<const N: usize> {
    bytes: [u8; N],
    position: usize,
}

impl<const N: usize> Writer<N> {
    const fn byte(&mut self, byte: u8) {
        self.bytes[self.position] = byte;
        self.position += 1;
    }

    const fn u16(&mut self, value: u16) {
        self.byte(value as u8);
        self.byte((value >> 8) as u8);
    }

    const fn u32(&mut self, value: usize) {
        assert!(
            value <= u32::MAX as usize,
            "theme exceeds binary format limits"
        );
        let mut shift = 0;
        while shift < 32 {
            self.byte((value >> shift) as u8);
            shift += 8;
        }
    }

    const fn patch(&mut self, patch: StylePatch) {
        let colors = [patch.foreground, patch.background];
        let flags = [
            patch.bold,
            patch.italic,
            patch.underline,
            patch.strikethrough,
        ];
        let mut mask = 0;
        let mut i = 0;
        while i < 2 {
            mask |= match colors[i] {
                ColorPatch::Inherit => 0,
                ColorPatch::Document => 1,
                ColorPatch::Set(_) => 2,
            } << (i * 2);
            i += 1;
        }
        i = 0;
        while i < 4 {
            mask |= match flags[i] {
                None => 0,
                Some(false) => 1,
                Some(true) => 2,
            } << (4 + i * 2);
            i += 1;
        }
        self.u16(mask);
        i = 0;
        while i < 2 {
            if let ColorPatch::Set(rgba) = colors[i] {
                let mut channel = 0;
                while channel < 4 {
                    self.byte(rgba[channel]);
                    channel += 1;
                }
            }
            i += 1;
        }
    }
}
