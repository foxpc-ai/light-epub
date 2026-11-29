use crate::errors::EpubError;
use roxmltree::{Document, Node, ParsingOptions};

pub(crate) fn parse_xml(content: &[u8]) -> Result<Document<'_>, EpubError> {
    let text = core::str::from_utf8(content).map_err(|_| EpubError::MalformedXml)?;
    let options = ParsingOptions {
        allow_dtd: true,
        ..ParsingOptions::default()
    };
    Document::parse_with_options(text, options).map_err(|_| EpubError::MalformedXml)
}

pub(crate) struct Events<'a, 'input: 'a> {
    next: Option<(Node<'a, 'input>, bool)>,
}

impl<'a, 'input: 'a> Events<'a, 'input> {
    pub(crate) fn new(document: &'a Document<'input>) -> Self {
        Self {
            next: Some((document.root(), true)),
        }
    }
}

impl<'a, 'input: 'a> Iterator for Events<'a, 'input> {
    type Item = (Node<'a, 'input>, bool);

    fn next(&mut self) -> Option<Self::Item> {
        let (node, entering) = self.next?;
        self.next = if entering {
            Some(match node.first_child() {
                Some(child) => (child, true),
                None => (node, false),
            })
        } else if let Some(sibling) = node.next_sibling() {
            Some((sibling, true))
        } else {
            node.parent().map(|parent| (parent, false))
        };
        Some((node, entering))
    }
}
