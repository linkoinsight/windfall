//! Word's own account of an open document (`WordOpenXML`: all its parts in one text), without what differs from one time to the next although
//! nobody has touched it. For knowing a document again, never for writing one.
use crate::keep::sum;
use crate::xml::{Piece, Tag, Xml, plain};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};

/// Nobody sees these in the document: what is known of its history, of the screen it is on, and of what Word has looked through already.
const NOISE: [&str; 9] = ["proofErr", "lastRenderedPageBreak", "rsids", "rsid", "zoom", "proofState", "view", "activeWritingStyle", "docId"];
/// Settings that come by themselves with the first note or picture, and stay.
const COMES: [&str; 6] = ["shapeDefaults", "hdrShapeDefaults", "footnotePr", "endnotePr", "revisionView", "trackRevisions"];
const BODY: [&str; 6] = ["document", "header", "footer", "footnotes", "endnotes", "comments"];
/// What a document says of itself because somebody has written it there. The rest (who saved it last, and when, how many words) it counts itself.
const TOLD: [&str; 10] = ["title", "subject", "creator", "keywords", "description", "category", "contentStatus", "Company", "Manager", "HyperlinkBase"];

/// A document, by who can see what of it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Flat {
    /** All that is written in it, with its looks: the text, headers, notes, comments, pictures. */ pub body: String,
    /** Each of its styles, lists and other parts. What a step has brought in stays when the step is taken back. */ pub rest: Vec<String>,
    /** Its settings and what it says of itself, each by its name. Word's undo knows nothing of these. */ pub set: Vec<(String, String)>,
    /** How much is written in which language. Word changes that by itself too. */ pub tongue: Vec<(String, u64)>,
    /** Changes are tracked. */ pub is_tracked: bool,
}

struct Part<'a> { name: &'a str, inside: &'a str }
impl Part<'_> { fn file(&self) -> &str { self.name.rsplit('/').next().unwrap_or("") } fn is_body(&self) -> bool { let f = self.file(); BODY.iter().any(|b| f.starts_with(b)) && f.ends_with(".xml") } }
/// The parts that one part speaks of, by the number it gives them: those are given anew each time one is added.
struct Far<'a> { parts: &'a HashMap<&'a str, Part<'a>>, of: HashMap<&'a str, String>, known: &'a RefCell<HashMap<String, String>> }
impl<'a> Far<'a> {
    fn new(name: &str, parts: &'a HashMap<&'a str, Part<'a>>, known: &'a RefCell<HashMap<String, String>>) -> Far<'a> {
        let (dir, file) = name.rsplit_once('/').unwrap_or(("", name));
        let mut of = HashMap::new();
        if let Some(p) = parts.get(&*format!("{dir}/_rels/{file}.rels")) {
            for t in Xml::new(p.inside) {
                let Piece::Open(t) = t else { continue };
                let (Some(id), Some(to)) = (t.raw("Id"), t.raw("Target")) else { continue };
                of.insert(id, if t.raw("TargetMode") == Some("External") { format!("{}{to}", '\u{3}') } else if to.starts_with('/') { to.to_string() } else { let mut at: Vec<&str> = dir.split('/').collect(); for s in to.split('/') { match s { ".." => { at.pop(); } "." => {} s => at.push(s) } } at.join("/") });
            }
        }
        Far { parts, of, known }
    }
    /// What is there, or where it leads when that is outside. Nothing when it is not known: never the number itself.
    fn what(&self, id: &str) -> String {
        let Some(to) = self.of.get(id) else { return "?".into() };
        if to.starts_with('\u{3}') { return to.clone(); }
        match self.parts.get(&**to) { Some(p) if p.is_body() => p.file().to_string(), Some(p) => whole(p, self.known), None => "?".into() }
    }
}
/// One part that is no text of the document, as a sum.
fn whole(p: &Part, known: &RefCell<HashMap<String, String>>) -> String {
    if let Some(s) = known.borrow().get(p.name) { return s.clone(); }
    let s = sum(clean(p.inside).as_bytes());
    known.borrow_mut().insert(p.name.to_string(), s.clone());
    s
}
fn clean(x: &str) -> String { let mut out = String::new(); walk(&mut Xml::new(x), &mut out, None, &mut BTreeMap::new()); out }
/// Each that lies right inside of the one with this name: what it is called, and all of it.
fn children<'a>(x: &'a str, of: &str) -> Vec<(&'a str, &'a str)> {
    let (mut xml, mut all) = (Xml::new(x), Vec::new());
    if !xml.any(|p| matches!(p, Piece::Open(t) if t.name == of)) { return all; }
    loop {
        let from = x.len() - xml.left();
        match xml.next() {
            Some(Piece::Open(t)) => { xml.past(t.name); all.push((t.name, x.get(from..x.len() - xml.left()).unwrap_or(""))); }
            Some(Piece::Text(_) | Piece::Plain(_)) => {}
            Some(Piece::Close(_)) | None => return all,
        }
    }
}
/// What somebody has written about the document, of what docProps/core.xml, app.xml and custom.xml say.
pub fn told(file: &str, x: &str) -> Vec<(String, String)> {
    let is_all = file.starts_with("custom");
    let of = if file.starts_with("core") { "coreProperties" } else { "Properties" };
    children(x, of).into_iter().filter(|(n, _)| is_all || TOLD.contains(n)).filter_map(|(n, x)| { let v = if is_all { x.to_string() } else { let mut l = Xml::new(x); l.next(); l.text(n) }; (!v.trim().is_empty()).then(|| (if is_all { format!("custom {}", Xml::new(x).next().and_then(|p| if let Piece::Open(t) = p { t.raw("name") } else { None }).unwrap_or("")) } else { n.to_string() }, sum(v.trim().as_bytes()))) }).collect()
}

pub fn flat(x: &str) -> Flat {
    let (mut out, mut body, mut tongue) = (Flat::default(), String::new(), BTreeMap::new());
    let (mut xml, mut parts, mut order) = (Xml::new(x), HashMap::new(), Vec::new());
    while let Some(p) = xml.next() {
        let Piece::Open(t) = p else { continue };
        if t.name != "part" { continue; }
        let (name, from) = (t.raw("name").unwrap_or(""), x.len() - xml.left());
        xml.past("part");
        order.push(name);
        parts.insert(name, Part { name, inside: x.get(from..x.len() - xml.left()).unwrap_or("") });
    }
    let known = RefCell::new(HashMap::new());
    for p in order.iter().filter_map(|n| parts.get(n)) {
        let (name, file) = (p.name, p.file());
        if file.ends_with(".rels") || file.starts_with("webSettings") || file.starts_with("fontTable") { continue; }
        if name.starts_with("/docProps/") { out.set.append(&mut told(file, p.inside)); continue; }
        if p.is_body() { body.push_str(name); walk(&mut Xml::new(p.inside), &mut body, Some(&Far::new(name, &parts, &known)), &mut tongue); continue; }
        match file {
            "settings.xml" => for (n, x) in children(p.inside, "settings") {
                if n == "trackRevisions" { out.is_tracked = matches!(Xml::new(x).next(), Some(Piece::Open(t)) if t.is_on()); }
                if !NOISE.contains(&n) && !COMES.contains(&n) { out.set.push((n.to_string(), sum(clean(x).as_bytes()))); }
            },
            "styles.xml" | "numbering.xml" if let all = children(p.inside, file.trim_end_matches(".xml")) && !all.is_empty() => out.rest.extend(all.into_iter().map(|(_, x)| sum(clean(x).as_bytes()))),
            _ => out.rest.push(whole(p, &known)),
        }
    }
    // Not told in parts: then every letter of it counts.
    out.body = sum(if order.is_empty() { x } else { &body }.as_bytes());
    out.rest.sort();
    out.set.sort();
    out.tongue = tongue.into_iter().collect();
    out
}

/// All that is left of it. The tongue is told how many letters are written in which language.
fn walk(xml: &mut Xml, out: &mut String, far: Option<&Far>, tongue: &mut BTreeMap<String, u64>) {
    // Where properties began that may turn out to have nothing in them.
    let mut empty: Vec<(&str, usize)> = Vec::new();
    let mut marks: HashMap<&str, &str> = HashMap::new();
    // Where a run began, as long as only its looks have been read; and the looks of the one before it, when nothing stands between them.
    let (mut run, mut looks): (Option<usize>, Option<String>) = (None, None);
    let (mut in_text, mut speaks) = (0u32, String::new());
    while let Some(p) = xml.next() {
        let is_looks = matches!(p, Piece::Open(t) if t.name == "rPr") || !empty.is_empty();
        if !is_looks && let Some(at) = run.take() {
            let now = out.split_off(at.min(out.len()));
            if looks.as_ref() != Some(&now) { out.push('\u{1}'); out.push_str(&now); out.push('\u{2}'); looks = Some(now); }
        }
        match p {
            Piece::Open(t) => match t.name {
                n if NOISE.contains(&n) => xml.past(n),
                n @ ("lang" | "noProof") => { for (k, v) in t.each().filter(|(k, _)| !k.starts_with("xmlns")) { speaks.push_str(k); speaks.push('='); speaks.push_str(v); } if n == "noProof" { speaks.push_str(n); } xml.past(n); }
                "r" if !is_looks => { run = Some(out.len()); speaks.clear(); }
                "t" => in_text += 1,
                n @ ("bookmarkStart" | "bookmarkEnd") => {
                    let id = t.raw("id").unwrap_or("");
                    if n == "bookmarkStart" { marks.insert(id, t.raw("name").unwrap_or("")); }
                    let of = marks.get(id).copied().unwrap_or("");
                    // Where the person last wrote.
                    if of != "_GoBack" { looks = None; for s in ["<", n, " ", of, ">"] { out.push_str(s); } }
                }
                n => {
                    if matches!(n, "rPr" | "pPr") { empty.push((n, out.len())); } else if !is_looks { looks = None; }
                    out.push('<');
                    out.push_str(n);
                    said(&t, out, far);
                    out.push('>');
                }
            },
            Piece::Close(n) => match n {
                "r" if !is_looks => {}
                "t" => in_text = in_text.saturating_sub(1),
                "bookmarkStart" | "bookmarkEnd" => {}
                n => {
                    let from = if empty.last().is_some_and(|e| e.0 == n) { empty.pop() } else { None };
                    if let Some((_, at)) = from && out.get(at..).is_some_and(|o| o.len() == n.len() + 2) { out.truncate(at); continue; }
                    if !is_looks { looks = None; }
                    out.push_str("</>");
                }
            },
            Piece::Text(s) if in_text > 0 => { let s = plain(s); if !speaks.is_empty() { let n = s.chars().count() as u64; match tongue.get_mut(&speaks) { Some(m) => *m += n, None => { tongue.insert(speaks.clone(), n); } } } out.push_str(&s); }
            Piece::Text(s) => if !s.trim().is_empty() { looks = None; out.push_str(s.trim()); },
            Piece::Plain(s) => { looks = None; out.push_str(s); }
        }
    }
}
fn said(t: &Tag, out: &mut String, far: Option<&Far>) {
    for (name, value) in t.each() {
        let (space, local) = name.split_once(':').unwrap_or(("", name));
        if space == "xmlns" || name == "xmlns" || local.starts_with("rsid") || matches!(local, "paraId" | "textId" | "anchorId" | "editId" | "durableId") { continue; }
        let to;
        let value = if space == "r" || local == "relid" { to = far.map_or("?".into(), |f| f.what(value)); &*to } else { value };
        for s in [" ", name, "=", value] { out.push_str(s); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn doc(body: &str) -> String { format!("<?xml version='1.0'?><pkg:package xmlns:pkg='p'><pkg:part pkg:name='/word/document.xml'><pkg:xmlData><w:document><w:body>{body}</w:body></w:document></pkg:xmlData></pkg:part></pkg:package>") }
    fn seen(x: &str) -> Flat { Flat { tongue: Vec::new(), ..flat(&doc(x)) } }
    fn same(a: &str, b: &str) { assert_eq!(seen(a), seen(b), "\n{a}\n{b}"); }
    fn other(a: &str, b: &str) { assert_ne!(seen(a), seen(b), "\n{a}\n{b}"); }
    #[test]
    fn what_word_does_by_itself_is_no_change() {
        same("<w:p><w:r><w:t>Hello there</w:t></w:r></w:p>", "<w:p w:rsidR='001' w14:paraId='7'><w:pPr><w:rPr><w:lang w:val='sv-SE'/></w:rPr></w:pPr><w:proofErr w:type='spellStart'/><w:r w:rsidRPr='2'><w:rPr><w:lang w:val='en'/></w:rPr><w:t xml:space='preserve'>Hel</w:t></w:r><w:proofErr w:type='spellEnd'/><w:r><w:lastRenderedPageBreak/><w:t>lo </w:t></w:r><w:r><w:rPr></w:rPr><w:t>there</w:t></w:r></w:p>");
        same("<w:p><w:bookmarkStart w:id='0' w:name='a'/><w:bookmarkEnd w:id='0'/></w:p>", "<w:p><w:bookmarkStart w:id='0' w:name='_GoBack'/><w:bookmarkEnd w:id='0'/>\r\n <w:bookmarkStart w:id='1' w:name='a'/><w:bookmarkEnd w:id='1'/></w:p>");
        same("<w:r><w:rPr><w:b/></w:rPr><w:t>ab</w:t></w:r>", "<w:r><w:rPr><w:b/></w:rPr><w:t>a</w:t></w:r><w:r><w:rPr><w:noProof/><w:b/></w:rPr><w:t>b</w:t></w:r>");
    }
    #[test]
    fn what_somebody_does_is_one() {
        let r = |looks: &str, t: &str| format!("<w:r><w:rPr>{looks}</w:rPr><w:t>{t}</w:t></w:r>");
        let one = r("", "ab");
        for x in [r("<w:b/>", "ab"), r("", "a b"), r("", "ab "), r("", "ab") + &r("", "c"), r("", "a") + &r("<w:i/>", "b"), r("", "a") + "<w:tab/>" + &r("", "b"), format!("<w:p>{one}</w:p>"), one.replace("w:t>", "w:delText>"), format!("<w:ins w:id='1'>{one}</w:ins>")] { other(&one, &x); }
        other("<w:p><w:r><w:t>a</w:t></w:r></w:p><w:p><w:r><w:t>b</w:t></w:r></w:p>", "<w:p><w:r><w:t>a</w:t></w:r><w:r><w:t>b</w:t></w:r></w:p>");
        other("<w:p><w:pPr><w:jc w:val='left'/></w:pPr></w:p>", "<w:p><w:pPr><w:jc w:val='right'/></w:pPr></w:p>");
        other("<w:sz w:val='1'/>", "<w:sz w:val='2'/>");
        // What the text says nothing of: how wide a column is, and where a picture stands.
        other("<w:tbl><w:tblGrid><w:gridCol w:w='100'/></w:tblGrid></w:tbl>", "<w:tbl><w:tblGrid><w:gridCol w:w='140'/></w:tblGrid></w:tbl>");
        other("<wp:anchor><wp:positionH><wp:posOffset>10</wp:posOffset></wp:positionH></wp:anchor>", "<wp:anchor><wp:positionH><wp:posOffset>20</wp:posOffset></wp:positionH></wp:anchor>");
        // Looks may hold the looks from before a change that is tracked.
        other("<w:r><w:rPr><w:b/><w:rPrChange w:id='1'><w:rPr/></w:rPrChange></w:rPr><w:t>a</w:t></w:r>", "<w:r><w:rPr><w:b/></w:rPr><w:t>a</w:t></w:r>");
    }
    #[test]
    fn body_and_the_rest() {
        let x = |id: &str, png: &str, style: &str| format!("<pkg:package><pkg:part pkg:name='/word/document.xml'><a:blip r:embed='{id}'/></pkg:part><pkg:part pkg:name='/word/media/a.png'><pkg:binaryData>{png}</pkg:binaryData></pkg:part><pkg:part pkg:name='/word/styles.xml'><w:styles><w:style w:styleId='{style}'/></w:styles></pkg:part><pkg:part pkg:name='/docProps/app.xml'><T>{}</T></pkg:part></pkg:package>", wf_base::time::now());
        let (a, b, c, d) = (flat(&x("rId1", "QUJD", "h")), flat(&x("rId2", "QUJD", "h")), flat(&x("rId1", "QUJE", "h")), flat(&x("rId1", "QUJD", "i")));
        // What a number leads to is not told here, so it says nothing; a style and a picture are parts of their own.
        assert_eq!(a, b);
        for o in [&c, &d] { assert_eq!(a.body, o.body); assert_ne!(a.rest, o.rest); }
        assert_eq!(a, flat(&x("rId1", "QUJD", "h")));
        assert_ne!(flat("no xml at all"), flat("nor here"));
        assert_ne!(flat(""), flat("<a/>"));
    }
    #[test]
    fn a_header_is_written_in_too() {
        let x = |t: &str| flat(&format!("<pkg:package><pkg:part pkg:name='/word/document.xml'><w:t>a</w:t></pkg:part><pkg:part pkg:name='/word/header1.xml'><w:t>{t}</w:t></pkg:part></pkg:package>"));
        assert_ne!(x("one").body, x("two").body);
    }
    #[test]
    fn numbers_are_followed_to_what_they_lead_to() {
        let x = |id: &str, png: &str, to: &str| flat(&format!("<pkg:package><pkg:part pkg:name='/word/_rels/document.xml.rels'><Relationships><Relationship Id='{id}' Type='image' Target='media/image1.png'/><Relationship Id='L{id}' Type='hyperlink' Target='{to}' TargetMode='External'/><Relationship Id='h' Target='/word/header1.xml'/></Relationships></pkg:part><pkg:part pkg:name='/word/document.xml'><a:blip r:embed='{id}'/><w:hyperlink r:id='L{id}'><w:t>here</w:t></w:hyperlink><w:headerReference r:id='h'/></pkg:part><pkg:part pkg:name='/word/media/image1.png'><pkg:binaryData>{png}</pkg:binaryData></pkg:part></pkg:package>")).body;
        let a = x("rId1", "QUJD", "https://example.com/a");
        assert_eq!(a, x("rId7", "QUJD", "https://example.com/a"));
        assert_ne!(a, x("rId1", "QUJE", "https://example.com/a"), "another picture in the same place");
        assert_ne!(a, x("rId1", "QUJD", "https://example.com/b"), "a link that leads elsewhere now");
    }
    #[test]
    fn settings_languages_and_what_it_says_of_itself() {
        let x = |set: &str, told: &str, looks: &str| flat(&format!("<pkg:package><pkg:part pkg:name='/word/document.xml'><w:p><w:r><w:rPr>{looks}</w:rPr><w:t>four</w:t></w:r></w:p></pkg:part><pkg:part pkg:name='/word/settings.xml'><w:settings xmlns:w='w'>{set}</w:settings></pkg:part><pkg:part pkg:name='/docProps/core.xml'><cp:coreProperties>{told}</cp:coreProperties></pkg:part></pkg:package>"));
        let a = x("", "", "");
        // Word's own doing.
        for (s, t) in [("<w:rsids><w:rsid w:val='1'/></w:rsids>", ""), ("<w:zoom w:percent='90'/>", ""), ("<w:footnotePr><w:footnote w:id='-1'/></w:footnotePr>", ""), ("<w15:docId w15:val='7'/>", ""), ("", "<cp:revision>7</cp:revision><cp:lastModifiedBy>A</cp:lastModifiedBy>"), ("", "<dc:title></dc:title>"), ("<w:trackRevisions w:val='0'/>", "")] { assert_eq!(a, x(s, t, ""), "{s}{t}"); }
        assert!(x("<w:trackRevisions/>", "", "").is_tracked);
        assert_eq!(x("<w:defaultTabStop w:val='1'/>", "<dc:title>A</dc:title>", "").set.iter().map(|s| s.0.as_str()).collect::<Vec<_>>(), ["defaultTabStop", "title"]);
        assert_ne!(x("<w:defaultTabStop w:val='1'/>", "", "").set, x("<w:defaultTabStop w:val='2'/>", "", "").set);
        let en = x("", "", "<w:lang w:val='en-GB'/>");
        assert_eq!((&en.body, &en.tongue[..]), (&a.body, &[("w:val=en-GB".to_string(), 4)][..]));
        assert!(told("custom.xml", "<Properties><property name='Case'><vt:lpwstr>7</vt:lpwstr></property></Properties>")[0].0.contains("Case"));
        assert_eq!(told("app.xml", "<Properties><Pages>3</Pages><Company>A</Company></Properties>").len(), 1);
    }
    #[test]
    fn styles_one_by_one() {
        let x = |s: &str| flat(&format!("<pkg:package><pkg:part pkg:name='/word/document.xml'><w:t>a</w:t></pkg:part><pkg:part pkg:name='/word/styles.xml'><w:styles><w:docDefaults/>{s}</w:styles></pkg:part></pkg:package>")).rest;
        let (a, b, c) = (x("<w:style w:styleId='a'><w:rsid w:val='1'/><w:b/></w:style>"), x("<w:style w:styleId='a'><w:rsid w:val='2'/><w:b/></w:style><w:style w:styleId='h'/>"), x("<w:style w:styleId='a'><w:i/></w:style>"));
        assert_eq!((a.len(), b.len()), (2, 3));
        assert!(a.iter().all(|s| b.contains(s)) && !a.iter().all(|s| c.contains(s)));
    }
    #[test]
    fn whatever_comes() {
        let pieces = ["<w:p>", "</w:p>", "<w:r>", "</w:r>", "<w:rPr>", "</w:rPr>", "<w:pPr>", "</w:pPr>", "<w:t>", "</w:t>", "å€𝄞", "<w:b/>", "<w:lang w:val='x'/>", "<w:bookmarkStart w:id='1'/>", "<w:bookmarkEnd w:id='9'/>", "<pkg:part pkg:name='/word/document.xml'>", "<part name='/x'>", "</pkg:part>", "<", ">", "'", "&#x1;", "<![CDATA[", "]]>", "\u{1}", "\u{2}"];
        let mut n = 7u64;
        for _ in 0..20_000 {
            let mut x = String::from("<part name='/word/document.xml'>");
            for _ in 0..(n >> 7) % 40 { n = n.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); x.push_str(pieces[(n >> 33) as usize % pieces.len()]); }
            n = n.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            assert_eq!(flat(&x), flat(&x));
        }
    }
}
