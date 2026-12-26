//! As much XML as Guitar Pro writes: elements, attributes and texts. All elements are in one list,
//! so that deeply nested files do no harm.

pub struct Xml<'a> {
    elements: Vec<Element<'a>>,
}

struct Element<'a> {
    name: &'a str,
    attributes: &'a str,
    text: &'a str,
    first: Option<usize>,
    next: Option<usize>,
}

/// An element and the document it is in.
#[derive(Clone, Copy)]
pub struct Node<'a> {
    xml: &'a Xml<'a>,
    index: usize,
}

impl<'a> Xml<'a> {
    pub fn parse(text: &'a str) -> Result<Self, String> {
        let damaged = || "The score in this file is damaged.".to_owned();
        let mut elements: Vec<Element<'a>> = Vec::new();
        // The elements that are open, each with the last one inside it.
        let mut open: Vec<(usize, Option<usize>)> = Vec::new();
        let mut rest = text;
        while let Some(start) = rest.find('<') {
            let before = rest[..start].trim();
            if let (Some((parent, _)), false) = (open.last(), before.is_empty()) {
                elements[*parent].text = before;
            }
            rest = &rest[start..];
            if let Some(inside) = rest.strip_prefix("<![CDATA[") {
                let end = inside.find("]]>").ok_or_else(damaged)?;
                if let Some((parent, _)) = open.last() {
                    elements[*parent].text = &inside[..end];
                }
                rest = &inside[end + 3..];
                continue;
            }
            let end = if rest.starts_with("<!--") { "-->" } else { ">" };
            let length = rest.find(end).ok_or_else(damaged)?;
            let tag = &rest[1..length];
            rest = &rest[length + end.len()..];
            if tag.starts_with(['!', '?']) {
                continue;
            }
            if let Some(name) = tag.strip_prefix('/') {
                let (closed, _) = open.pop().ok_or_else(damaged)?;
                if elements[closed].name != name.trim_end() {
                    return Err(damaged());
                }
                continue;
            }
            let (tag, empty) = tag.strip_suffix('/').map_or((tag, false), |tag| (tag, true));
            let (name, attributes) = tag.split_once(char::is_whitespace).unwrap_or((tag, ""));
            let index = elements.len();
            elements.push(Element { name, attributes, text: "", first: None, next: None });
            if let Some((parent, last)) = open.last_mut() {
                match last.replace(index) {
                    Some(last) => elements[last].next = Some(index),
                    None => elements[*parent].first = Some(index),
                }
            }
            if !empty {
                open.push((index, None));
            }
        }
        if elements.is_empty() || !open.is_empty() { Err(damaged()) } else { Ok(Self { elements }) }
    }

    pub fn root(&'a self) -> Node<'a> {
        Node { xml: self, index: 0 }
    }
}

impl<'a> Node<'a> {
    fn element(self) -> &'a Element<'a> {
        &self.xml.elements[self.index]
    }

    pub fn children(self) -> impl Iterator<Item = Node<'a>> {
        let first = self.element().first;
        std::iter::successors(first, move |index| self.xml.elements[*index].next)
            .map(move |index| Node { index, ..self })
    }

    pub fn all(self, name: &str) -> impl Iterator<Item = Node<'a>> {
        self.children().filter(move |node| node.element().name == name)
    }

    pub fn get(self, name: &str) -> Option<Node<'a>> {
        self.all(name).next()
    }

    /// The element at the end of a path with slashes.
    pub fn find(self, path: &str) -> Option<Node<'a>> {
        path.split('/').try_fold(self, Node::get)
    }

    pub fn attribute(self, name: &str) -> Option<&'a str> {
        let mut rest = self.element().attributes;
        loop {
            let (key, after) = rest.split_once('=')?;
            let mark = after.chars().next().filter(|mark| matches!(mark, '"' | '\''))?;
            let (value, after) = after[1..].split_once(mark)?;
            if key.trim() == name {
                return Some(value);
            }
            rest = after;
        }
    }

    /// As it is written. Names go through `plain`.
    pub fn text(self) -> &'a str {
        self.element().text
    }

    /// The text of the element at the end of a path.
    pub fn text_of(self, path: &str) -> &'a str {
        self.find(path).map_or("", Node::text)
    }

    /// The numbers in a text, without the words between them.
    pub fn numbers<T: std::str::FromStr>(self) -> impl Iterator<Item = T> {
        self.text().split_whitespace().filter_map(|word| word.parse().ok())
    }
}

/// Puts in the characters that XML has to describe.
pub fn plain(text: &str) -> String {
    const NAMED: [(&str, &str); 5] =
        [("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&apos;", "'"), ("&amp;", "&")];
    NAMED.iter().fold(text.to_owned(), |text, (name, letter)| text.replace(name, letter))
}
