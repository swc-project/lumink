//! Schedule borrowed child regions above independent language highlighters.

use std::{
    cmp::Reverse,
    collections::{HashMap, VecDeque},
    error::Error,
    fmt,
};

use crate::{
    ByteRange, EmbeddedRegion, HighlightedDocument, Highlighter, InvalidOutput, Language,
    StyledDocument, StyledSpan, TokenizeError, TokenizedDocument,
};

/// An opt-in dispatcher over explicitly registered, already-bound highlighters.
///
/// The root and children keep their own mode, theme binding and legend. No
/// language implementation is a dependency of this dispatcher. Ordinary
/// [`Highlighter`] calls do not discover regions or create a work queue.
pub struct EmbeddedHighlighter<'languages> {
    languages: Vec<Box<dyn BoundLanguage + 'languages>>,
    ids: HashMap<&'static str, usize>,
}

impl<'languages> EmbeddedHighlighter<'languages> {
    /// Use this highlighter as the document's root language.
    pub fn new<L>(root: Highlighter<L>) -> Self
    where
        L: Language + 'languages,
        L::Error: Error + 'static,
    {
        let id = root.metadata().language;
        Self {
            languages: vec![Box::new(root)],
            ids: HashMap::from([(id, 0)]),
        }
    }

    /// Register a child by its existing canonical language ID.
    ///
    /// Registered highlighters are reused across fences and documents. Their
    /// parsers run only when a nonempty region names that ID.
    ///
    /// # Errors
    ///
    /// Returns [`EmbeddedError::DuplicateLanguage`] if the ID is already present.
    pub fn register<L>(&mut self, highlighter: Highlighter<L>) -> Result<(), EmbeddedError>
    where
        L: Language + 'languages,
        L::Error: Error + 'static,
    {
        let id = highlighter.metadata().language;
        match self.ids.entry(id) {
            std::collections::hash_map::Entry::Occupied(_) => {
                Err(EmbeddedError::DuplicateLanguage(id))
            }
            std::collections::hash_map::Entry::Vacant(entry) => {
                entry.insert(self.languages.len());
                self.languages.push(Box::new(highlighter));
                Ok(())
            }
        }
    }

    /// Collect each selected layer once and compose the original document.
    ///
    /// Unknown language IDs and empty bodies retain their parent's styles.
    /// Successful children own their entire body, including unstyled gaps;
    /// host code-block styles do not leak into a child's base style.
    ///
    /// # Errors
    ///
    /// Root or child collection failures abort this call and retain the failing
    /// language ID and its range in the original document. Debug builds also
    /// report invalid regions and token streams before composition.
    pub fn highlight_document<'source>(
        &mut self,
        source: &'source str,
    ) -> Result<EmbeddedDocument<'source>, EmbeddedError> {
        let end = u32::try_from(source.len()).map_err(|_| EmbeddedError::SourceTooLarge)?;
        let mut queue = VecDeque::from([Request {
            language: 0,
            range: ByteRange { start: 0, end },
        }]);
        let mut layers = Vec::new();
        while let Some(request) = queue.pop_front() {
            let input = &source[request.range.start as usize..request.range.end as usize];
            let (output, regions) =
                self.languages[request.language].collect(input, request.range)?;
            for EmbeddedRegion { language_id, range } in regions {
                // Only schedule proper subranges so recursive embeddings terminate.
                if range.is_empty() || (range.end - range.start) as usize >= input.len() {
                    continue;
                }
                if let Some(&language) = self.ids.get(language_id) {
                    queue.push_back(Request {
                        language,
                        range: ByteRange {
                            start: request.range.start + range.start,
                            end: request.range.start + range.end,
                        },
                    });
                }
            }
            let (tokens, styled) = output.into_parts();
            layers.push(CollectedLayer {
                document: EmbeddedLayer {
                    range: request.range,
                    tokens,
                },
                styled,
            });
        }
        // The region contract guarantees laminar ranges. Source order with parents
        // first lets composition use a stack instead of pairwise clipping.
        layers.sort_by_key(|layer| {
            (
                layer.document.range.start,
                Reverse(layer.document.range.end),
            )
        });
        let styled = compose_layers(source, &layers);
        Ok(EmbeddedDocument {
            layers: layers.into_iter().map(|layer| layer.document).collect(),
            styled,
        })
    }
}

/// The root and selected child tokens, with one composition for rendering.
#[derive(Debug)]
pub struct EmbeddedDocument<'source> {
    layers: Vec<EmbeddedLayer<'source>>,
    styled: StyledDocument<'source>,
}

impl<'source> EmbeddedDocument<'source> {
    /// Layers in source order, with a parent before children starting together.
    pub fn layers(&self) -> &[EmbeddedLayer<'source>] {
        &self.layers
    }

    /// Render the original source once with either HTML or ANSI.
    pub fn styled(&self) -> &StyledDocument<'source> {
        &self.styled
    }
}

/// A language layer and its placement in the original document.
#[derive(Debug)]
pub struct EmbeddedLayer<'source> {
    range: ByteRange,
    tokens: TokenizedDocument<'source>,
}

impl<'source> EmbeddedLayer<'source> {
    /// Body range in the root input. Add its start to a token's local range.
    pub fn range(&self) -> ByteRange {
        self.range
    }

    /// Tokens use absolute offsets within this layer's borrowed source slice.
    /// Each layer retains its own metadata; numeric IDs are never mixed.
    pub fn tokens(&self) -> &TokenizedDocument<'source> {
        &self.tokens
    }
}

/// A registration or collection failure in the optional embedded pipeline.
#[derive(Debug)]
pub enum EmbeddedError {
    SourceTooLarge,
    DuplicateLanguage(&'static str),
    Language {
        language: &'static str,
        range: ByteRange,
        error: Box<dyn Error>,
    },
    Invalid {
        language: &'static str,
        range: ByteRange,
        error: InvalidOutput,
    },
}

impl fmt::Display for EmbeddedError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SourceTooLarge => InvalidOutput::SourceTooLarge.fmt(formatter),
            Self::DuplicateLanguage(id) => write!(formatter, "language {id} is already registered"),
            Self::Language {
                language,
                range,
                error,
            } => {
                write!(
                    formatter,
                    "{language} at {}..{}: {error}",
                    range.start, range.end
                )
            }
            Self::Invalid {
                language,
                range,
                error,
            } => {
                write!(
                    formatter,
                    "{language} at {}..{}: {error}",
                    range.start, range.end
                )
            }
        }
    }
}

impl Error for EmbeddedError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::SourceTooLarge | Self::DuplicateLanguage(_) => None,
            Self::Language { error, .. } => Some(error.as_ref()),
            Self::Invalid { error, .. } => Some(error),
        }
    }
}

trait BoundLanguage {
    fn collect<'source>(
        &mut self,
        source: &'source str,
        range: ByteRange,
    ) -> Result<(HighlightedDocument<'source>, Vec<EmbeddedRegion<'source>>), EmbeddedError>;
}

impl<L: Language> BoundLanguage for Highlighter<L>
where
    L::Error: Error + 'static,
{
    fn collect<'source>(
        &mut self,
        source: &'source str,
        range: ByteRange,
    ) -> Result<(HighlightedDocument<'source>, Vec<EmbeddedRegion<'source>>), EmbeddedError> {
        self.highlight_with_regions(source)
            .map_err(|error| match error {
                TokenizeError::Language(error) => EmbeddedError::Language {
                    language: self.metadata().language,
                    range,
                    error: Box::new(error),
                },
                TokenizeError::Invalid(error) => EmbeddedError::Invalid {
                    language: self.metadata().language,
                    range,
                    error,
                },
            })
    }
}

struct Request {
    language: usize,
    range: ByteRange,
}

struct CollectedLayer<'source> {
    document: EmbeddedLayer<'source>,
    styled: StyledDocument<'source>,
}

fn compose_layers<'source>(
    source: &'source str,
    layers: &[CollectedLayer<'_>],
) -> StyledDocument<'source> {
    let mut spans: Vec<StyledSpan> = Vec::new();
    let mut active: Vec<usize> = Vec::new();
    let mut cursors = vec![0; layers.len()];
    let mut pending = 0;
    let mut start = 0;
    while start < source.len() {
        while active
            .last()
            .is_some_and(|&index| layers[index].document.range.end as usize <= start)
        {
            active.pop();
        }
        while pending < layers.len() && layers[pending].document.range.start as usize <= start {
            active.push(pending);
            pending += 1;
        }
        // A nonempty root always covers the original source. Every selected
        // layer is composed by its own bound highlighter into covering spans.
        let index = active[active.len() - 1];
        let layer = &layers[index];
        let offset = layer.document.range.start as usize;
        let cursor = &mut cursors[index];
        while layer.styled.spans[*cursor].range.end + offset <= start {
            *cursor += 1;
        }
        let span = &layer.styled.spans[*cursor];
        let mut end = span.range.end + offset;
        if let Some(next) = layers.get(pending) {
            end = end.min(next.document.range.start as usize);
        }
        if let Some(previous) = spans
            .last_mut()
            .filter(|previous| previous.style == span.style)
        {
            previous.range.end = end;
        } else {
            spans.push(StyledSpan {
                range: start..end,
                style: span.style,
            });
        }
        start = end;
    }
    StyledDocument {
        source,
        base: layers[0].styled.base,
        spans,
    }
}
