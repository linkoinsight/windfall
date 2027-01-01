//! HTML as it is found on the net, made into a tree. What is left open is closed where a browser would close it, near enough for reading.
use std::borrow::Cow;

/// Sorted, for looking up. What is not here is a tag of the page's own, and stands in the tree without a name.
const TAGS: [&str; 88] = ["a", "abbr", "address", "area", "article", "aside", "audio", "b", "base", "blockquote", "body", "br", "button", "caption", "center", "cite", "code", "col", "colgroup", "dd", "del", "details", "dialog", "div", "dl", "dt", "em", "embed", "fieldset", "figcaption", "figure", "font", "footer", "form", "frame", "frameset", "h1", "h2", "h3", "h4", "h5", "h6", "head", "header", "hgroup", "hr", "html", "i", "iframe", "img", "input", "kbd", "label", "legend", "li", "link", "main", "menu", "meta", "nav", "noscript", "object", "ol", "optgroup", "option", "p", "pre", "script", "search", "section", "select", "source", "span", "strong", "style", "sub", "summary", "sup", "svg", "table", "tbody", "td", "template", "textarea", "tfoot", "th", "thead", "time"];
const MORE: [&str; 8] = ["title", "tr", "track", "tt", "u", "ul", "video", "wbr"];
fn known(tag: &str) -> &'static str {
    let mut b = [0u8; 12];
    let Some(small) = b.get_mut(..tag.len()) else { return "" };
    small.copy_from_slice(tag.as_bytes());
    small.make_ascii_lowercase();
    let Ok(s) = std::str::from_utf8(small) else { return "" };
    TAGS.binary_search(&s).ok().and_then(|i| TAGS.get(i)).or_else(|| MORE.iter().find(|m| **m == s)).copied().unwrap_or("")
}
const KEPT: [&str; 20] = ["alt", "aria-hidden", "aria-label", "aria-level", "charset", "class", "colspan", "content", "datetime", "hidden", "href", "http-equiv", "id", "name", "property", "role", "src", "style", "title", "type"];

pub fn is_void(tag: &str) -> bool { matches!(tag, "area" | "base" | "br" | "col" | "embed" | "hr" | "img" | "input" | "link" | "meta" | "source" | "track" | "wbr" | "frame") }
/// What stands on lines of its own.
pub fn is_block(tag: &str) -> bool {
    matches!(tag, "address" | "article" | "aside" | "blockquote" | "body" | "caption" | "center" | "dd" | "details" | "dialog" | "div" | "dl" | "dt" | "fieldset" | "figcaption" | "figure" | "footer" | "form" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "header" | "hgroup" | "hr" | "html" | "legend" | "li" | "main" | "menu" | "nav" | "ol" | "p" | "pre" | "search" | "section" | "summary" | "table" | "tbody" | "td" | "tfoot" | "th" | "thead" | "tr" | "ul")
}

#[derive(Debug, Default)]
pub struct Node<'a> { /** "" for one the page has made up, "#" for text. */ pub tag: &'static str, pub text: Cow<'a, str>, attrs: Vec<(&'static str, Cow<'a, str>)>, pub kids: Vec<u32>, pub above: u32 }
impl Node<'_> {
    pub fn get(&self, name: &str) -> &str { self.attrs.iter().find(|a| a.0 == name).map_or("", |a| &a.1) }
    pub fn has(&self, name: &str) -> bool { self.attrs.iter().any(|a| a.0 == name) }
}
/// Node 0 holds all the others. One stands always before what is in it.
pub struct Tree<'a> { pub nodes: Vec<Node<'a>>, /** How much script there is, for pages that are nothing without. */ pub scripts: usize }

const ENTITIES: [(&str, &str); 104] = [("amp", "&"), ("lt", "<"), ("gt", ">"), ("quot", "\""), ("apos", "'"), ("nbsp", " "), ("shy", ""), ("ensp", " "), ("emsp", " "), ("thinsp", " "), ("zwnj", ""), ("zwj", ""), ("lrm", ""), ("rlm", ""), ("ndash", "–"), ("mdash", "—"), ("lsquo", "‘"), ("rsquo", "’"), ("sbquo", "‚"), ("ldquo", "“"), ("rdquo", "”"), ("bdquo", "„"), ("laquo", "«"), ("raquo", "»"), ("lsaquo", "‹"), ("rsaquo", "›"), ("hellip", "…"), ("bull", "•"), ("middot", "·"), ("copy", "©"), ("reg", "®"), ("trade", "™"), ("deg", "°"), ("plusmn", "±"), ("times", "×"), ("divide", "÷"), ("minus", "−"), ("frac12", "½"), ("frac14", "¼"), ("frac34", "¾"), ("sup2", "²"), ("sup3", "³"), ("micro", "µ"), ("para", "¶"), ("sect", "§"), ("euro", "€"), ("pound", "£"), ("yen", "¥"), ("cent", "¢"), ("larr", "←"), ("rarr", "→"), ("uarr", "↑"), ("darr", "↓"), ("harr", "↔"), ("ne", "≠"), ("le", "≤"), ("ge", "≥"), ("asymp", "≈"), ("infin", "∞"), ("sum", "∑"), ("radic", "√"), ("alpha", "α"), ("beta", "β"), ("gamma", "γ"), ("delta", "δ"), ("lambda", "λ"), ("mu", "μ"), ("pi", "π"), ("sigma", "σ"), ("omega", "ω"), ("iexcl", "¡"), ("iquest", "¿"), ("dagger", "†"), ("check", "✓"), ("star", "☆"), ("starf", "★"), ("ordm", "º"), ("ordf", "ª"), ("szlig", "ß"), ("aelig", "æ"), ("AElig", "Æ"), ("oslash", "ø"), ("Oslash", "Ø"), ("aring", "å"), ("Aring", "Å"), ("auml", "ä"), ("Auml", "Ä"), ("ouml", "ö"), ("Ouml", "Ö"), ("uuml", "ü"), ("Uuml", "Ü"), ("eacute", "é"), ("Eacute", "É"), ("ccedil", "ç"), ("ntilde", "ñ"), ("oelig", "œ"), ("eth", "ð"), ("thorn", "þ"), ("scaron", "š"), ("zcaron", "ž"), ("newline", "\n"), ("tab", " "), ("num", "#"), ("vert", "|")];
/// A letter and what stands on it: "egrave".
const MARKS: [(&str, char); 6] = [("grave", '\u{300}'), ("acute", '\u{301}'), ("circ", '\u{302}'), ("tilde", '\u{303}'), ("uml", '\u{308}'), ("caron", '\u{30C}')];

pub fn decode(s: &str) -> Cow<'_, str> {
    if !s.contains('&') { return s.into(); }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let from = &rest[i + 1..];
        let long = from.bytes().take(32).position(|b| !(b.is_ascii_alphanumeric() || b == b'#')).unwrap_or(from.len().min(32));
        let name = from.get(..long).unwrap_or("");
        let end = &from[name.len()..];
        let c = if let Some(n) = name.strip_prefix('#') {
            let n = match n.strip_prefix(['x', 'X']) { Some(h) => u32::from_str_radix(h, 16), None => n.parse() }.ok();
            // Old pages mean the letters of Windows with these.
            n.and_then(|n| match n { 0x80..=0x9F => "€\u{81}‚ƒ„…†‡ˆ‰Š‹Œ\u{8d}Ž\u{8f}\u{90}‘’“”•–—˜™š›œ\u{9d}žŸ".chars().nth(n as usize - 0x80), 0 => None, n => char::from_u32(n) }).map(|c| Cow::Owned(c.to_string()))
        } else if let Some(e) = ENTITIES.iter().find(|e| e.0 == name) { Some(Cow::Borrowed(e.1)) }
        else if end.starts_with(';') && let Some((l, m)) = MARKS.iter().find_map(|(m, c)| name.strip_suffix(m).filter(|l| l.len() == 1).map(|l| (l, *c))) { Some(Cow::Owned(joined(l, m))) } else { None };
        match c { Some(c) => { out.push_str(&c); rest = end.strip_prefix(';').unwrap_or(end); } None => { out.push('&'); rest = from; } }
    }
    out.push_str(rest);
    out.into()
}
fn joined(l: &str, mark: char) -> String {
    let with = match mark { '\u{300}' => "àèìòùÀÈÌÒÙ", '\u{301}' => "áéíóúýÁÉÍÓÚÝ", '\u{302}' => "âêîôûÂÊÎÔÛ", '\u{303}' => "ãõÃÕ", '\u{308}' => "äëïöüÿÄËÏÖÜ", _ => "čřěČŘĚ" };
    let of = match mark { '\u{300}' | '\u{302}' => "aeiouAEIOU", '\u{301}' => "aeiouyAEIOUY", '\u{303}' => "aoAO", '\u{308}' => "aeiouyAEIOU", _ => "creCRE" };
    of.chars().position(|c| l.starts_with(c)).and_then(|i| with.chars().nth(i)).map_or_else(|| l.to_string(), |c| c.to_string())
}

/// Where in `b`, from `at` on, the end tag of that name begins. Letters big or small.
fn end_of(b: &[u8], at: usize, tag: &str) -> usize {
    let t = tag.as_bytes();
    let mut i = at;
    while let Some(n) = b.get(i..).and_then(|r| r.windows(2).position(|w| w == b"</")) {
        i += n;
        if b.get(i + 2..i + 2 + t.len()).is_some_and(|w| w.eq_ignore_ascii_case(t)) && b.get(i + 2 + t.len()).is_none_or(|c| !c.is_ascii_alphanumeric()) { return i; }
        i += 2;
    }
    b.len()
}

/// Deeper than this nothing is put inside anything else: a page can nest as deep as it likes, and we cannot.
const DEEP: usize = 180;

pub fn parse(s: &str) -> Tree<'_> {
    let b = s.as_bytes();
    let mut t = Tree { nodes: vec![Node::default()], scripts: 0 };
    let mut open: Vec<(u32, &'static str)> = vec![(0, "html")];
    let mut i = 0;
    fn add<'a>(t: &mut Tree<'a>, open: &[(u32, &'static str)], mut n: Node<'a>) -> u32 {
        let id = t.nodes.len() as u32;
        n.above = open.last().map_or(0, |o| o.0);
        if let Some(a) = t.nodes.get_mut(n.above as usize) { a.kids.push(id); }
        t.nodes.push(n);
        id
    }
    while i < b.len() && t.nodes.len() < 400_000 {
        let next = b[i..].iter().position(|c| *c == b'<').map_or(b.len(), |n| i + n);
        // A "<" that begins nothing is text.
        let is_tag = b.get(next + 1).is_some_and(|c| c.is_ascii_alphabetic() || matches!(c, b'/' | b'!' | b'?'));
        let upto = if is_tag || next >= b.len() { next } else { next + 1 };
        if upto > i { add(&mut t, &open, Node { tag: "#", text: decode(&s[i..upto]), ..Default::default() }); }
        i = upto;
        if !is_tag { continue; }
        match b[i + 1] {
            b'!' if b[i..].starts_with(b"<!--") => { i = s[i + 4..].find("-->").map_or(b.len(), |n| i + 4 + n + 3); continue; }
            b'!' if b[i..].starts_with(b"<![CDATA[") => { let e = s[i + 9..].find("]]>").map_or(b.len(), |n| i + 9 + n); add(&mut t, &open, Node { tag: "#", text: s[i + 9..e].into(), ..Default::default() }); i = (e + 3).min(b.len()); continue; }
            b'!' | b'?' => { i = b[i..].iter().position(|c| *c == b'>').map_or(b.len(), |n| i + n + 1); continue; }
            b'/' => {
                let e = b[i..].iter().position(|c| *c == b'>').map_or(b.len(), |n| i + n);
                let name = s.get(i + 2..e).unwrap_or("").split(|c: char| c.is_ascii_whitespace() || c == '/').next().unwrap_or("");
                i = (e + 1).min(b.len());
                let tag = known(name);
                if tag == "br" || tag == "p" && !open.iter().any(|o| o.1 == "p") { continue; }
                let block = is_block(tag) || tag.is_empty();
                // A word in bold does not end the paragraph it is in, and nothing reaches out of a cell.
                let stops = |o: &'static str| if block { matches!(o, "td" | "th") && !matches!(tag, "td" | "th" | "tr" | "table" | "tbody" | "thead" | "tfoot") || o == "table" && !matches!(tag, "table" | "div" | "section" | "main" | "article" | "body" | "html") } else { is_block(o) };
                for n in (1..open.len()).rev() {
                    if open[n].1 == tag { open.truncate(n); break; }
                    if stops(open[n].1) { break; }
                }
                continue;
            }
            _ => {}
        }
        // The tag itself.
        i += 1;
        let from = i;
        while i < b.len() && !b[i].is_ascii_whitespace() && b[i] != b'>' && b[i] != b'/' { i += 1; }
        let tag = known(&s[from..i]);
        let mut attrs = Vec::new();
        let mut is_shut = false;
        loop {
            while i < b.len() && (b[i].is_ascii_whitespace() || b[i] == b'/') { is_shut = b[i] == b'/'; i += 1; }
            if i >= b.len() || b[i] == b'>' { i = (i + 1).min(b.len()); break; }
            is_shut = false;
            let from = i;
            i += 1;
            while i < b.len() && !b[i].is_ascii_whitespace() && !matches!(b[i], b'=' | b'>' | b'/') { i += 1; }
            let name = &s[from..i];
            while i < b.len() && b[i].is_ascii_whitespace() { i += 1; }
            let mut value = "";
            if b.get(i) == Some(&b'=') {
                i += 1;
                while i < b.len() && b[i].is_ascii_whitespace() { i += 1; }
                match b.get(i) {
                    Some(q @ (b'"' | b'\'')) => { let e = b[i + 1..].iter().position(|c| c == q).map_or(b.len(), |n| i + 1 + n); value = &s[i + 1..e]; i = (e + 1).min(b.len()); }
                    _ => { let from = i; while i < b.len() && !b[i].is_ascii_whitespace() && b[i] != b'>' { i += 1; } value = &s[from..i]; }
                }
            }
            if let Some(k) = KEPT.iter().find(|k| k.eq_ignore_ascii_case(name)) && !attrs.iter().any(|a: &(&str, Cow<str>)| a.0 == *k) { attrs.push((*k, decode(value))); }
        }
        // What is still open and ends where this begins.
        let (ends, within): (&[&str], &[&str]) = match tag {
            "li" => (&["li"], &["ul", "ol", "menu"]), "dt" | "dd" => (&["dt", "dd"], &["dl"]), "td" | "th" => (&["td", "th"], &["tr", "table"]), "tr" => (&["tr"], &["table"]),
            "tbody" | "thead" | "tfoot" => (&["tbody", "thead", "tfoot", "caption"], &["table"]), "option" | "optgroup" => (&["option"], &["select"]), "a" => (&["a"], &["td", "th", "table", "li", "div"]), "button" => (&["button"], &["div"]), _ => (&[], &[]),
        };
        // The innermost of `ends` is closed, unless one of `within` stands before it.
        let mut close = |ends: &[&str], within: &[&str]| if let Some(n) = (1..open.len()).rev().find(|n| ends.contains(&open[*n].1) || within.contains(&open[*n].1)) && ends.contains(&open[n].1) { open.truncate(n) };
        close(ends, within);
        if is_block(tag) { close(&["p"], &["td", "th", "table", "button", "object"]); }
        match tag {
            "script" | "style" => { let e = end_of(b, i, tag); if tag == "script" { t.scripts += 1; } i = b[e..].iter().position(|c| *c == b'>').map_or(b.len(), |n| e + n + 1); continue; }
            "textarea" | "title" => {
                let e = end_of(b, i, tag);
                let id = add(&mut t, &open, Node { tag, attrs, ..Default::default() });
                add(&mut t, &[(id, tag)], Node { tag: "#", text: decode(&s[i..e]), ..Default::default() });
                i = b[e..].iter().position(|c| *c == b'>').map_or(b.len(), |n| e + n + 1);
                continue;
            }
            // Said twice, it is still the one.
            "html" | "body" | "head" if open.iter().skip(1).any(|o| o.1 == tag) => continue,
            "body" => open.retain(|o| o.1 != "head"),
            _ => {}
        }
        let id = add(&mut t, &open, Node { tag, attrs, ..Default::default() });
        if !is_void(tag) && !(is_shut && tag.is_empty()) && open.len() < DEEP { open.push((id, tag)); }
    }
    t
}

impl Tree<'_> {
    /// All text in it, in one line.
    pub fn text(&self, id: u32) -> String { let mut s = String::new(); self.gather(id, &mut s); s.split_whitespace().collect::<Vec<_>>().join(" ") }
    fn gather(&self, id: u32, out: &mut String) {
        let Some(n) = self.nodes.get(id as usize) else { return };
        if n.tag == "#" { out.push_str(&n.text); return; }
        if matches!(n.tag, "template" | "noscript" | "svg") { return; }
        for k in &n.kids { self.gather(*k, out); }
        if is_block(n.tag) || n.tag == "br" { out.push(' '); }
    }
    pub fn first(&self, tag: &str) -> Option<u32> { self.nodes.iter().position(|n| n.tag == tag).map(|i| i as u32) }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The tree written out: `div(p("a") p("b"))`.
    fn shape(s: &str) -> String {
        let t = parse(s);
        fn go(t: &Tree, id: u32, out: &mut String) { let n = &t.nodes[id as usize]; if n.tag == "#" { if !n.text.trim().is_empty() { out.push_str(&format!("\"{}\" ", n.text.trim())); } return; } out.push_str(if n.tag.is_empty() { "x" } else { n.tag }); out.push('('); for k in &n.kids { go(t, *k, out); } *out = out.trim_end().into(); out.push_str(") "); }
        let mut out = String::new();
        for k in &t.nodes[0].kids { go(&t, *k, &mut out); }
        out.trim_end().into()
    }
    #[test]
    fn known_tags_are_found() {
        assert!(TAGS.windows(2).all(|w| w[0] < w[1]) && TAGS.iter().chain(&MORE).all(|t| known(&t.to_uppercase()) == *t) && known("my-thing").is_empty() && known("averyveryverylongone").is_empty());
    }
    #[test]
    fn what_is_left_open_is_closed() {
        for (s, is) in [
            ("<p>a<p>b", "p(\"a\") p(\"b\")"), ("<ul><li>a<li>b<ul><li>c</ul><li>d</ul>", "ul(li(\"a\") li(\"b\" ul(li(\"c\"))) li(\"d\"))"), ("<table><tr><td>a<td>b<tr><td>c</table>d", "table(tr(td(\"a\") td(\"b\")) tr(td(\"c\"))) \"d\""),
            ("<p><b>a</p><p>b</b>c</p>", "p(b(\"a\")) p(\"b\" \"c\")"), ("<div>a</span></div>b", "div(\"a\") \"b\""), ("<td>x</div>y</td>", "td(\"x\" \"y\")"), ("a<br/>b<IMG src=x>c", "\"a\" br() \"b\" img() \"c\""), ("<x-y>a</x-y>b", "x(\"a\") \"b\""),
            ("<script>if (a</b) '</div>'</script>z", "\"z\""), ("<style>p{}</STYLE >z", "\"z\""), ("<!-- <p>x</p> -->z<!doctype html>", "\"z\""), ("<title>a<b</title>", "title(\"a<b\")"), ("1 < 2 <3", "\"1 <\" \"2 <\" \"3\""), ("<a href=x>a<a>b", "a(\"a\") a(\"b\")"),
        ] { assert_eq!(shape(s), is, "{s}"); }
    }
    #[test]
    fn attributes_and_letters() {
        let t = parse("<a HREF='/x?a=1&amp;b=2' class=\"a b\" data-x=1 hidden title=y&eacute;>&lt;&#229;&#x41;&#150;&ouml&nope;&egrave; &</a>");
        let n = &t.nodes[1];
        assert_eq!((n.get("href"), n.get("class"), n.has("hidden"), n.get("title")), ("/x?a=1&b=2", "a b", true, "yé"));
        assert_eq!(t.nodes[2].text, "<åA–ö&nope;è &");
    }
    #[test]
    fn nothing_breaks_it() {
        let deep = "<div>".repeat(100_000);
        assert!(parse(&deep).nodes.len() > 1000);
        for s in ["<", "</", "<a", "<a b", "<a b=", "<a b='", "<!--", "<![CDATA[", "<!", "<script", "<script>", "<title>", "&", "&#", "&#x", "&#xFFFFFFFFF;", "<å>", "<a å='ö'>å", "</å>", "<p/>x", "\u{0}<\u{0}", "<a =x>", "< a>"] { parse(s); parse(&format!("å{s}å")); }
        // Every cut of a page is a page.
        let page = "<div class='å'><p id=x>a&aring;<!-- ö --><b>ö</b><![CDATA[ä]]><script>é</script><title>ü</title></div>";
        for i in 0..page.len() { if page.is_char_boundary(i) { parse(&page[..i]); parse(&page[i..]); } }
    }
}
