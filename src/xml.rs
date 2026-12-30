//! Minimal XML parser for JUnit reports, written in pure Rust (no external crates).
//!
//! It accepts the subset of XML that JUnit reports use — declarations,
//! comments, processing instructions, CDATA, predefined and numeric character
//! references, namespaces (default and prefixed), attributes and nested
//! elements — and reports parse errors with expat-style messages and positions
//! (`"<message>: line L, column C"`, 1-based line, 0-based character column).

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Element {
    /// Element name exactly as written (prefix kept; use [`Element::local`] for the local name).
    pub tag: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<Element>,
    /// Text before the first child element (direct character data, entities resolved).
    pub text: String,
}

impl Element {
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    /// Local name: strips an ElementTree-style `{uri}` prefix or a raw `prefix:`.
    pub fn local(&self) -> &str {
        local_name(&self.tag)
    }

    /// Depth-first pre-order walk including `self` (like `Element.iter()`).
    pub fn iter_preorder<'a>(&'a self, out: &mut Vec<&'a Element>) {
        out.push(self);
        for child in &self.children {
            child.iter_preorder(out);
        }
    }
}

pub fn local_name(tag: &str) -> &str {
    if let Some(idx) = tag.rfind('}') {
        return &tag[idx + 1..];
    }
    if let Some(idx) = tag.rfind(':') {
        return &tag[idx + 1..];
    }
    tag
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XmlError {
    pub msg: String,
    pub line: usize,
    pub col: usize,
}

impl XmlError {
    pub fn new(msg: &str, line: usize, col: usize) -> XmlError {
        XmlError {
            msg: msg.to_string(),
            line,
            col,
        }
    }
}

impl fmt::Display for XmlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: line {}, column {}", self.msg, self.line, self.col)
    }
}

const PREDEFINED: &[(&str, &str)] = &[
    ("amp", "&"),
    ("lt", "<"),
    ("gt", ">"),
    ("quot", "\""),
    ("apos", "'"),
];

struct Parser {
    chars: Vec<char>,
    pos: usize,
    line: usize,
    col: usize,
}

impl Parser {
    fn new(text: &str) -> Parser {
        Parser {
            chars: text.chars().collect(),
            pos: 0,
            line: 1,
            col: 0,
        }
    }

    fn eof(&self) -> bool {
        self.pos >= self.chars.len()
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn peek_at(&self, offset: usize) -> Option<char> {
        self.chars.get(self.pos + offset).copied()
    }

    fn advance(&mut self) -> Option<char> {
        let ch = self.chars.get(self.pos).copied()?;
        self.pos += 1;
        if ch == '\n' {
            self.line += 1;
            self.col = 0;
        } else {
            self.col += 1;
        }
        Some(ch)
    }

    fn starts_with(&self, s: &str) -> bool {
        for (i, expected) in s.chars().enumerate() {
            if self.peek_at(i) != Some(expected) {
                return false;
            }
        }
        true
    }

    fn error(&self, msg: &str) -> XmlError {
        XmlError::new(msg, self.line, self.col)
    }

    fn error_at(&self, msg: &str, line: usize, col: usize) -> XmlError {
        XmlError::new(msg, line, col)
    }

    fn skip_ws(&mut self) -> bool {
        let start = self.pos;
        while let Some(ch) = self.peek() {
            if ch == ' ' || ch == '\t' || ch == '\n' || ch == '\r' {
                self.advance();
            } else {
                break;
            }
        }
        self.pos != start
    }

    fn skip_until(
        &mut self,
        terminator: &str,
        start_line: usize,
        start_col: usize,
    ) -> Result<(), XmlError> {
        // Terminator starts at the current '<' (e.g. "-->", "?>", "]]>").
        let start_tag = self.pos;
        while !self.eof() {
            if self.starts_with(terminator) {
                let _ = start_tag;
                for _ in terminator.chars() {
                    self.advance();
                }
                return Ok(());
            }
            self.advance();
        }
        Err(self.error_at("unclosed token", start_line, start_col))
    }

    fn parse_name(&mut self) -> Result<String, XmlError> {
        let Some(first) = self.peek() else {
            return Err(self.error("unclosed token"));
        };
        if !is_name_start(first) {
            return Err(self.error("not well-formed (invalid token)"));
        }
        let mut name = String::new();
        while let Some(ch) = self.peek() {
            if is_name_char(ch) {
                name.push(ch);
                self.advance();
            } else {
                break;
            }
        }
        Ok(name)
    }

    fn parse_entity(&mut self) -> Result<String, XmlError> {
        let start_line = self.line;
        let start_col = self.col;
        // current char is '&'
        self.advance();
        let mut body = String::new();
        while let Some(ch) = self.peek() {
            if ch == ';' {
                self.advance();
                break;
            }
            if ch == '<' || ch == '&' || ch.is_whitespace() {
                return Err(self.error_at(
                    "not well-formed (invalid token)",
                    start_line,
                    start_col,
                ));
            }
            body.push(ch);
            self.advance();
        }
        if self.eof() && !body.is_empty() {
            return Err(self.error_at("unclosed token", start_line, start_col));
        }
        if let Some(hex) = body.strip_prefix("#x").or_else(|| body.strip_prefix("#X")) {
            let code = u32::from_str_radix(hex, 16).ok().and_then(char::from_u32);
            return match code {
                Some(c) => Ok(c.to_string()),
                None => {
                    Err(self.error_at("not well-formed (invalid token)", start_line, start_col))
                }
            };
        }
        if let Some(dec) = body.strip_prefix('#') {
            let code = dec.parse::<u32>().ok().and_then(char::from_u32);
            return match code {
                Some(c) => Ok(c.to_string()),
                None => {
                    Err(self.error_at("not well-formed (invalid token)", start_line, start_col))
                }
            };
        }
        for (name, value) in PREDEFINED {
            if body == *name {
                return Ok((*value).to_string());
            }
        }
        Err(self.error_at("undefined entity", start_line, start_col))
    }

    fn parse_attr_value(
        &mut self,
        quote: char,
        tag_line: usize,
        tag_col: usize,
    ) -> Result<String, XmlError> {
        let mut value = String::new();
        while let Some(ch) = self.peek() {
            if ch == quote {
                self.advance();
                return Ok(value);
            }
            if ch == '<' {
                return Err(self.error("not well-formed (invalid token)"));
            }
            if ch == '&' {
                value.push_str(&self.parse_entity()?);
                continue;
            }
            if ch == '\t' || ch == '\n' || ch == '\r' {
                value.push(' ');
                self.advance();
                continue;
            }
            value.push(ch);
            self.advance();
        }
        Err(self.error_at("unclosed token", tag_line, tag_col))
    }

    fn parse_element(&mut self) -> Result<Element, XmlError> {
        let tag_line = self.line;
        let tag_col = self.col;
        // current char is '<'
        self.advance();
        let name = self.parse_name()?;
        let mut attrs: Vec<(String, String)> = Vec::new();
        loop {
            let had_ws = self.skip_ws();
            if self.eof() {
                return Err(self.error_at("unclosed token", tag_line, tag_col));
            }
            if self.starts_with("/>") {
                self.advance();
                self.advance();
                return Ok(Element {
                    tag: name,
                    attrs,
                    children: Vec::new(),
                    text: String::new(),
                });
            }
            if self.peek() == Some('>') {
                self.advance();
                break;
            }
            if !had_ws {
                return Err(self.error("not well-formed (invalid token)"));
            }
            let attr_line = self.line;
            let attr_col = self.col;
            let attr_name = self.parse_name()?;
            self.skip_ws();
            if self.peek() != Some('=') {
                return Err(self.error("not well-formed (invalid token)"));
            }
            self.advance();
            self.skip_ws();
            let quote = match self.peek() {
                Some(q @ ('"' | '\'')) => {
                    self.advance();
                    q
                }
                _ => return Err(self.error("not well-formed (invalid token)")),
            };
            let value = self.parse_attr_value(quote, tag_line, tag_col)?;
            if attrs.iter().any(|(existing, _)| existing == &attr_name) {
                return Err(self.error_at("duplicate attribute", attr_line, attr_col));
            }
            attrs.push((attr_name, value));
        }

        let mut children: Vec<Element> = Vec::new();
        let mut text = String::new();
        loop {
            if self.eof() {
                return Err(self.error("no element found"));
            }
            if self.starts_with("</") {
                let close_line = self.line;
                let close_col = self.col;
                self.advance();
                self.advance();
                let name_line = self.line;
                let name_col = self.col;
                let close_name = self.parse_name()?;
                self.skip_ws();
                if self.peek() != Some('>') {
                    if self.eof() {
                        return Err(self.error_at("unclosed token", close_line, close_col));
                    }
                    return Err(self.error("not well-formed (invalid token)"));
                }
                self.advance();
                if close_name != name {
                    return Err(self.error_at("mismatched tag", name_line, name_col));
                }
                break;
            }
            if self.starts_with("<!--") {
                let line = self.line;
                let col = self.col;
                for _ in 0..4 {
                    self.advance();
                }
                self.skip_until("-->", line, col)?;
                continue;
            }
            if self.starts_with("<![CDATA[") {
                let line = self.line;
                let col = self.col;
                for _ in 0..9 {
                    self.advance();
                }
                let text_start = self.pos;
                while !self.eof() && !self.starts_with("]]>") {
                    self.advance();
                }
                if self.eof() {
                    return Err(self.error_at("unclosed token", line, col));
                }
                let piece: String = self.chars[text_start..self.pos].iter().collect();
                if children.is_empty() {
                    text.push_str(&piece);
                }
                for _ in 0..3 {
                    self.advance();
                }
                continue;
            }
            if self.starts_with("<?") {
                let line = self.line;
                let col = self.col;
                self.advance();
                self.advance();
                self.skip_until("?>", line, col)?;
                continue;
            }
            if self.peek() == Some('<') {
                let child = self.parse_element()?;
                children.push(child);
                continue;
            }
            if self.peek() == Some('&') {
                let piece = self.parse_entity()?;
                if children.is_empty() {
                    text.push_str(&piece);
                }
                continue;
            }
            let ch = self.advance().unwrap();
            if children.is_empty() {
                text.push(ch);
            }
        }
        Ok(Element {
            tag: name,
            attrs,
            children,
            text,
        })
    }
}

fn is_name_start(ch: char) -> bool {
    ch == '_' || ch == ':' || ch.is_alphabetic() || (ch as u32) >= 0x80
}

fn is_name_char(ch: char) -> bool {
    is_name_start(ch) || ch.is_ascii_digit() || ch == '-' || ch == '.' || (ch as u32) >= 0x80
}

/// Parse an XML document and return its root element.
pub fn parse_document(text: &str) -> Result<Element, XmlError> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut parser = Parser::new(text);
    // Prolog: XML declaration, processing instructions, comments, whitespace.
    loop {
        parser.skip_ws();
        if parser.starts_with("<?") {
            let line = parser.line;
            let col = parser.col;
            parser.advance();
            parser.advance();
            parser.skip_until("?>", line, col)?;
            continue;
        }
        if parser.starts_with("<!--") {
            let line = parser.line;
            let col = parser.col;
            for _ in 0..4 {
                parser.advance();
            }
            parser.skip_until("-->", line, col)?;
            continue;
        }
        if parser.starts_with("<!DOCTYPE") {
            let line = parser.line;
            let col = parser.col;
            parser.skip_until(">", line, col)?;
            continue;
        }
        break;
    }
    if parser.eof() {
        return Err(parser.error("no element found"));
    }
    match parser.peek() {
        Some('<') => {}
        Some('&') => return Err(parser.error("not well-formed (invalid token)")),
        Some('#') => {
            // expat consumes the '#' and flags the character after it.
            parser.advance();
            if parser.eof() {
                return Err(XmlError::new("unclosed token", 1, 0));
            }
            return Err(parser.error("not well-formed (invalid token)"));
        }
        _ => return Err(parser.error("syntax error")),
    }
    let root = parser.parse_element()?;
    // Epilog: whitespace, comments, processing instructions only.
    loop {
        parser.skip_ws();
        if parser.eof() {
            break;
        }
        if parser.starts_with("<?") {
            let line = parser.line;
            let col = parser.col;
            parser.advance();
            parser.advance();
            parser.skip_until("?>", line, col)?;
            continue;
        }
        if parser.starts_with("<!--") {
            let line = parser.line;
            let col = parser.col;
            for _ in 0..4 {
                parser.advance();
            }
            parser.skip_until("-->", line, col)?;
            continue;
        }
        return Err(parser.error("junk after document element"));
    }
    let _ = &mut parser;
    Ok(root)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_simple_document() {
        let root = parse_document(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<testsuites name=\"x\">\n  <testsuite name=\"pytest\"><testcase classname=\"a\" name=\"t\" time=\"0.5\"/></testsuite>\n</testsuites>\n",
        )
        .unwrap();
        assert_eq!(root.tag, "testsuites");
        assert_eq!(root.attr("name"), Some("x"));
        let mut all = Vec::new();
        root.iter_preorder(&mut all);
        assert_eq!(all.len(), 3);
        assert_eq!(all[2].local(), "testcase");
        assert_eq!(all[2].attr("time"), Some("0.5"));
    }

    #[test]
    fn resolves_entities_and_cdata() {
        let root = parse_document(
            "<testsuite><testcase name='a&amp;b&#65;&lt;'><failure>line1&#10;line2</failure><x><![CDATA[<raw>]]></x></testcase></testsuite>",
        )
        .unwrap();
        let tc = &root.children[0];
        assert_eq!(tc.attr("name"), Some("a&bA<"));
        assert_eq!(tc.children[0].text, "line1\nline2");
        assert_eq!(tc.children[1].text, "<raw>");
    }

    #[test]
    fn attribute_value_normalises_whitespace() {
        let root = parse_document("<testsuite><testcase a='x\ty\nz'/></testsuite>").unwrap();
        assert_eq!(root.children[0].attr("a"), Some("x y z"));
    }

    #[test]
    fn comments_and_pis_are_skipped() {
        let root = parse_document(
            "<?xml version='1.0'?>\n<!-- c -->\n<testsuite><!-- inner --><testcase name='a'><?pi x?></testcase></testsuite><!-- tail -->\n",
        )
        .unwrap();
        assert_eq!(root.children.len(), 1);
        assert_eq!(root.children[0].attr("name"), Some("a"));
    }

    #[test]
    fn namespaced_elements_use_local_name() {
        let root = parse_document("<testsuites xmlns=\"http://example.com/junit\"><testsuite><testcase/></testsuite></testsuites>").unwrap();
        assert_eq!(root.local(), "testsuites");
        assert_eq!(root.children[0].children[0].local(), "testcase");
        let prefixed =
            parse_document("<a:testsuite xmlns:a='urn:x'><a:testcase/></a:testsuite>").unwrap();
        assert_eq!(prefixed.local(), "testsuite");
        assert_eq!(prefixed.children[0].local(), "testcase");
    }

    #[test]
    fn matching_error_messages_and_positions() {
        let err = parse_document("<testsuite><testcase></testsuite>").unwrap_err();
        assert_eq!(err.to_string(), "mismatched tag: line 1, column 23");
        let err = parse_document("not xml at all\n").unwrap_err();
        assert_eq!(err.to_string(), "syntax error: line 1, column 0");
        let err = parse_document("<testsuite><testcase>").unwrap_err();
        assert_eq!(err.to_string(), "no element found: line 1, column 21");
        let err = parse_document("<testsuite><testcase/></testsuite> extra").unwrap_err();
        assert_eq!(
            err.to_string(),
            "junk after document element: line 1, column 35"
        );
        let err = parse_document("<testsuite><testcase a='1' a='2'/></testsuite>").unwrap_err();
        assert_eq!(err.to_string(), "duplicate attribute: line 1, column 27");
        let err = parse_document("<testsuite><testcase/></testsuite").unwrap_err();
        assert_eq!(err.to_string(), "unclosed token: line 1, column 22");
        let err = parse_document("<testsuite>text<testcase/>&bogus;</testsuite>").unwrap_err();
        assert_eq!(err.to_string(), "undefined entity: line 1, column 26");
        let err = parse_document("<testsuite><testcase name='x></testsuite>").unwrap_err();
        assert_eq!(
            err.to_string(),
            "not well-formed (invalid token): line 1, column 29"
        );
        let err = parse_document("<testsuite><testcase name='x'").unwrap_err();
        assert_eq!(err.to_string(), "unclosed token: line 1, column 11");
        let err = parse_document("<testsuite>\n  <testcase>\n  </testsuite>").unwrap_err();
        assert_eq!(err.to_string(), "mismatched tag: line 3, column 4");
    }

    #[test]
    fn empty_and_self_closing_roots_parse() {
        let root = parse_document("<testsuites/>").unwrap();
        assert!(root.children.is_empty());
        assert_eq!(root.text, "");
    }
}
