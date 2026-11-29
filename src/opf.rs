use crate::xml::{Events, parse_xml};
use alloc::borrow::ToOwned;
use alloc::string::String;
use alloc::vec::Vec;

#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Package {
    pub title: String,
    pub author: String,
    pub spine: Option<Spine>,
    pub toc: Option<String>,
    pub cover: Option<String>,
}

#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Spine {
    pub items: Vec<SpineItem>,
}

#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct SpineItem {
    pub idref: String,
    pub href: String,
}

#[derive(Default)]
struct RawData<'a> {
    title: String,
    author: String,
    manifest: Vec<(&'a str, &'a str)>,
    spine_idrefs: Vec<&'a str>,
    toc_id: Option<&'a str>,
    cover_id: Option<&'a str>,
}

pub(crate) fn parse_package(
    opf_content: &[u8],
    base_path: &str,
    metadata_only: bool,
) -> Option<Package> {
    let document = parse_xml(opf_content).ok()?;

    #[derive(PartialEq)]
    enum State {
        None,
        Metadata,
        Manifest,
        Spine,
    }
    #[derive(PartialEq)]
    enum Field {
        None,
        Title,
        Creator,
    }

    let mut state = State::None;
    let mut field = Field::None;
    let mut raw = RawData::default();

    for (node, entering) in Events::new(&document) {
        if node.is_text() && entering && state == State::Metadata && field != Field::None {
            if let Some(text) = node.text() {
                if field == Field::Title {
                    raw.title = text.trim().to_owned();
                } else {
                    raw.author = text.trim().to_owned();
                }
            }
        } else if node.is_element() && entering {
            match (node.tag_name().name(), &state) {
                ("metadata", _) => state = State::Metadata,
                ("manifest", _) => state = State::Manifest,
                ("spine", _) => state = State::Spine,
                ("item", State::Manifest) => {
                    if let (Some(id), Some(href)) = (node.attribute("id"), node.attribute("href")) {
                        let properties = node.attribute("properties").unwrap_or("");
                        let is_nav = properties.contains("nav");
                        let is_cover = properties.contains("cover-image");
                        let is_ncx =
                            node.attribute("media-type") == Some("application/x-dtbncx+xml");
                        if is_nav || (is_ncx && raw.toc_id.is_none()) {
                            raw.toc_id = Some(id);
                        }
                        if is_cover {
                            raw.cover_id = Some(id);
                        }
                        raw.manifest.push((id, href));
                    }
                }
                ("itemref", State::Spine) if !metadata_only => {
                    if let Some(idref) = node.attribute("idref") {
                        raw.spine_idrefs.push(idref);
                    }
                }
                ("title", State::Metadata) => field = Field::Title,
                ("creator", State::Metadata) => field = Field::Creator,
                ("meta", State::Metadata) if node.attribute("name") == Some("cover") => {
                    raw.cover_id = node.attribute("content");
                }
                _ => {}
            }
        } else if node.is_element() {
            match node.tag_name().name() {
                "metadata" | "manifest" | "spine" => state = State::None,
                "title" | "creator" => field = Field::None,
                _ => {}
            }
        }
    }

    if raw.title.is_empty() && raw.spine_idrefs.is_empty() {
        return None;
    }

    let mut path_buf = [0u8; 512];

    let mut manifest = core::mem::take(&mut raw.manifest);

    let mut extract_item = |id: &str| {
        manifest
            .iter()
            .position(|(m_id, _)| *m_id == id)
            .map(|idx| manifest.swap_remove(idx))
    };

    let toc = raw
        .toc_id
        .and_then(&mut extract_item)
        .and_then(|(_, h)| resolve_path(base_path, h, &mut path_buf))
        .map(String::from);

    let cover = raw
        .cover_id
        .and_then(&mut extract_item)
        .and_then(|(_, h)| resolve_path(base_path, h, &mut path_buf))
        .map(String::from);

    let spine = if metadata_only {
        None
    } else {
        let items: Vec<SpineItem> = raw
            .spine_idrefs
            .into_iter()
            .filter_map(|id| {
                let (old_id, old_href) = extract_item(id)?;
                let res = resolve_path(base_path, old_href, &mut path_buf)?;

                Some(SpineItem {
                    idref: old_id.to_owned(),
                    href: String::from(res),
                })
            })
            .collect();
        Some(Spine { items })
    };

    Some(Package {
        title: raw.title,
        author: raw.author,
        spine,
        toc,
        cover,
    })
}

pub(crate) fn resolve_path<'a>(
    base: &str,
    relative: &str,
    output: &'a mut [u8],
) -> Option<&'a str> {
    let base_dir = if let Some(idx) = base.rfind('/') {
        &base[..idx]
    } else {
        ""
    };
    let mut cursor = 0;

    let mut push = |seg: &str| {
        if seg.is_empty() || seg == "." {
            return true;
        }
        if seg == ".." {
            let s = core::str::from_utf8(&output[..cursor]).unwrap_or("");
            cursor = s.rfind('/').unwrap_or(0);
            return true;
        }
        if cursor > 0 && output[cursor - 1] != b'/' {
            if cursor >= output.len() {
                return false;
            }
            output[cursor] = b'/';
            cursor += 1;
        }
        let b = seg.as_bytes();
        if cursor + b.len() > output.len() {
            return false;
        }
        output[cursor..cursor + b.len()].copy_from_slice(b);
        cursor += b.len();
        true
    };

    if !base_dir.is_empty() {
        for s in base_dir.split('/') {
            if !push(s) {
                return None;
            }
        }
    }
    for s in relative.split('/') {
        if !push(s) {
            return None;
        }
    }
    core::str::from_utf8(&output[..cursor]).ok()
}
