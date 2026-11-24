//! The streaming XML → JSON normalizer (FR-9): one pass of `quick-xml`'s
//! event reader writing the AR's own JSON wire shape. Tests: `stream/tests`.
//!
//! No DOM is ever built: the state is a stack of frames (see [`wire`]) each
//! collecting its own JSON text, closed into its parent at its end tag — so
//! the working set is the document's depth plus the output buffer, which is
//! what keeps a 30–120 MB export bounded. Anything the field map does not
//! publish is *pruned*: never copied, never guessed (NFR-11). The output is
//! TRANSIENT: never stored in `raw_fetch`, never logged (t6 ruling); the raw
//! cache keeps the XML body the fetch layer stored (FR-8).

use quick_xml::events::Event;
use quick_xml::reader::Reader;

use crate::ingestion::IngestError;
use crate::ingestion::parse_xml::field_map::{FieldMap, Spec};
use crate::ingestion::parse_xml::notes::Notes;
use crate::ingestion::parse_xml::value::{decode, declare, entity, html_page, is_html_page, unreadable};
use crate::ingestion::parse_xml::wire::{Frame, Kind, KindView, container, empty_value, item_kind, root_frame};

/// A normalized document: transient wire JSON plus the drift notes.
#[derive(Debug)]
pub struct Normalized {
    /// The AR JSON wire shape of the body, ready for `parse_json`.
    pub text: String,
    /// Elements skipped or not recognised by the field map.
    pub notes: Notes,
}

/// Normalize one XML body into the AR's JSON wire shape. A root that is not
/// the family's document (an HTML error page) or an element left open (a
/// truncated body) fails the parse: nothing opens a transaction (FR-14).
pub fn normalize(body: &str, map: &FieldMap) -> Result<Normalized, IngestError> {
    let mut notes = Notes::default();
    let text = declare(body, &mut notes);
    if is_html_page(&text) {
        return Err(html_page(map));
    }
    let mut reader = Reader::from_str(&text);
    // Text is not trimmed at the reader: a leaf keeps the spaces the AR
    // printed inside it, and the finished value is trimmed when it closes.
    let mut pass = Pass { map, stack: Vec::new(), notes, document: None };
    loop {
        match reader.read_event().map_err(|error| unreadable(map, &error))? {
            Event::Eof => break,
            Event::Start(start) => pass.open(start.local_name().as_ref(), false),
            Event::Empty(start) => pass.open(start.local_name().as_ref(), true),
            Event::End(end) => pass.close(end.local_name().as_ref())?,
            Event::Text(chunk) => pass.text(&decode(chunk.as_ref())),
            Event::CData(data) => pass.text(data.as_ref()),
            Event::GeneralRef(reference) => pass.text(&entity(reference.as_ref()).unwrap_or_default()),
            _ => {}
        }
    }
    pass.finish()
}

/// The state of one normalization pass.
struct Pass<'map> {
    map: &'map FieldMap,
    stack: Vec<Frame>,
    notes: Notes,
    /// The closed document, once its root element has ended.
    document: Option<String>,
}

impl Pass<'_> {
    /// Opens an element: root, published field, array item or pruned subtree.
    /// Self-closed elements never stay open.
    fn open(&mut self, element: &str, empty: bool) {
        if self.stack.is_empty() {
            self.open_root(element, empty);
            return;
        }
        let parent = self.stack.last().map(|frame| frame.kind.view());
        match parent {
            Some(KindView::Skip) => if !empty { self.skip_deeper() },
            Some(KindView::Object(spec)) => {
                let frame = self.published(spec, element);
                self.publish(frame, empty);
            }
            Some(KindView::Array(items)) => {
                self.publish(Frame { key: None, kind: item_kind(items) }, empty);
            }
            // Character data and elements do not mix in one AR record: the
            // leaf keeps its text, the unexpected child is counted.
            Some(KindView::Leaf) => {
                self.notes.skip(&format!("unexpected_child[{element}]"));
                self.stack.push(Frame { key: None, kind: Kind::Skip { depth: 1 } });
            }
            None => {}
        }
    }

    /// The document root: the family's element, or nothing publishable.
    fn open_root(&mut self, element: &str, empty: bool) {
        if self.map.is_root(element) {
            self.stack.push(root_frame(self.map.root()));
        } else {
            self.notes.skip(&format!("unexpected_root[{element}]"));
            self.stack.push(Frame { key: None, kind: Kind::Skip { depth: 1 } });
        }
        if empty {
            self.stack.pop();
            self.document = Some("null".to_string());
        }
    }

    /// One nested element deeper into a pruned subtree.
    fn skip_deeper(&mut self) {
        if let Some(last) = self.stack.last_mut() {
            last.descend();
        }
    }

    /// Opens a frame, or publishes its empty value and stays closed.
    fn publish(&mut self, frame: Frame, empty: bool) {
        if !empty {
            self.stack.push(frame);
            return;
        }
        // A pruned element that closed at once publishes nothing at all.
        if matches!(frame.kind, Kind::Skip { .. }) {
            return;
        }
        let key = frame.key;
        let value = empty_value(&frame.kind);
        self.emit(key, &value);
    }

    /// A field of an object level: published, pruned noise, or drift.
    fn published(&mut self, spec: Spec, element: &str) -> Frame {
        if let Some(field) = self.map.lookup(spec, element) {
            return Frame { key: Some(field.wire), kind: container(&field.shape) };
        }
        if !self.map.skip(element) {
            self.notes.skip(&format!("unmapped_element[{element}]"));
        }
        Frame { key: None, kind: Kind::Skip { depth: 1 } }
    }

    /// Character data of the leaf currently open.
    fn text(&mut self, chunk: &str) {
        if let Some(Frame { kind: Kind::Leaf { text, .. }, .. }) = self.stack.last_mut() {
            text.push_str(chunk);
        }
    }

    /// Closes the innermost element: a prune one level shallower, anything
    /// else published into its parent.
    fn close(&mut self, element: &str) -> Result<(), IngestError> {
        let Some(mut frame) = self.stack.pop() else {
            return Err(IngestError::Parse(format!("xml end tag </{element}> has no opening element")));
        };
        if matches!(frame.kind, Kind::Skip { .. }) {
            if !frame.ascend() {
                self.stack.push(frame);
            }
            return Ok(());
        }
        self.emit(frame.key, &frame.value());
        Ok(())
    }

    /// Hands a finished value to its parent, or completes the document.
    fn emit(&mut self, key: Option<&'static str>, value: &str) {
        match self.stack.last_mut() {
            Some(parent) => parent.add(key, value),
            None => self.document = Some(value.to_string()),
        }
    }

    /// The document must have closed, and must have been a document.
    fn finish(self) -> Result<Normalized, IngestError> {
        if !self.stack.is_empty() {
            return Err(IngestError::Parse(format!(
                "truncated xml: {} element(s) left open",
                self.stack.len()
            )));
        }
        if self.notes.reasons().any(|reason| reason.starts_with("unexpected_root")) {
            return Err(IngestError::Parse(format!(
                "the AR {} export is not an XML document: {}",
                self.map.document_name(),
                self.notes.summary()
            )));
        }
        let text = self.document.ok_or_else(|| {
            IngestError::Parse(format!("the AR {} body holds no document", self.map.document_name()))
        })?;
        Ok(Normalized { text, notes: self.notes })
    }
}

#[cfg(test)]
mod tests;
