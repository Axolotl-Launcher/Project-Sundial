// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Keep the ordered text and media blocks of a Minecraft article, away from site navigation.

use std::cell::RefCell;

use html5ever::{
    Attribute, ParseOpts, QualName, ns, parse_document,
    serialize::{SerializeOpts, serialize},
    tendril::TendrilSink,
};
use markup5ever_rcdom::{Handle, Node, NodeData, RcDom, SerializableHandle};
use url::Url;

use super::Error;

pub(super) fn extract(source: &str, base: &Url) -> Result<String, Error> {
    let dom = parse_document(RcDom::default(), ParseOpts::default()).one(source);
    // Keep the document alive while walking the handles. Dropping it detaches its subtree.
    let mut pending = Vec::new();
    push_children(&mut pending, &dom.document, false);
    let mut output = Vec::new();
    while let Some((node, inside)) = pending.pop() {
        let inside = inside || class(&node, "article-section");
        if inside && (class(&node, "article-text") || class(&node, "article-media")) {
            append(node, base, &mut output)?;
            continue;
        }
        push_children(&mut pending, &node, inside);
    }
    if output.is_empty() {
        return Err(Error::InvalidResponse);
    }
    String::from_utf8(output).map_err(|_| Error::InvalidResponse)
}

fn push_children(pending: &mut Vec<(Handle, bool)>, parent: &Handle, inside: bool) {
    pending.extend(
        parent
            .children
            .borrow()
            .iter()
            .rev()
            .map(|n| (n.clone(), inside)),
    );
}

fn class(node: &Handle, value: &str) -> bool {
    let NodeData::Element { attrs, .. } = &node.data else {
        return false;
    };
    attrs.borrow().iter().any(|attr| {
        *attr.name.local == *"class"
            && attr
                .value
                .split_ascii_whitespace()
                .any(|word| word == value)
    })
}

fn append(node: Handle, base: &Url, output: &mut Vec<u8>) -> Result<(), Error> {
    if !clean_children(&node, base, 0) {
        return Ok(());
    }
    serialize(
        &mut *output,
        &SerializableHandle::from(node),
        SerializeOpts::default(),
    )
    .map_err(|_| Error::InvalidResponse)?;
    if output.len() > 2 * 1024 * 1024 {
        return Err(Error::InvalidResponse);
    }
    output.push(b'\n');
    Ok(())
}

fn clean_children(parent: &Handle, base: &Url, depth: usize) -> bool {
    let mut children = parent.children.borrow_mut();
    if depth >= 64 {
        children.clear();
        return false;
    }
    let linked_image = match &parent.data {
        NodeData::Element { name, attrs, .. } if *name.local == *"a" && depth > 0 => {
            children.iter().any(is_thumbnail).then_some(attrs)
        }
        _ => None,
    };
    let mut visible = false;
    children.retain(|child| keep(child, base, &mut visible));
    for child in children.iter() {
        visible |= clean_children(child, base, depth + 1);
    }
    visible
        || linked_image.is_some_and(|attrs| restore_link(&mut attrs.borrow_mut(), &mut children))
}

fn is_thumbnail(node: &Handle) -> bool {
    matches!(&node.data, NodeData::Element { name, .. }
        if matches!(name.local.as_ref(), "img" | "picture"))
}

// Keep the sanitized destination when filtering the poster removed the whole label.
// The renderer alone decides whether this URL identifies a supported video.
fn restore_link(attrs: &mut Vec<Attribute>, children: &mut Vec<Handle>) -> bool {
    let Some(href) = attrs.iter().find(|a| *a.name.local == *"href") else {
        return false;
    };
    children.clear();
    children.push(Node::new(NodeData::Text {
        contents: RefCell::new(href.value.clone()),
    }));
    attrs.push(Attribute {
        name: QualName::new(None, ns!(), "data-axolotl-thumbnail".into()),
        value: "".into(),
    });
    true
}

fn keep(node: &Handle, base: &Url, visible: &mut bool) -> bool {
    if let NodeData::Text { contents } = &node.data {
        *visible |= !contents.borrow().trim().is_empty();
        return true;
    }
    let NodeData::Element { name, attrs, .. } = &node.data else {
        return false;
    };
    let tag = name.local.as_ref();
    let mut attrs = attrs.borrow_mut();
    match tag {
        "img" | "iframe" | "a" => {
            let key = if tag == "a" { "href" } else { "src" };
            attrs.retain(|a| {
                matches!(a.name.local.as_ref(), "title" | "alt") || *a.name.local == *key
            });
            let Some(attr) = attrs.iter_mut().find(|a| *a.name.local == *key) else {
                return tag == "a";
            };
            let Some(url) = web_asset(base, &attr.value, tag) else {
                attrs.clear();
                return tag == "a";
            };
            attr.value = url.as_str().into();
            *visible |= tag != "a";
        }
        "div" | "span" | "p" | "br" | "hr" | "b" | "strong" | "em" | "i" | "u" | "s" | "sup"
        | "sub" | "code" | "pre" | "blockquote" | "ul" | "ol" | "li" | "h1" | "h2" | "h3"
        | "h4" | "h5" | "h6" | "figure" | "figcaption" | "picture" | "table" | "thead"
        | "tbody" | "tr" | "td" | "th" => attrs.clear(),
        _ => return false,
    }
    true
}

fn web_asset(base: &Url, raw: &str, tag: &str) -> Option<Url> {
    let url = base.join(raw.trim()).ok()?;
    if raw.trim().is_empty() || !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    let allowed = match tag {
        "img" => super::super::minecraft_site(&url),
        "iframe" => url.scheme() == "https",
        _ => matches!(url.scheme(), "http" | "https"),
    };
    allowed.then_some(url)
}

#[cfg(test)]
#[path = "../../../../../../tests/backend/owners/content/catalog/src/news/body.rs"]
mod tests;
