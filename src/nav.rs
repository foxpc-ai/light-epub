use crate::{
    errors::EpubError,
    opf::SpineItem,
    xml::{Events, parse_xml},
};

use alloc::string::{String, ToString};
use alloc::vec::Vec;

#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct NavItem {
    pub title: String,
    pub href: String,
    pub spine_index: usize,
    pub children: Vec<NavItem>,
}

fn find_spine_index(href: &str, spine_items: &[SpineItem]) -> usize {
    let base_path = href.split('#').next().unwrap_or(href);

    spine_items
        .iter()
        .position(|item| item.href.ends_with(base_path))
        .unwrap_or(0)
}

pub(crate) fn parse_toc_ncx(
    content: &[u8],
    spine_items: &[SpineItem],
) -> Result<Vec<NavItem>, EpubError> {
    let document = parse_xml(content)?;
    let mut root_items = Vec::new();
    let mut stack: Vec<NavItem> = Vec::new();
    let mut in_text = false;

    for (node, entering) in Events::new(&document) {
        if node.is_text() && entering && in_text {
            if let Some(item) = stack.last_mut()
                && let Some(text) = node.text()
            {
                item.title = text.trim().to_string();
            }
        } else if node.is_element() {
            match (node.tag_name().name(), entering) {
                ("navPoint", true) => {
                    stack.push(NavItem {
                        title: String::new(),
                        href: String::new(),
                        spine_index: 0,
                        children: Vec::new(),
                    });
                }
                ("text", true) => in_text = true,
                ("text", false) => in_text = false,
                ("content", true) => {
                    if let Some(item) = stack.last_mut()
                        && let Some(href) = node.attribute("src")
                    {
                        item.spine_index = find_spine_index(href, spine_items);
                        item.href = href.to_string();
                    }
                }
                ("navPoint", false) => {
                    if let Some(finished_item) = stack.pop() {
                        if let Some(parent) = stack.last_mut() {
                            parent.children.push(finished_item);
                        } else {
                            root_items.push(finished_item);
                        }
                    }
                }
                _ => (),
            }
        }
    }
    Ok(root_items)
}

pub(crate) fn parse_nav_xhtml(
    content: &[u8],
    spine_items: &[SpineItem],
) -> Result<Vec<NavItem>, EpubError> {
    let document = parse_xml(content)?;
    let mut root_items = Vec::new();
    let mut stack: Vec<Vec<NavItem>> = Vec::new();
    stack.push(Vec::new());

    let mut in_anchor = false;
    let mut current_href = "";

    for (node, entering) in Events::new(&document) {
        if node.is_text() && entering && in_anchor {
            if let Some(text) = node.text()
                && let Some(current_level) = stack.last_mut()
            {
                current_level.push(NavItem {
                    title: text.trim().to_string(),
                    href: current_href.to_string(),
                    spine_index: find_spine_index(current_href, spine_items),
                    children: Vec::new(),
                });
            }
        } else if node.is_element() {
            match (node.tag_name().name(), entering) {
                ("ol" | "ul", true) => {
                    stack.push(Vec::new());
                }
                ("a", true) => {
                    if let Some(href) = node.attribute("href") {
                        current_href = href;
                        in_anchor = true;
                    }
                }
                ("a", false) => in_anchor = false,
                ("ol" | "ul", false) => {
                    if let Some(children) = stack.pop() {
                        if let Some(parent_level) = stack.last_mut() {
                            if let Some(last_item) = parent_level.last_mut() {
                                last_item.children = children;
                            } else {
                                root_items.extend(children);
                            }
                        } else {
                            root_items.extend(children);
                        }
                    }
                }
                _ => (),
            }
        }
    }

    if root_items.is_empty() && !stack.is_empty() {
        return Ok(stack.remove(0));
    }

    Ok(root_items)
}
