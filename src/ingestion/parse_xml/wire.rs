//! The wire side of the historical normalizer: the frames the streamer
//! keeps, the JSON it writes for them, and the value rules (leaf spelling,
//! float-id coercion, entity resolution, encoding normalization).
//!
//! The frames the streamer keeps and the JSON text it writes for them.
//! Split out of `stream` under the nested-split rule the t6 ruling
//! pre-approves inside `parse_xml/`; the public path stays
//! `ingestion::parse_xml::stream::normalize`. Leaf spelling, entities and
//! encoding live in [`value`].

use crate::ingestion::parse_xml::field_map::{Root, Shape, Spec};
use crate::ingestion::parse_xml::value::{leaf_value, quote};

/// How the children of an array element read.
#[derive(Debug, Clone, Copy)]
pub enum Items {
    /// Each child element is one object of this level.
    Of(Spec),
    /// Each child element holds one string (`<string>PSD</string>`).
    Strings,
}

/// What an open frame holds.
pub enum Kind {
    /// An object level of the field map; members are `"wire":value` pairs.
    Object { spec: Spec, body: String },
    /// An array; members are values.
    Array { items: Items, body: String },
    /// A leaf, gathering character data.
    Leaf { numeric: bool, text: String },
    /// A pruned subtree; `depth` counts its own nested elements so a known
    /// name inside pruned noise cannot escape the prune.
    Skip { depth: usize },
}

impl Kind {
    /// The `Copy` view of this kind.
    pub fn view(&self) -> KindView {
        match self {
            Kind::Object { spec, .. } => KindView::Object(*spec),
            Kind::Array { items, .. } => KindView::Array(*items),
            Kind::Leaf { .. } => KindView::Leaf,
            Kind::Skip { .. } => KindView::Skip,
        }
    }
}

/// Borrow-free summary of an open frame.
#[derive(Debug, Clone, Copy)]
pub enum KindView {
    Object(Spec),
    Array(Items),
    Leaf,
    Skip,
}

/// One open level of the document. `key` is the wire name the parent
/// publishes it under; `None` for an array item or a pruned subtree.
pub struct Frame {
    pub key: Option<&'static str>,
    pub kind: Kind,
}

impl Frame {
    /// Append one member to an open object or array.
    pub fn add(&mut self, key: Option<&str>, value: &str) {
        let body = match &mut self.kind {
            Kind::Object { body, .. } | Kind::Array { body, .. } => body,
            Kind::Leaf { .. } | Kind::Skip { .. } => return,
        };
        if !body.is_empty() {
            body.push(',');
        }
        if let Some(key) = key {
            body.push_str(&quote(key));
            body.push(':');
        }
        body.push_str(value);
    }

    /// The JSON this frame holds, once closed.
    pub fn value(&self) -> String {
        match &self.kind {
            Kind::Object { body, .. } => format!("{{{body}}}"),
            Kind::Array { body, .. } => format!("[{body}]"),
            Kind::Leaf { numeric, text } => leaf_value(*numeric, text),
            Kind::Skip { .. } => "null".to_string(),
        }
    }

    /// Deeper into a pruned subtree.
    pub fn descend(&mut self) {
        if let Kind::Skip { depth } = &mut self.kind {
            *depth += 1;
        }
    }

    /// One level shallower; `false` when the subtree is now complete.
    pub fn ascend(&mut self) -> bool {
        let Kind::Skip { depth } = &mut self.kind else {
            return true;
        };
        if *depth > 1 {
            *depth -= 1;
            return false;
        }
        true
    }
}

/// The root frame of one family's document.
pub fn root_frame(root: Root) -> Frame {
    let kind = match root {
        Root::Records(spec) => Kind::Array { items: Items::Of(spec), body: String::new() },
        Root::Object(spec) => Kind::Object { spec, body: String::new() },
    };
    Frame { key: None, kind }
}

/// The frame a published field opens.
pub fn container(shape: &Shape) -> Kind {
    match *shape {
        Shape::Leaf => Kind::Leaf { numeric: false, text: String::new() },
        Shape::NumericId => Kind::Leaf { numeric: true, text: String::new() },
        Shape::Object(spec) => Kind::Object { spec, body: String::new() },
        Shape::Items(spec) => Kind::Array { items: Items::Of(spec), body: String::new() },
        Shape::Strings => Kind::Array { items: Items::Strings, body: String::new() },
    }
}

/// The frame an array child opens: an item object or an item string.
pub fn item_kind(items: Items) -> Kind {
    match items {
        Items::Of(spec) => Kind::Object { spec, body: String::new() },
        Items::Strings => Kind::Leaf { numeric: false, text: String::new() },
    }
}

/// What an element that held nothing publishes.
pub fn empty_value(kind: &Kind) -> String {
    match kind {
        Kind::Object { .. } => "{}".to_string(),
        Kind::Array { .. } => "[]".to_string(),
        Kind::Leaf { .. } | Kind::Skip { .. } => "null".to_string(),
    }
}

