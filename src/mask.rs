//! Masks with the syntax of Mp3tag: `$num(%track%,2). %title%`.
//!
//! A `/` separates folders. A part in square brackets disappears when a field inside it is empty.
//! Functions: `$num(x,n)`, `$upper(x)`, `$lower(x)`, `$caps(x)`, `$left(x,n)`.
//! Read the other way round, a mask takes the fields out of a file name; `%dummy%` skips a piece of it.

use crate::field::{Field, Values};
use regex::Regex;
use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
enum Node {
    Text(String),
    Field(Field),
    /// The name of the file as it is now, without extension.
    FileName,
    /// The name of the folder the file is in.
    Folder,
    Dummy,
    Optional(Vec<Node>),
    Call(Func, Vec<Node>, usize),
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Func {
    Num,
    Upper,
    Lower,
    Caps,
    Left,
}

/// Why a mask cannot be used, as a key of the interface texts, with the piece at fault.
#[derive(Debug, Clone, PartialEq)]
pub struct MaskError {
    pub key: &'static str,
    pub detail: String,
}

fn err<T>(key: &'static str, detail: impl Into<String>) -> Result<T, MaskError> {
    Err(MaskError {
        key,
        detail: detail.into(),
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct Mask(Vec<Node>);

struct Parser {
    chars: Vec<char>,
    at: usize,
}

impl Parser {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.at).copied()
    }

    fn nodes(&mut self, stop: &[char]) -> Result<Vec<Node>, MaskError> {
        let mut out: Vec<Node> = Vec::new();
        let mut text = String::new();
        let flush = |text: &mut String, out: &mut Vec<Node>| {
            if !text.is_empty() {
                out.push(Node::Text(std::mem::take(text)));
            }
        };
        while let Some(c) = self.peek() {
            if stop.contains(&c) {
                break;
            }
            self.at += 1;
            match c {
                '%' => {
                    let name = self.until('%')?;
                    if name.is_empty() {
                        text.push('%');
                        continue;
                    }
                    flush(&mut text, &mut out);
                    out.push(match name.to_ascii_lowercase().as_str() {
                        "_filename" => Node::FileName,
                        "_directory" => Node::Folder,
                        "dummy" => Node::Dummy,
                        key => match Field::from_key(key) {
                            Some(f) => Node::Field(f),
                            None => return err("mask_unknown_field", format!("%{name}%")),
                        },
                    });
                }
                '[' => {
                    flush(&mut text, &mut out);
                    let inner = self.nodes(&[']'])?;
                    if self.peek() != Some(']') {
                        return err("mask_unclosed", "[");
                    }
                    self.at += 1;
                    out.push(Node::Optional(inner));
                }
                '$' => {
                    flush(&mut text, &mut out);
                    out.push(self.call()?);
                }
                '\\' => text.push('/'),
                c => text.push(c),
            }
        }
        flush(&mut text, &mut out);
        Ok(out)
    }

    fn until(&mut self, end: char) -> Result<String, MaskError> {
        let start = self.at;
        while let Some(c) = self.peek() {
            self.at += 1;
            if c == end {
                return Ok(self.chars[start..self.at - 1].iter().collect());
            }
        }
        err("mask_unclosed", end)
    }

    fn call(&mut self) -> Result<Node, MaskError> {
        let name = self.until('(')?;
        let func = match name.to_ascii_lowercase().as_str() {
            "num" => Func::Num,
            "upper" => Func::Upper,
            "lower" => Func::Lower,
            "caps" => Func::Caps,
            "left" => Func::Left,
            _ => return err("mask_unknown_function", format!("${name}")),
        };
        let inner = self.nodes(&[',', ')'])?;
        let mut n = 0;
        if self.peek() == Some(',') {
            self.at += 1;
            let digits = self.until(')')?;
            n = match digits.trim().parse() {
                Ok(n) => n,
                Err(_) => return err("mask_not_a_number", digits),
            };
        } else if self.peek() == Some(')') {
            self.at += 1;
        } else {
            return err("mask_unclosed", "(");
        }
        Ok(Node::Call(func, inner, n))
    }
}

/// Takes out of a value what cannot be part of a file name on the systems people move music between.
fn clean(value: &str) -> String {
    // "Estate: Presto" reads better as "Estate - Presto".
    value
        .replace(": ", " - ")
        .chars()
        .filter_map(|c| match c {
            '/' | '\\' | ':' | '|' => Some('-'),
            '*' | '?' | '"' | '<' | '>' => None,
            c if c.is_control() => None,
            c => Some(c),
        })
        .collect()
}

/// "3/12" is track 3 of 12: a name wants the 3.
pub fn first_number(value: &str) -> &str {
    value.split('/').next().unwrap_or("").trim()
}

pub fn title_case(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut start = true;
    for c in s.chars() {
        if start && c.is_alphanumeric() {
            out.extend(c.to_uppercase());
            start = false;
        } else {
            out.extend(c.to_lowercase());
            // An apostrophe does not start a word: "Don't", not "Don'T".
            start = !(c.is_alphanumeric() || c == '\'' || c == '’');
        }
    }
    out
}

impl Mask {
    pub fn parse(s: &str) -> Result<Mask, MaskError> {
        let mut p = Parser {
            chars: s.chars().collect(),
            at: 0,
        };
        let nodes = p.nodes(&[])?;
        if nodes.is_empty() {
            return err("mask_empty", "");
        }
        Ok(Mask(nodes))
    }

    /// The new name, folders included and extension left out. `None` when a field outside square brackets is empty, or
    /// when nothing usable is left.
    pub fn render(&self, values: &Values, path: &Path) -> Option<String> {
        let (text, missing) = render(&self.0, values, path);
        // Without its number "$num(%track%,2). %title%" would give ". Title", which is a hidden file.
        if missing {
            return None;
        }
        let parts: Vec<String> = text
            .split('/')
            .map(|p| p.split_whitespace().collect::<Vec<_>>().join(" "))
            // "...And Justice for All" would be a hidden folder, and Windows drops the dots at the end.
            .map(|p| shorten(p.trim_matches(['.', ' ']), 240).to_string())
            .collect();
        let usable = parts.iter().all(|p| !p.is_empty() && !p.chars().all(|c| c == '.'));
        usable.then(|| parts.join("/"))
    }

    /// Reads the fields out of the path of a file. The mask looks at as many folders as the `/` it has.
    pub fn reader(&self) -> Result<Reader, MaskError> {
        let mut pattern = String::from("^");
        let mut fields = Vec::new();
        let mut depth = 0;
        for node in &self.0 {
            match node {
                Node::Text(t) => {
                    depth += t.matches('/').count();
                    pattern.push_str(&regex::escape(t));
                }
                Node::Field(f) => {
                    if fields.contains(f) {
                        return err("mask_twice", format!("%{}%", f.key()));
                    }
                    fields.push(*f);
                    pattern.push_str(match f {
                        Field::Track | Field::Disc => r"\s*(\d+)\s*",
                        Field::Year => r"\s*(\d{4})\s*",
                        _ => "([^/]+?)",
                    });
                }
                Node::Dummy => pattern.push_str("[^/]*?"),
                _ => return err("mask_not_for_reading", ""),
            }
        }
        pattern.push('$');
        if fields.is_empty() {
            return err("mask_no_field", "");
        }
        match Regex::new(&pattern) {
            Ok(regex) => Ok(Reader { regex, fields, depth }),
            Err(e) => err("mask_empty", e.to_string()),
        }
    }
}

/// Cuts at a character boundary so that the text takes at most `max` bytes.
fn shorten(s: &str, max: usize) -> &str {
    if s.len() <= max {
        return s;
    }
    let mut end = max;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    s[..end].trim_end()
}

/// The text, and whether a field in it was empty.
fn render(nodes: &[Node], v: &Values, path: &Path) -> (String, bool) {
    let mut out = String::new();
    let mut missing = false;
    for n in nodes {
        match n {
            // What is typed in the mask has to do as a name as well; there a "/" is a folder.
            Node::Text(t) => out.push_str(&t.split('/').map(clean).collect::<Vec<_>>().join("/")),
            Node::Field(f) => {
                let raw = v.get(*f);
                let value = match f {
                    Field::Track | Field::Disc => first_number(raw),
                    _ => raw,
                };
                let value = clean(value);
                missing |= value.trim().is_empty();
                out.push_str(value.trim());
            }
            Node::FileName => {
                out.push_str(&clean(&path.file_stem().unwrap_or_default().to_string_lossy()));
            }
            Node::Folder => {
                let dir = path.parent().and_then(Path::file_name).unwrap_or_default();
                out.push_str(&clean(&dir.to_string_lossy()));
            }
            Node::Dummy => {}
            Node::Optional(inner) => {
                let (text, empty) = render(inner, v, path);
                if !empty {
                    out.push_str(&text);
                }
            }
            Node::Call(func, inner, n) => {
                let (text, empty) = render(inner, v, path);
                missing |= empty;
                match func {
                    Func::Num => match first_number(&text).parse::<u64>() {
                        Ok(x) => out.push_str(&format!("{x:0width$}", width = (*n).min(9))),
                        Err(_) => out.push_str(&text),
                    },
                    Func::Upper => out.push_str(&text.to_uppercase()),
                    Func::Lower => out.push_str(&text.to_lowercase()),
                    Func::Caps => out.push_str(&title_case(&text)),
                    Func::Left => out.extend(text.chars().take(*n)),
                }
            }
        }
    }
    (out, missing)
}

pub struct Reader {
    regex: Regex,
    fields: Vec<Field>,
    depth: usize,
}

impl Reader {
    pub fn read(&self, path: &Path) -> Option<Vec<(Field, String)>> {
        let mut parts = vec![path.file_stem()?.to_string_lossy().into_owned()];
        let mut dir = path.parent();
        for _ in 0..self.depth {
            let d = dir?;
            parts.push(d.file_name()?.to_string_lossy().into_owned());
            dir = d.parent();
        }
        parts.reverse();
        let name = parts.join("/");
        let caps = self.regex.captures(&name)?;
        Some(
            self.fields
                .iter()
                .zip(1..)
                .map(|(f, i)| {
                    let text = caps.get(i).map_or("", |m| m.as_str()).trim();
                    let text = match f {
                        // "01" is track 1.
                        Field::Track | Field::Disc => match text.trim_start_matches('0') {
                            "" => "0",
                            t => t,
                        },
                        _ => text,
                    };
                    // Underscores stand for spaces in names that avoid them.
                    let text = if text.contains(' ') {
                        text.to_string()
                    } else {
                        text.replace('_', " ")
                    };
                    (*f, text)
                })
                .collect(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song() -> Values {
        let mut v = Values::default();
        v.set(Field::Title, "Estate: Presto");
        v.set(Field::Artist, "Vivaldi");
        v.set(Field::Album, "Le quattro stagioni");
        v.set(Field::Track, "6/12");
        v
    }

    fn name(mask: &str) -> Option<String> {
        Mask::parse(mask)
            .unwrap()
            .render(&song(), Path::new("/music/old name.flac"))
    }

    #[test]
    fn writes_names() {
        assert_eq!(name("$num(%track%,2). %title%").unwrap(), "06. Estate - Presto");
        assert_eq!(
            name("%artist%/%album%/%track% - %title%").unwrap(),
            "Vivaldi/Le quattro stagioni/6 - Estate - Presto"
        );
        assert_eq!(name("%title%[ (%year%)]").unwrap(), "Estate - Presto");
        assert_eq!(
            name("$upper(%artist%) %_filename% %_directory%").unwrap(),
            "VIVALDI old name music"
        );
        assert_eq!(name("%genre%"), None);
        assert_eq!(name("%genre%. %title%"), None);
        assert_eq!(name("[%genre%. ]%title%").unwrap(), "Estate - Presto");
        assert_eq!(name("../%title%"), None, "a name cannot climb out of the folder");
        assert_eq!(name("%artist%/%genre%/%title%"), None);
        assert_eq!(name("%artist%: %title%?").unwrap(), "Vivaldi - Estate - Presto");
        let mut v = song();
        v.set(Field::Album, "...And Justice for All");
        let hidden = Mask::parse("%album%/%title%").unwrap();
        assert_eq!(
            hidden.render(&v, Path::new("/m/x.mp3")).unwrap(),
            "And Justice for All/Estate - Presto"
        );
    }

    #[test]
    fn says_what_is_wrong() {
        let key = |m: &str| Mask::parse(m).unwrap_err().key;
        assert_eq!(key("%titolo%"), "mask_unknown_field");
        assert_eq!(key("%title"), "mask_unclosed");
        assert_eq!(key("[%title%"), "mask_unclosed");
        assert_eq!(key("$num(%track%,x)"), "mask_not_a_number");
        assert_eq!(key("$foo(1)"), "mask_unknown_function");
        assert_eq!(key(""), "mask_empty");
    }

    #[test]
    fn reads_names() {
        let read = |m: &str, p: &str| Mask::parse(m).unwrap().reader().unwrap().read(Path::new(p));
        assert_eq!(
            read("%track% - %title%", "/m/03 - Largo - live.flac").unwrap(),
            vec![(Field::Track, "3".into()), (Field::Title, "Largo - live".into())]
        );
        assert_eq!(
            read("%artist%/%dummy%/%track%. %title%", "/m/Satie/x/1. Lent.mp3").unwrap()[0],
            (Field::Artist, "Satie".into())
        );
        assert_eq!(read("%track% - %title%", "/m/Largo.flac"), None);
        assert_eq!(read("%title%", "/m/gymnopedie_n_1.mp3").unwrap()[0].1, "gymnopedie n 1");
    }

    #[test]
    fn capitals() {
        assert_eq!(title_case("don't stop THE music"), "Don't Stop The Music");
    }
}
