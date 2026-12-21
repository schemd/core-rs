//! Zero-dependency S-expression parser for KiCad 6/7/8/9 files.

use crate::Diagnostic;

const MAX_NESTING_DEPTH: usize = 128;

/// A single node in a KiCad S-expression tree with its 1-based source line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sexp {
    /// Bare symbol/number or decoded quoted string.
    Atom(String, usize),
    /// Parenthesized list of child S-expressions.
    List(Vec<Sexp>, usize),
}

impl Sexp {
    /// One-based line number where this node begins.
    #[must_use]
    pub const fn line(&self) -> usize {
        match self {
            Self::Atom(_, l) | Self::List(_, l) => *l,
        }
    }

    /// Borrow atom text if this node is an [`Sexp::Atom`].
    #[must_use]
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::Atom(s, _) => Some(s),
            Self::List(_, _) => None,
        }
    }

    /// Parse this atom as `f64`.
    #[must_use]
    pub fn as_f64(&self) -> Option<f64> {
        self.as_str()?.parse::<f64>().ok().filter(|v| v.is_finite())
    }

    /// Borrow list elements if this node is an [`Sexp::List`].
    #[must_use]
    pub fn list(&self) -> Option<&[Sexp]> {
        match self {
            Self::List(items, _) => Some(items),
            Self::Atom(_, _) => None,
        }
    }

    /// Return the leading tag atom of a list node, e.g. `"symbol"` for `(symbol ...)`.
    #[must_use]
    pub fn tag(&self) -> Option<&str> {
        self.list()?.first()?.as_str()
    }

    /// Return the atom string at `index` inside a list node.
    #[must_use]
    pub fn str_at(&self, index: usize) -> Option<&str> {
        self.list()?.get(index)?.as_str()
    }

    /// Return the `f64` value at `index` inside a list node.
    #[must_use]
    pub fn f64_at(&self, index: usize) -> Option<f64> {
        self.list()?.get(index)?.as_f64()
    }

    /// Find the first direct child list with the given leading tag.
    #[must_use]
    pub fn find(&self, tag: &str) -> Option<&Sexp> {
        self.list()?
            .iter()
            .skip(1)
            .find(|child| child.tag() == Some(tag))
    }

    /// Iterate over all direct child lists with the given leading tag.
    pub fn find_all<'a>(&'a self, tag: &'a str) -> impl Iterator<Item = &'a Sexp> {
        self.list()
            .into_iter()
            .flatten()
            .skip(1)
            .filter(move |child| child.tag() == Some(tag))
    }
}

/// Parse a complete KiCad S-expression document.
pub fn parse(input: &str) -> Result<Sexp, Diagnostic> {
    let mut parser = Parser::new(input);
    parser.skip_ws();
    let node = parser.parse_node(0)?;
    parser.skip_ws();
    if !parser.is_eof() {
        return Err(Diagnostic::error(
            "sexp-trailing",
            parser.line,
            "unexpected trailing content after top-level S-expression",
        ));
    }
    Ok(node)
}

struct Parser<'a> {
    bytes: &'a [u8],
    src: &'a str,
    pos: usize,
    line: usize,
}

impl<'a> Parser<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            bytes: src.as_bytes(),
            src,
            pos: 0,
            line: 1,
        }
    }

    fn is_eof(&self) -> bool {
        self.pos >= self.bytes.len()
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn bump(&mut self) -> Option<u8> {
        let b = self.peek()?;
        self.pos += 1;
        if b == b'\n' {
            self.line += 1;
        }
        Some(b)
    }

    fn skip_ws(&mut self) {
        while let Some(b) = self.peek() {
            if b.is_ascii_whitespace() {
                self.bump();
            } else {
                break;
            }
        }
    }

    fn parse_node(&mut self, depth: usize) -> Result<Sexp, Diagnostic> {
        self.skip_ws();
        let start_line = self.line;
        match self.peek() {
            None => Err(Diagnostic::error(
                "sexp-eof",
                start_line,
                "unexpected end of file while parsing S-expression",
            )),
            Some(b'(') => {
                if depth >= MAX_NESTING_DEPTH {
                    return Err(Diagnostic::error(
                        "sexp-depth",
                        start_line,
                        format!("S-expression nesting exceeds {MAX_NESTING_DEPTH} levels"),
                    ));
                }
                self.bump(); // '('
                let mut items = Vec::new();
                loop {
                    self.skip_ws();
                    match self.peek() {
                        None => {
                            return Err(Diagnostic::error(
                                "sexp-unclosed",
                                start_line,
                                "unclosed '(' in S-expression",
                            ));
                        }
                        Some(b')') => {
                            self.bump();
                            return Ok(Sexp::List(items, start_line));
                        }
                        Some(_) => items.push(self.parse_node(depth + 1)?),
                    }
                }
            }
            Some(b')') => Err(Diagnostic::error(
                "sexp-unexpected-close",
                start_line,
                "unexpected ')' in S-expression",
            )),
            Some(b'"') => self.parse_quoted(),
            Some(_) => self.parse_bare(),
        }
    }

    fn parse_quoted(&mut self) -> Result<Sexp, Diagnostic> {
        let start_line = self.line;
        self.bump(); // '"'
        let mut out = String::new();
        while !self.is_eof() {
            let ch = self.src[self.pos..].chars().next().unwrap();
            self.pos += ch.len_utf8();
            if ch == '\n' {
                self.line += 1;
            }
            match ch {
                '"' => return Ok(Sexp::Atom(out, start_line)),
                '\\' => {
                    let Some(esc) = self.src[self.pos..].chars().next() else {
                        return Err(Diagnostic::error(
                            "sexp-unterminated-string",
                            start_line,
                            "unterminated escape sequence in quoted string",
                        ));
                    };
                    self.pos += esc.len_utf8();
                    if esc == '\n' {
                        self.line += 1;
                    }
                    match esc {
                        'n' => out.push('\n'),
                        'r' => out.push('\r'),
                        't' => out.push('\t'),
                        '"' => out.push('"'),
                        '\\' => out.push('\\'),
                        other => out.push(other),
                    }
                }
                other => out.push(other),
            }
        }
        Err(Diagnostic::error(
            "sexp-unterminated-string",
            start_line,
            "unterminated quoted string in S-expression",
        ))
    }

    fn parse_bare(&mut self) -> Result<Sexp, Diagnostic> {
        let start_line = self.line;
        let start = self.pos;
        while let Some(b) = self.peek() {
            if b.is_ascii_whitespace() || b == b'(' || b == b')' || b == b'"' {
                break;
            }
            self.bump();
        }
        Ok(Sexp::Atom(self.src[start..self.pos].to_owned(), start_line))
    }
}
