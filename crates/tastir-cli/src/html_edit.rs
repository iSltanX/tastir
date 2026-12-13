//! Local CSS edits in the text of an HTML document (the HTML adapter's side of `tastir repair`).
//!
//! The edit touches the source text only where it must, and leaves every other byte as it was:
//!
//! - [`set_style`]: declarations in one element's own `style` attribute (a declaration for the
//!   same property is replaced, the others are kept verbatim). The element's start tag is found by
//!   [`tokenize`]: the start tags of the source in order, skipping comments, doctypes and the
//!   contents of raw-text elements (`script`, `style`, `textarea`, `title`…), so the caller can pick
//!   the n-th `<tag` that the parsed document says is the element.
//! - [`insert_rule`]: one `<style data-tastir-repair>` element at the end of the head with a rule for
//!   the element's selector.
//!
//! This is a scanner of the HTML tokenizer's start tags, not a tree builder: it does not know the
//! elements the parser makes up (`html`, `head`, `body`, `tbody`) or moves (foster parenting). The
//! caller checks the count of start tags against the document's (see `probe/src/locate.ts`) and the
//! re-measurement checks the edit landed.

/// One attribute of a start tag, with its byte spans in the source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attr {
    /// Name, in ASCII lower case.
    pub name: String,
    /// Span of the whole attribute (name to the end of its value).
    pub span: (usize, usize),
    /// Span of the value's text, inside the quotes when quoted (`None` for a bare attribute).
    pub value: Option<(usize, usize)>,
    /// The quote around the value (`"` or `'`), `None` when unquoted or bare.
    pub quote: Option<char>,
}

/// A start tag, with its byte spans in the source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartTag {
    /// Tag name, in ASCII lower case.
    pub name: String,
    /// Where `<` is.
    pub start: usize,
    /// Where the tag name ends.
    pub name_end: usize,
    /// Just after `>`.
    pub end: usize,
    /// Attributes, in source order.
    pub attrs: Vec<Attr>,
}

/// A tag of the source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tag {
    /// `<name …>`.
    Start(StartTag),
    /// `</name …>`: its name (lower case) and where `<` is.
    End(String, usize),
}

/// Elements whose content the tokenizer reads as text up to their end tag.
const RAW_TEXT: [&str; 9] = [
    "script", "style", "textarea", "title", "xmp", "iframe", "noembed", "noframes", "noscript",
];

fn is_space(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | b'\r' | b'\x0c')
}

fn find(src: &[u8], from: usize, needle: &[u8]) -> Option<usize> {
    (from..=src.len().saturating_sub(needle.len())).find(|&i| src[i..].starts_with(needle))
}

/// Where the raw text of a `name` element starts to end: the next `</name` (any case) followed by
/// a space, `/` or `>`.
fn raw_text_end(src: &[u8], from: usize, name: &str) -> usize {
    let n = name.len();
    let mut i = from;
    while let Some(j) = find(src, i, b"</") {
        let tail = &src[j + 2..];
        if tail.len() > n
            && tail[..n].eq_ignore_ascii_case(name.as_bytes())
            && (is_space(tail[n]) || tail[n] == b'/' || tail[n] == b'>')
        {
            return j;
        }
        i = j + 2;
    }
    src.len()
}

/// Parse a tag from `i` (just after `<` or `</`): its name, attributes and the index after `>`.
/// `None` when the source ends inside the tag.
fn tag_body(src: &[u8], mut i: usize) -> Option<(String, usize, Vec<Attr>, usize)> {
    let name_start = i;
    while i < src.len() && !is_space(src[i]) && src[i] != b'/' && src[i] != b'>' {
        i += 1;
    }
    let name = String::from_utf8_lossy(&src[name_start..i]).to_ascii_lowercase();
    let name_end = i;
    let mut attrs = Vec::new();
    loop {
        while i < src.len() && (is_space(src[i]) || src[i] == b'/') {
            i += 1;
        }
        if i >= src.len() {
            return None;
        }
        if src[i] == b'>' {
            return Some((name, name_end, attrs, i + 1));
        }
        let a0 = i;
        i += 1; // the first character of a name may be `=`
        while i < src.len() && !is_space(src[i]) && !matches!(src[i], b'/' | b'>' | b'=') {
            i += 1;
        }
        let attr_name = String::from_utf8_lossy(&src[a0..i]).to_ascii_lowercase();
        let mut j = i;
        while j < src.len() && is_space(src[j]) {
            j += 1;
        }
        let (mut value, mut quote) = (None, None);
        if j < src.len() && src[j] == b'=' {
            j += 1;
            while j < src.len() && is_space(src[j]) {
                j += 1;
            }
            if j >= src.len() {
                return None;
            }
            if src[j] == b'"' || src[j] == b'\'' {
                let q = src[j];
                let close = (j + 1..src.len()).find(|&k| src[k] == q)?;
                value = Some((j + 1, close));
                quote = Some(q as char);
                i = close + 1;
            } else {
                let v0 = j;
                while j < src.len() && !is_space(src[j]) && src[j] != b'>' {
                    j += 1;
                }
                value = Some((v0, j));
                i = j;
            }
        }
        attrs.push(Attr {
            name: attr_name,
            span: (a0, i),
            value,
            quote,
        });
    }
}

/// The tags of an HTML source, in order. Comments, doctypes, processing instructions and the
/// contents of raw-text elements are skipped; `<plaintext>` ends the scan.
pub fn tokenize(text: &str) -> Vec<Tag> {
    let src = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(j) = find(src, i, b"<") {
        let rest = &src[j..];
        if rest.starts_with(b"<!--") {
            // `<!-->` and `<!--->` close at once; otherwise at the next `-->`.
            i = if rest[4..].starts_with(b">") {
                j + 5
            } else if rest[4..].starts_with(b"->") {
                j + 6
            } else {
                find(src, j + 4, b"-->").map_or(src.len(), |k| k + 3)
            };
        } else if rest.starts_with(b"<!") || rest.starts_with(b"<?") {
            i = find(src, j + 2, b">").map_or(src.len(), |k| k + 1);
        } else if rest.starts_with(b"</") && rest.get(2).is_some_and(u8::is_ascii_alphabetic) {
            match tag_body(src, j + 2) {
                Some((name, _, _, end)) => {
                    out.push(Tag::End(name, j));
                    i = end;
                }
                None => break,
            }
        } else if rest.get(1).is_some_and(u8::is_ascii_alphabetic) {
            let Some((name, name_end, attrs, end)) = tag_body(src, j + 1) else {
                break;
            };
            let plaintext = name == "plaintext";
            let raw = RAW_TEXT.contains(&name.as_str());
            i = end;
            if raw {
                i = raw_text_end(src, end, &name);
            }
            out.push(Tag::Start(StartTag {
                name,
                start: j,
                name_end,
                end,
                attrs,
            }));
            if plaintext {
                break;
            }
        } else {
            i = j + 1;
        }
    }
    out
}

/// The start tags named `tag` (lower case), in source order.
pub fn start_tags<'a>(tags: &'a [Tag], tag: &str) -> Vec<&'a StartTag> {
    tags.iter()
        .filter_map(|t| match t {
            Tag::Start(s) if s.name == tag => Some(s),
            _ => None,
        })
        .collect()
}

/// Decode the character references an attribute value commonly carries.
pub fn decode_attr(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(k) = rest.find('&') {
        out.push_str(&rest[..k]);
        rest = &rest[k..];
        let end = rest.find(';').filter(|&e| e <= 10);
        let decoded = end.and_then(|e| {
            let name = &rest[1..e];
            let c = match name {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                "nbsp" => Some('\u{a0}'),
                _ if name.starts_with("#x") || name.starts_with("#X") => {
                    u32::from_str_radix(&name[2..], 16)
                        .ok()
                        .and_then(char::from_u32)
                }
                _ if name.starts_with('#') => name[1..].parse().ok().and_then(char::from_u32),
                _ => None,
            };
            c.map(|c| (c, e + 1))
        });
        match decoded {
            Some((c, len)) => {
                out.push(c);
                rest = &rest[len..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Escape text for an attribute value quoted with `quote` (`"` when unquoted).
fn escape_attr(s: &str, quote: Option<char>) -> String {
    let s = s.replace('&', "&amp;");
    match quote {
        Some('\'') => s.replace('\'', "&#39;"),
        _ => s.replace('"', "&quot;"),
    }
}

/// The declarations of a style text, split at `;` outside quotes, parentheses and comments.
fn declarations(style: &str) -> Vec<&str> {
    let (mut out, mut depth, mut quote, mut start) = (Vec::new(), 0i32, None, 0);
    let b = style.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        match quote {
            Some(_) if c == b'\\' => i += 1,
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None => match c {
                b'"' | b'\'' => quote = Some(c),
                b'(' => depth += 1,
                b')' => depth -= 1,
                b'/' if b.get(i + 1) == Some(&b'*') => {
                    i = style[i + 2..].find("*/").map_or(b.len(), |k| i + 2 + k + 1);
                }
                b';' if depth <= 0 => {
                    out.push(&style[start..i]);
                    start = i + 1;
                }
                _ => {}
            },
        }
        i += 1;
    }
    out.push(&style[start.min(style.len())..]);
    out.into_iter().filter(|d| !d.trim().is_empty()).collect()
}

/// A style text without its comments (outside quotes), for reading where it ends.
fn strip_comments(style: &str) -> String {
    let mut out = String::with_capacity(style.len());
    let mut quote = None;
    let mut chars = style.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None if c == '"' || c == '\'' => quote = Some(c),
            None if c == '/' && style[i + 1..].starts_with('*') => {
                let end = style[i + 2..]
                    .find("*/")
                    .map_or(style.len(), |k| i + 2 + k + 2);
                while chars.peek().is_some_and(|(j, _)| *j < end) {
                    chars.next();
                }
                continue;
            }
            None => {}
        }
        out.push(c);
    }
    out
}

/// The property name of a declaration, in lower case.
fn property_of(decl: &str) -> String {
    decl.split(':')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase()
}

/// Set `decls` (property, value) in the `style` attribute of `tag`: declarations of the same
/// properties are removed, the others kept verbatim, and the new ones appended (so they come
/// last and win over an earlier shorthand). Returns the edited source.
pub fn set_style(src: &str, tag: &StartTag, decls: &[(String, String)]) -> String {
    let ours = decls
        .iter()
        .map(|(p, v)| format!("{p}: {v}"))
        .collect::<Vec<_>>()
        .join("; ");
    let names: Vec<String> = decls.iter().map(|(p, _)| p.to_ascii_lowercase()).collect();
    let Some(attr) = tag.attrs.iter().find(|a| a.name == "style") else {
        let insert = format!(" style=\"{}\"", escape_attr(&ours, None));
        return format!("{}{insert}{}", &src[..tag.name_end], &src[tag.name_end..]);
    };
    let raw = attr.value.map_or("", |(a, b)| &src[a..b]);
    // Declarations are read on the decoded text (`&quot;` holds a `;`); what is kept stays raw
    // when nothing is removed.
    let decoded = decode_attr(raw);
    let all = declarations(&decoded);
    let kept: Vec<&str> = all
        .iter()
        .copied()
        .filter(|d| !names.contains(&property_of(d)))
        .collect();
    let quote = attr.quote;
    // What precedes the new declarations, raw, and as CSS reads it (decoded): whether a `;`
    // already ends it is a question about the decoded text (a raw `&quot;` ends in `;` too).
    let (mut text, css) = if kept.len() == all.len() && quote.is_some() {
        (raw.trim_end().to_owned(), decoded.clone())
    } else {
        let joined = kept.iter().map(|d| d.trim()).collect::<Vec<_>>().join("; ");
        (escape_attr(&joined, quote), joined)
    };
    let css = strip_comments(&css);
    if !css.trim().is_empty() && !css.trim_end().ends_with(';') {
        text.push(';');
    }
    if !text.is_empty() && !text.ends_with(' ') {
        text.push(' ');
    }
    text.push_str(&escape_attr(&ours, quote));
    match (quote, attr.value) {
        (Some(_), Some((a, b))) => format!("{}{text}{}", &src[..a], &src[b..]),
        // Unquoted or bare: the whole attribute is rewritten, quoted.
        _ => format!(
            "{}style=\"{text}\"{}",
            &src[..attr.span.0],
            &src[attr.span.1..]
        ),
    }
}

/// Check that `property: value` is one CSS declaration and stays one wherever it is written: an
/// edit changes one property of one element. A value that closed the declaration or its rule
/// (`red; top: 0`, `red } #other { … }`) would change another property, or another element that
/// nothing watches. The value is read as CSS tokenizes it (css-syntax-3): strings, comments,
/// blocks, and unquoted `url(…)`, which holds no quote or parenthesis.
pub fn one_declaration(property: &str, value: &str) -> Result<(), String> {
    let name = property.strip_prefix("--").unwrap_or_else(|| {
        property.strip_prefix('-').unwrap_or(property) // a vendor prefix
    });
    let starts = |c: char| c.is_ascii_alphabetic() || c == '_' || !c.is_ascii();
    let continues = |c: char| starts(c) || c.is_ascii_digit() || c == '-';
    let custom = property.starts_with("--");
    if !name.chars().all(continues)
        || !name.chars().next().is_some_and(|c| custom || starts(c))
        || name.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(format!("`{property}` is not the name of a CSS property"));
    }
    let refuse = |what: &str| {
        Err(format!(
            "the value `{value}` {what}: an edit is one declaration on one element (give each \
             property an edit of its own). Nothing was measured or written"
        ))
    };
    let mut blocks: Vec<char> = Vec::new();
    let mut rest = value;
    while let Some(c) = rest.chars().next() {
        let after = &rest[c.len_utf8()..];
        match c {
            '"' | '\'' => {
                let mut escaped = false;
                let end = after.char_indices().find(|&(_, x)| {
                    let ends = !escaped && (x == c || matches!(x, '\n' | '\r' | '\u{c}'));
                    escaped = !escaped && x == '\\';
                    ends
                });
                match end {
                    Some((i, x)) if x == c => {
                        rest = &after[i + 1..];
                        continue;
                    }
                    _ => return refuse("has a string that does not end"),
                }
            }
            '/' if after.starts_with('*') => match after[1..].find("*/") {
                Some(i) => {
                    rest = &after[1 + i + 2..];
                    continue;
                }
                None => return refuse("has a comment that does not end"),
            },
            // An escape can spell any character of a name (`u\72l(`): a name that needs one can
            // be written in a string.
            '\\' => return refuse("has a backslash outside a string"),
            '{' | '}' => return refuse(&format!("holds `{c}`")),
            ';' if blocks.is_empty() => return refuse("holds `;`"),
            '(' => {
                let before = &value[..value.len() - rest.len()];
                let name_at = before.rfind(|x: char| !continues(x)).map_or(0, |i| {
                    i + before[i..].chars().next().map_or(0, char::len_utf8)
                });
                let quoted = after.trim_start().starts_with(['"', '\'']);
                if before[name_at..].eq_ignore_ascii_case("url") && !quoted {
                    let Some(end) = after.find(')') else {
                        return refuse("has a `(` that does not close");
                    };
                    let url = after[..end].trim();
                    if url.contains(['"', '\'', '(', '\\']) || url.contains(char::is_whitespace) {
                        return refuse("has a `url(…)` to quote");
                    }
                    rest = &after[end + 1..];
                    continue;
                }
                blocks.push(')');
            }
            '[' => blocks.push(']'),
            ')' | ']' if blocks.pop() != Some(c) => {
                return refuse(&format!("has a `{c}` that closes nothing"));
            }
            _ => {}
        }
        rest = after;
    }
    match blocks.pop() {
        None => Ok(()),
        Some(')') => refuse("has a `(` that does not close"),
        Some(_) => refuse("has a `[` that does not close"),
    }
}

/// Insert `<style data-tastir-repair>` with `css` at the end of the head: before `</head>`, else
/// after `<head…>`, else after `<html…>`, else after the doctype, else at the start. Returns the
/// edited source.
pub fn insert_rule(src: &str, css: &str) -> Result<String, String> {
    if css.to_ascii_lowercase().contains("</style") {
        return Err("the rule would close its own style element".into());
    }
    let tags = tokenize(src);
    let at = tags
        .iter()
        .find_map(|t| match t {
            Tag::End(name, start) if name == "head" => Some(*start),
            _ => None,
        })
        .or_else(|| start_tags(&tags, "head").first().map(|t| t.end))
        .or_else(|| start_tags(&tags, "html").first().map(|t| t.end))
        .or_else(|| {
            let lower = src.to_ascii_lowercase();
            lower
                .find("<!doctype")
                .and_then(|d| src[d..].find('>').map(|k| d + k + 1))
        })
        .unwrap_or(0);
    let block = format!("<style data-tastir-repair>\n{css}\n</style>");
    Ok(format!("{}{block}{}", &src[..at], &src[at..]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn start_tags_skip_comments_and_raw_text() {
        let src = r#"<!DOCTYPE html><!-- <p id=x> --><title>a <p> b</title><script>if (a<p) {}</script><P id="one">x</p><style>p{}</style><p class='two'>"#;
        let tags = tokenize(src);
        let ps = start_tags(&tags, "p");
        assert_eq!(ps.len(), 2);
        assert_eq!(&src[ps[0].start..ps[0].end], r#"<P id="one">"#);
        assert_eq!(ps[1].attrs[0].quote, Some('\''));
    }

    #[test]
    fn a_style_declaration_is_replaced_and_the_others_kept() {
        let src = r#"<p id="t" style="left:56px;top:64px;font-size:39px">T</p>"#;
        let tags = tokenize(src);
        let tag = start_tags(&tags, "p")[0];
        let out = set_style(src, tag, &[("left".into(), "48px".into())]);
        assert_eq!(
            out,
            r#"<p id="t" style="top:64px; font-size:39px; left: 48px">T</p>"#
        );
    }

    #[test]
    fn declarations_are_appended_verbatim_when_nothing_is_replaced() {
        let src = r#"<span class="t" style="font-family:&quot;A; B&quot;, serif">x</span>"#;
        let tags = tokenize(src);
        let out = set_style(
            src,
            start_tags(&tags, "span")[0],
            &[
                ("position".into(), "relative".into()),
                ("top".into(), "-1.5px".into()),
            ],
        );
        assert_eq!(
            out,
            r#"<span class="t" style="font-family:&quot;A; B&quot;, serif; position: relative; top: -1.5px">x</span>"#
        );
    }

    #[test]
    fn a_missing_or_unquoted_style_is_written_quoted() {
        let src = "<span class=t>x</span><b style=color:red>y</b>";
        let tags = tokenize(src);
        let out = set_style(
            src,
            start_tags(&tags, "span")[0],
            &[("top".into(), "1px".into())],
        );
        assert_eq!(
            out,
            r#"<span style="top: 1px" class=t>x</span><b style=color:red>y</b>"#
        );
        let tags = tokenize(&out);
        let out = set_style(
            &out,
            start_tags(&tags, "b")[0],
            &[("top".into(), "2px".into())],
        );
        assert!(
            out.ends_with(r#"<b style="color:red; top: 2px">y</b>"#),
            "{out}"
        );
    }

    #[test]
    fn a_rule_goes_at_the_end_of_the_head() {
        let with_head = "<html><head><title>t</title></head><body></body></html>";
        let out = insert_rule(with_head, "#a { top: 1px !important; }").unwrap();
        assert!(out.contains(
            "</title><style data-tastir-repair>\n#a { top: 1px !important; }\n</style></head>"
        ));
        let bare = "<!DOCTYPE html><html lang=en><meta charset=utf-8><main></main>";
        let out = insert_rule(bare, "x{}").unwrap();
        assert!(out.starts_with("<!DOCTYPE html><html lang=en><style data-tastir-repair>"));
        assert!(insert_rule(bare, "</style><script>").is_err());
    }

    #[test]
    fn attribute_values_decode() {
        assert_eq!(
            decode_attr("a&amp;b &quot;c&quot; &#x41;&#66; &bogus; &"),
            "a&b \"c\" AB &bogus; &"
        );
    }

    #[test]
    fn arabic_text_and_entities_in_a_replaced_style_survive() {
        let src = "<p title='زر «حفظ»' style=\"font-family:&quot;IBM Plex Sans Arabic&quot;;top:3px\">حفظ</p><p>ب</p>";
        let tags = tokenize(src);
        assert_eq!(start_tags(&tags, "p").len(), 2);
        let out = set_style(
            src,
            start_tags(&tags, "p")[0],
            &[("top".into(), "-1px".into())],
        );
        assert_eq!(
            out,
            "<p title='زر «حفظ»' style=\"font-family:&quot;IBM Plex Sans Arabic&quot;; top: -1px\">حفظ</p><p>ب</p>"
        );
        // Nothing replaced: the raw text is kept, and a separator is still added after `&quot;`
        // or after a trailing comment.
        for (style, expected) in [
            (
                "font-family:&quot;A&quot;",
                "font-family:&quot;A&quot;; top: 1px",
            ),
            ("color:red /* c */", "color:red /* c */; top: 1px"),
            ("color:red; /* c */", "color:red; /* c */ top: 1px"),
        ] {
            let src = format!("<b style=\"{style}\">x</b>");
            let tags = tokenize(&src);
            let out = set_style(
                &src,
                start_tags(&tags, "b")[0],
                &[("top".into(), "1px".into())],
            );
            assert_eq!(out, format!("<b style=\"{expected}\">x</b>"));
        }
    }

    #[test]
    fn an_edit_is_one_declaration() {
        for (property, value) in [
            ("top", "-1.5px"),
            ("-webkit-line-clamp", "2"),
            ("--brand", "1"),
            ("font-family", "\"IBM Plex Sans Arabic\", 'A; B } {', serif"),
            ("content", r#""\201C \"; }""#),
            ("width", "calc((100% - 2 * var(--gap, 8px)) / 3)"),
            ("grid-template-columns", "[start] 1fr [end]"),
            ("background", "url(data:image/png;base64,AA==) no-repeat"),
            ("background", "URL( 'a;b.png' )"),
            ("color", "red /* ; } */"),
            ("color", "red !important"),
        ] {
            assert_eq!(
                one_declaration(property, value),
                Ok(()),
                "{property}: {value}"
            );
        }
        for (value, why) in [
            ("red; letter-spacing: 3px", "holds `;`"),
            ("red !important} #cancel{clip-path:inset(50%)", "holds `}`"),
            ("{", "holds `{`"),
            ("\"x", "a string that does not end"),
            ("'x\n'", "a string that does not end"),
            ("\"x\\", "a string that does not end"),
            ("calc(1px", "a `(` that does not close"),
            ("[a", "a `[` that does not close"),
            ("1px)", "a `)` that closes nothing"),
            ("(1px]", "a `]` that closes nothing"),
            ("red /* x", "a comment that does not end"),
            ("url(a", "a `(` that does not close"),
            // Read as a string by a scanner that forgets `url(`, as two declarations by CSS.
            (
                "url(x') ; } #cancel{top:0} .q{content:')",
                "a `url(…)` to quote",
            ),
            (
                r"u\72l(x') ; } #cancel{top:0} .q{content:')",
                "a backslash outside a string",
            ),
        ] {
            let e = one_declaration("color", value).unwrap_err();
            assert!(e.contains(why), "{value}: {e}");
        }
        for property in [
            "",
            "-",
            "--",
            "1a",
            "color: red; top",
            "a b",
            "top}",
            "*zoom",
            "ا\u{a0}",
        ] {
            let e = one_declaration(property, "1px").unwrap_err();
            assert!(
                e.contains("is not the name of a CSS property"),
                "{property}: {e}"
            );
        }
    }
}
