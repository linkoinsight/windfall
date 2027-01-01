//! Web pages and the bodies of mails as text: what a person would see of them, line by line.
use crate::text::{Out, any, in_charset};
use crate::xml::{replaced, sign};

const LATIN: &str = "nbsp iexcl cent pound curren yen brvbar sect uml copy ordf laquo not shy reg macr deg plusmn sup2 sup3 acute micro para middot cedil sup1 ordm raquo frac14 frac12 frac34 iquest Agrave Aacute Acirc Atilde Auml Aring AElig Ccedil Egrave Eacute Ecirc Euml Igrave Iacute Icirc Iuml ETH Ntilde Ograve Oacute Ocirc Otilde Ouml times Oslash Ugrave Uacute Ucirc Uuml Yacute THORN szlig agrave aacute acirc atilde auml aring aelig ccedil egrave eacute ecirc euml igrave iacute icirc iuml eth ntilde ograve oacute ocirc otilde ouml divide oslash ugrave uacute ucirc uuml yacute thorn yuml";
const OTHERS: &[(&str, char)] = &[("ndash", '–'), ("mdash", '—'), ("lsquo", '‘'), ("rsquo", '’'), ("sbquo", '‚'), ("ldquo", '“'), ("rdquo", '”'), ("bdquo", '„'), ("bull", '•'), ("hellip", '…'), ("euro", '€'), ("trade", '™'), ("larr", '←'), ("uarr", '↑'), ("rarr", '→'), ("darr", '↓'), ("minus", '−'), ("le", '≤'), ("ge", '≥'), ("ne", '≠'), ("asymp", '≈'), ("infin", '∞'), ("ensp", ' '), ("emsp", ' '), ("thinsp", ' '), ("zwnj", '\u{200C}'), ("zwj", '\u{200D}'), ("OElig", 'Œ'), ("oelig", 'œ'), ("Scaron", 'Š'), ("scaron", 'š'), ("lsaquo", '‹'), ("rsaquo", '›'), ("dagger", '†'), ("permil", '‰'), ("check", '✓'), ("star", '☆'), ("hearts", '♥')];
fn named(n: &str) -> Option<char> { sign(n).or_else(|| LATIN.split(' ').position(|l| l == n).and_then(|i| char::from_u32(160 + i as u32))).or_else(|| OTHERS.iter().find(|o| o.0 == n).map(|o| o.1)) }

/// In the code page the page says it is in, somewhere at its beginning.
pub fn decoded(b: &[u8]) -> String {
    let head = String::from_utf8_lossy(&b[..b.len().min(2048)]).to_ascii_lowercase();
    let said = head.split_once("charset=").map(|(_, r)| r.trim_start_matches(['"', '\'']).split(|c: char| !(c.is_ascii_alphanumeric() || "-_".contains(c))).next().unwrap_or("").to_string());
    // One that begins with the mark of Unicode is what that says, whatever stands in it.
    if b.starts_with(&[0xFF, 0xFE]) || b.starts_with(&[0xFE, 0xFF]) || b.starts_with(&[0xEF, 0xBB, 0xBF]) || said.as_deref().is_some_and(|s| s.starts_with("utf-16")) { return any(b); }
    in_charset(said.as_deref().filter(|s| !s.is_empty()), b)
}

fn attr<'a>(inside: &'a str, name: &str) -> Option<&'a str> {
    let mut rest = inside;
    while let Some(i) = rest.find('=') {
        let (n, r) = (rest[..i].trim_end(), rest[i + 1..].trim_start());
        let n = n.rsplit(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '/')).next().unwrap_or("");
        let (v, after) = match r.chars().next() { Some(q @ ('"' | '\'')) => r[1..].split_once(q).unwrap_or((&r[1..], "")), _ => r.split_once(char::is_whitespace).unwrap_or((r, "")) };
        if n.eq_ignore_ascii_case(name) { return Some(v); }
        rest = after;
    }
    None
}

/// Where the next `</name` begins, in any letters.
fn end_of(rest: &str, name: &str) -> usize {
    let b = rest.as_bytes();
    let mut i = 0;
    while let Some(k) = rest.get(i..).and_then(|r| r.find("</")) { i += k; if b.get(i + 2..i + 2 + name.len()).is_some_and(|n| n.eq_ignore_ascii_case(name.as_bytes())) { return i; } i += 2; }
    rest.len()
}

pub fn text(page: &str, out: &mut Out) {
    let mut rest = page;
    let (mut keep, mut skip): (u32, Option<(String, u32)>) = (0, None);
    // For each table that is open, where its open cell begins.
    let mut cells: Vec<Option<usize>> = Vec::new();
    while !rest.is_empty() && !out.is_full() {
        let at = rest.find('<').unwrap_or(rest.len());
        let (t, r) = rest.split_at(at);
        if skip.is_none() && !t.is_empty() { words(&replaced(t, named), keep > 0, out); }
        rest = r;
        let Some(r) = rest.strip_prefix('<') else { break };
        if let Some(c) = r.strip_prefix("!--") { rest = c.split_once("-->").map_or("", |x| x.1); continue; }
        if !r.starts_with(|c: char| c.is_ascii_alphabetic() || matches!(c, '/' | '!' | '?')) { if skip.is_none() { out.add("<"); } rest = r; continue; }
        let mut quote = 0u8;
        let end = r.bytes().position(|c| { if quote != 0 { if c == quote { quote = 0; } false } else { if matches!(c, b'"' | b'\'') { quote = c; } c == b'>' } });
        // A quote that is never closed: then the first > it is.
        let Some(end) = end.or_else(|| r.find('>')) else { break };
        let (tag, after) = (&r[..end], &r[end + 1..]);
        rest = after;
        let (closes, tag) = tag.strip_prefix('/').map_or((false, tag), |t| (true, t));
        let (name, inside) = tag.split_once(|c: char| c.is_whitespace() || c == '/').unwrap_or((tag, ""));
        let name = name.to_ascii_lowercase();
        let n = name.as_str();
        if let Some((what, deep)) = &mut skip { if what == n { if closes { *deep -= 1; } else if !tag.ends_with('/') { *deep += 1; } if *deep == 0 { skip = None; } } continue; }
        if !closes && matches!(n, "script" | "style" | "template" | "svg" | "noscript" | "textarea" | "select" | "object" | "math") { rest = &rest[end_of(rest, n)..]; continue; }
        // What the page hides from the person is not told as if it were seen.
        let empty = matches!(n, "br" | "img" | "hr" | "input" | "meta" | "link" | "wbr" | "area" | "base" | "col" | "source" | "track" | "embed" | "param") || tag.ends_with('/');
        if !closes && !empty && inside.len() < 4000 {
            let style = attr(inside, "style").map(|s| s.to_ascii_lowercase().replace(' ', "")).unwrap_or_default();
            if style.contains("display:none") || style.contains("visibility:hidden") || style.contains("font-size:0") && !style.contains("font-size:0.") || inside.split_ascii_whitespace().any(|w| w.eq_ignore_ascii_case("hidden")) { skip = Some((name, 1)); continue; }
        }
        match n {
            // The first thing in a cell stands in it, and not below it.
            "p" | "div" | "br" | "ul" | "ol" | "section" | "center" | "span" if !closes && cells.last() == Some(&Some(out.s.len())) => {}
            "br" => out.line(),
            "p" | "div" | "section" | "article" | "header" | "footer" | "ul" | "ol" | "dl" | "blockquote" | "form" | "main" | "nav" | "aside" | "title" | "address" | "figure" | "figcaption" | "dt" | "dd" | "fieldset" | "caption" | "center" => { out.fresh(); if n == "p" && closes || n == "title" && closes { out.line(); } }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => { out.fresh(); if !closes { out.line(); out.add(&"######"[..(n.as_bytes()[1] - b'0') as usize]); out.add(" "); } }
            "li" => { out.fresh(); if !closes { out.add("- "); } }
            // Lines within a cell are one. But many pages stand in a table as a whole, and there a cell is as good as a page.
            // Nobody has to say that a cell ends: the next one does, or the row.
            "td" | "th" | "tr" | "table" => {
                if (n != "table" || closes) && let Some(from) = cells.last_mut().and_then(Option::take) { if out.s.get(from..).is_some_and(|t| t.len() < 400 && !t.contains('\t')) { out.flat(from); out.add("\t"); } else { out.fresh(); } }
                match (n, closes) { ("table", true) => { cells.pop(); out.fresh(); } ("table", false) => { cells.push(None); if cells.len() > 500 { return; } out.fresh(); } ("tr", _) => out.fresh(), (_, false) => { if cells.is_empty() { cells.push(None); } if let Some(c) = cells.last_mut() { *c = Some(out.s.len()); } } _ => {} }
            }
            "hr" => { out.fresh(); out.line(); }
            "pre" => { out.fresh(); if closes { keep = keep.saturating_sub(1); } else { keep += 1; } }
            "img" => if let Some(a) = attr(inside, "alt").filter(|a| a.trim().chars().count() > 1) { out.blank(); out.add(&replaced(a.trim(), named)); out.blank(); },
            _ => {}
        }
    }
}
pub fn words(t: &str, keep: bool, out: &mut Out) {
    if keep { out.add(t); return; }
    if t.starts_with(|c: char| c.is_ascii_whitespace()) { out.blank(); }
    let mut first = true;
    for w in t.split_whitespace() { if !first { out.add(" "); } out.add(w); first = false; }
    if !first && t.ends_with(|c: char| c.is_ascii_whitespace()) { out.add(" "); }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wf_base::stop::Stop;
    fn t(p: &str) -> String { let s = Stop::new(); let mut o = Out::new(10_000, &s); text(p, &mut o); o.end() }
    #[test]
    fn as_a_person_sees_it() {
        assert_eq!(t("<html><head><title>My page</title><style>p{color:red}</style><script>if (a<b) x('</p>')</script></head><body><h2>Head &amp; tail</h2><p>One\n  two <b>three</b>.</p><ul><li>a<li>b</ul><table><tr><td>1</td><td>2</td></tr><tr><td><p>&aring;&#228;&hellip;</p><p>z</p></td><td><p>3</p></table><pre>x\n  y</pre>a<br>b"), "My page\n\n## Head & tail\nOne two three.\n\n- a\n- b\n1\t2\nåä… z\t3\nx\n  y\na\nb");
        assert_eq!(t("a <div style='display: none'>secret <div>more</div> order</div> b <span hidden>x</span>1 < 2 &unknown; <img alt='A cat' src=x> end"), "a b 1 < 2 &unknown; A cat end");
        assert_eq!(decoded(b"<meta charset=iso-8859-1><p>\xe5"), "<meta charset=iso-8859-1><p>å");
    }
    #[test]
    fn broken_pages_come_to_an_end() {
        let p = "<!-- x --><div a='å\" b=\"><script>å</script><p style=\"display:none\">å</p><h1>å</h1>&aring;<td>é</td>";
        for i in p.char_indices().map(|c| c.0) { t(&p[i..]); t(&p[..i]); decoded(&p.as_bytes()[i..]); }
        for x in ["<", "</", "<a", "<a b='>c", "<!--", "<script", "<script>", "<script></scr", "&#99999999999;", "<h1", "<h1 =", "<a ==>", "<a =\"å>"] { t(x); }
        t(&"<div hidden>".repeat(50_000));
    }
}
