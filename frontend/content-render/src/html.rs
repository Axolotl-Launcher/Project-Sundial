// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Adds image preview actions to GPUI's native HTML image nodes.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use axlauncher_ui::{SharedString, SharedUri};
use html5ever::serialize::SerializeOpts;
use html5ever::tendril::TendrilSink as _;
use html5ever::{Attribute, LocalName, ParseOpts, QualName};
use html5ever::{local_name, ns, parse_fragment, serialize};
use markup5ever_rcdom::{Handle, Node, NodeData, RcDom, SerializableHandle};

const PREVIEW_LINK: &str = "axolotl-image-preview:";

#[derive(Clone)]
pub(super) struct ImageLinks(Arc<[PreviewImage]>);

struct PreviewImage {
    uri: SharedUri,
    name: SharedString,
}

impl ImageLinks {
    pub(super) fn prepare(source: &str, video_label: &str) -> Option<(String, Self)> {
        let dom = fragment(source);
        let root = dom.document.children.borrow().first()?.clone();
        let replaced = replace_embeds(&root, video_label);
        let mut images = Vec::new();
        wrap_images(&root, false, &mut images);
        if !replaced && images.is_empty() {
            return None;
        }
        let source = inner_html(root)?;
        Some((source, Self(images.into())))
    }

    pub(super) fn image(&self, link: &str) -> Option<(&SharedUri, &SharedString)> {
        let image = self.0.get(preview_index(link)?)?;
        Some((&image.uri, &image.name))
    }
}

fn preview_index(link: &str) -> Option<usize> {
    link.strip_prefix(PREVIEW_LINK)?.parse().ok()
}

fn wrap_images(parent: &Handle, inside_link: bool, images: &mut Vec<PreviewImage>) {
    for child in parent.children.borrow_mut().iter_mut() {
        wrap_image(child, inside_link, images);
    }
}

fn wrap_image(node: &mut Handle, inside_link: bool, images: &mut Vec<PreviewImage>) {
    let NodeData::Element { name, attrs, .. } = &node.data else {
        return;
    };
    let is_link = name.local == local_name!("a");
    if is_link {
        // Only links generated for this document may invoke preview actions.
        attrs.borrow_mut().retain(|attr| {
            attr.name.local != local_name!("href") || preview_index(attr.value.trim()).is_none()
        });
    }
    if inside_link || name.ns != ns!(html) || name.local != local_name!("img") {
        wrap_images(node, inside_link || is_link, images);
        return;
    }
    let Some(image) = preview_image(&attrs.borrow()) else {
        return;
    };
    *node = link(node.clone(), format!("{PREVIEW_LINK}{}", images.len()));
    images.push(image);
}

fn preview_image(attrs: &[Attribute]) -> Option<PreviewImage> {
    let src = attribute(attrs, local_name!("src"))?;
    if src.trim().is_empty() {
        return None;
    }
    let name = attribute(attrs, local_name!("alt"))
        .filter(|alt| !alt.trim().is_empty())
        .or_else(|| attribute(attrs, local_name!("title")))
        .unwrap_or_default();
    Some(PreviewImage {
        uri: src.to_owned().into(),
        name: name.to_owned().into(),
    })
}

fn attribute(attrs: &[Attribute], name: LocalName) -> Option<&str> {
    attrs
        .iter()
        .find(|attr| attr.name.local == name)
        .map(|attr| &*attr.value)
}

fn link(child: Handle, href: String) -> Handle {
    let wrapper = Node::new(NodeData::Element {
        name: QualName::new(None, ns!(html), local_name!("a")),
        attrs: RefCell::new(vec![Attribute {
            name: QualName::new(None, ns!(), local_name!("href")),
            value: href.into(),
        }]),
        template_contents: RefCell::new(None),
        mathml_annotation_xml_integration_point: false,
    });
    wrapper
        .parent
        .set(child.parent.replace(Some(Rc::downgrade(&wrapper))));
    wrapper.children.borrow_mut().push(child);
    wrapper
}

pub(super) fn replace_embeds(root: &Handle, label: &str) -> bool {
    let mut pending = vec![root.clone()];
    let mut changed = false;
    while let Some(parent) = pending.pop() {
        for node in parent.children.borrow_mut().iter_mut() {
            changed |= replace_node(node, label, &mut pending);
        }
    }
    changed
}

fn replace_node(node: &mut Handle, label: &str, pending: &mut Vec<Handle>) -> bool {
    if let Some(replacement) = replacement(node, label) {
        replacement.parent.set(node.parent.take());
        *node = replacement;
        return true;
    }
    if !node.children.borrow().is_empty() {
        pending.push(node.clone());
    }
    false
}

fn replacement(node: &Handle, label: &str) -> Option<Handle> {
    let NodeData::Element { name, attrs, .. } = &node.data else {
        return None;
    };
    let attrs = attrs.borrow();
    let key = match name.local {
        local_name!("iframe") => local_name!("src"),
        local_name!("a") if thumbnail(node, &attrs) => local_name!("href"),
        _ => return None,
    };
    let url = attribute(&attrs, key).and_then(super::youtube::watch_url);
    match url {
        Some(url) => Some(link(text(&format!("▶ {label} ↗")), url)),
        None if name.local == local_name!("iframe") => Some(text("")),
        None => None,
    }
}

fn thumbnail(node: &Handle, attrs: &[Attribute]) -> bool {
    let children = node.children.borrow();
    if let [child] = children.as_slice()
        && let NodeData::Text { contents } = &child.data
    {
        return attribute(attrs, "data-axolotl-thumbnail".into()).is_some()
            && attribute(attrs, local_name!("href")) == Some(&*contents.borrow());
    }
    let mut content = children.iter().filter(|child| match &child.data {
        NodeData::Text { contents } => !contents.borrow().trim().is_empty(),
        NodeData::Comment { .. } => false,
        _ => true,
    });
    matches!(content.next().map(|node| &node.data), Some(NodeData::Element { name, .. })
        if matches!(name.local, local_name!("img") | local_name!("picture")))
        && content.next().is_none()
}

fn text(value: &str) -> Handle {
    Node::new(NodeData::Text {
        contents: RefCell::new(value.into()),
    })
}

pub(super) fn fragment(source: &str) -> RcDom {
    let options = ParseOpts::default();
    let context_allows_scripting = options.tree_builder.scripting_enabled;
    parse_fragment(
        RcDom::default(),
        options,
        QualName::new(None, ns!(html), local_name!("div")),
        vec![],
        context_allows_scripting,
    )
    .one(source)
}

pub(super) fn inner_html(node: Handle) -> Option<String> {
    let mut contents = Vec::new();
    serialize(
        &mut contents,
        &SerializableHandle::from(node),
        SerializeOpts::default(),
    )
    .ok()?;
    String::from_utf8(contents).ok()
}

#[cfg(test)]
#[path = "../../../tests/frontend/content-render/src/html.rs"]
mod tests;
