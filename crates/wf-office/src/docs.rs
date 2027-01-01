//! Documents that are a zip of XML: Word, PowerPoint, OpenDocument and books.
use crate::text::Out;
use crate::xml::{Piece, Xml, plain};
use crate::zip::Zip;
use crate::html;
use wf_base::stop::Stop;

/// One part speaking of another: by what it calls it, what it is, and where.
pub struct Rel { pub id: String, pub kind: String, pub to: String }
/// Where that leads, seen from this part.
pub fn from(part: &str, to: &str) -> String {
    let mut way: Vec<&str> = if to.starts_with('/') { Vec::new() } else { part.split('/').collect() };
    way.pop();
    for step in to.split('/') { match step { "" | "." => {} ".." => { way.pop(); } s => way.push(s) } }
    way.join("/")
}
pub fn rels(z: &Zip, part: &str, stop: &Stop) -> Vec<Rel> {
    let (folder, name) = part.rsplit_once('/').unwrap_or(("", part));
    let list = if folder.is_empty() { format!("_rels/{name}.rels") } else { format!("{folder}/_rels/{name}.rels") };
    let Some(x) = z.text(&list, stop) else { return Vec::new() };
    Xml::new(&x).filter_map(|p| match p {
        Piece::Open(t) if t.name == "Relationship" && t.raw("TargetMode") != Some("External") => Some(Rel { id: t.get("Id")?.into(), kind: t.raw("Type")?.rsplit('/').next()?.into(), to: from(part, &t.get("Target")?) }),
        _ => None,
    }).collect()
}
/// The part all the others hang on, and what it says it is.
pub fn main_part(z: &Zip, stop: &Stop) -> Option<(String, String)> {
    let main = rels(z, "", stop).into_iter().find(|r| r.kind == "officeDocument").map(|r| r.to).filter(|m| z.has(m)).or_else(|| ["word/document.xml", "xl/workbook.xml", "ppt/presentation.xml"].into_iter().find(|p| z.has(p)).map(str::to_string))?;
    let types = z.text("[Content_Types].xml", stop).unwrap_or_default();
    // Told for this part alone, or for all with its ending.
    let end = main.rsplit('.').next().unwrap_or("");
    let kind = Xml::new(&types).find_map(|p| match p { Piece::Open(t) if t.name == "Override" && t.raw("PartName").is_some_and(|n| n.trim_start_matches('/').eq_ignore_ascii_case(&main)) => t.raw("ContentType"), _ => None }).or_else(|| Xml::new(&types).find_map(|p| match p { Piece::Open(t) if t.name == "Default" && end != "xml" && t.raw("Extension").is_some_and(|e| e.eq_ignore_ascii_case(end)) => t.raw("ContentType"), _ => None })).unwrap_or(&main).to_string();
    Some((main, kind))
}

/// Paragraphs, tables and what stands in them, as Word and PowerPoint both write them.
fn story(x: &str, levels: &[(String, usize)], out: &mut Out) {
    let mut x = Xml::new(x);
    let (mut in_text, mut hidden, mut in_rules, mut cells, mut before) = (false, false, false, 0u32, "");
    while let Some(p) = x.next() {
        match p {
            Piece::Text(t) if in_text && !hidden => { if !before.is_empty() { out.add(std::mem::take(&mut before)); } out.add(&plain(t)); }
            Piece::Plain(t) if in_text && !hidden => out.add(t),
            Piece::Open(t) => match t.name {
                "t" => in_text = true,
                "r" => hidden = false,
                "vanish" => if !in_rules { hidden = t.is_on(); },
                "pPr" => in_rules = true,
                "pStyle" => if let Some(l) = t.get("val").and_then(|v| levels.iter().find(|l| l.0 == v)) { before = ["# ", "## ", "### ", "#### ", "##### ", "###### "][l.1.min(5)]; },
                "numPr" => if before.is_empty() { before = "- "; },
                "tab" | "ptab" => if !in_rules && !hidden { out.add("\t"); },
                "br" | "cr" => if !hidden { if cells > 0 { out.blank(); } else { out.line(); } },
                "noBreakHyphen" => out.add("-"),
                // Taken out while changes were followed, or told a second time for older programs.
                "del" | "moveFrom" | "Fallback" => x.past(t.name),
                "fld" => if t.raw("type").is_some_and(|k| k.starts_with("slidenum")) { x.past("fld"); },
                "footnoteReference" | "endnoteReference" => if let Some(id) = t.raw("id") { out.add(&format!("[{}{id}]", if t.name.starts_with('e') { "e" } else { "" })); },
                "docPr" | "cNvPr" => if let Some(d) = t.get("descr").filter(|d| !d.trim().is_empty()) { out.blank(); out.add(&format!("[Picture: {}]", d.trim())); out.blank(); },
                "tc" => cells += 1,
                "txbxContent" => if cells == 0 { out.fresh(); },
                _ => {}
            },
            Piece::Close(n) => match n {
                "t" => in_text = false,
                "pPr" => in_rules = false,
                "p" => { before = ""; hidden = false; if cells > 0 { out.blank(); } else { out.line(); } }
                "tc" => { cells = cells.saturating_sub(1); out.cell(); }
                "tr" => if cells == 0 { out.line(); },
                _ => {}
            },
            _ => {}
        }
        if out.is_full() { return; }
    }
}

/// Which styles are headings, and of which rank.
fn levels(styles: &str) -> Vec<(String, usize)> {
    let mut all: Vec<(String, Option<usize>, String)> = Vec::new();
    for p in Xml::new(styles) {
        let Piece::Open(t) = p else { continue };
        if t.name == "style" { all.push((t.get("styleId").unwrap_or_default().into(), None, String::new())); continue; }
        let (Some(s), Some(v)) = (all.last_mut(), t.get("val")) else { continue };
        match t.name {
            "name" => { let n = v.to_ascii_lowercase(); if n == "title" { s.1 = Some(0); } else if let Some(k) = n.strip_prefix("heading ").and_then(|k| k.parse::<usize>().ok()) { s.1 = Some(k.saturating_sub(1)); } }
            "basedOn" => s.2 = v.into(),
            "outlineLvl" => s.1 = s.1.or(v.parse().ok().filter(|l| *l < 9)),
            _ => {}
        }
    }
    let rank = |id: &str| { let mut id = id; for _ in 0..8 { let s = all.iter().find(|s| s.0 == id)?; if s.1.is_some() { return s.1; } id = &s.2; } None };
    all.iter().take(5000).filter_map(|s| Some((s.0.clone(), rank(&s.0)?))).collect()
}

pub fn word(z: &Zip, main: &str, out: &mut Out) {
    let stop = out.stop;
    let rels = rels(z, main, stop);
    let of = |kind: &str| rels.iter().find(|r| r.kind == kind).and_then(|r| z.text(&r.to, stop));
    let levels = of("styles").map(|s| levels(&s)).unwrap_or_default();
    if let Some(x) = z.text(main, stop) { story(&x, &levels, out); }
    // What stands beside the text comes after it, each with what it is.
    for (kind, one, mark) in [("footnotes", "footnote", ""), ("endnotes", "endnote", "e"), ("comments", "comment", "")] {
        let Some(text) = of(kind).filter(|_| !out.is_full()) else { continue };
        let mut x = Xml::new(&text);
        let mut first = true;
        while let Some(p) = x.next() {
            let Piece::Open(t) = p else { continue };
            // The lines drawn over the notes are kept as notes too.
            if t.name != one || t.raw("type").is_some_and(|k| k != "normal") { continue; }
            if std::mem::take(&mut first) { out.fresh(); out.line(); out.add(match kind { "footnotes" => "Footnotes:\n", "endnotes" => "Endnotes:\n", _ => "Comments:\n" }); }
            if kind == "comments" { out.add(&t.get("author").unwrap_or_default()); out.add(": "); } else { out.add(&format!("[{mark}{}] ", t.raw("id").unwrap_or(""))); }
            let from = text.len() - x.left();
            x.past(one);
            story(text.get(from..text.len() - x.left()).unwrap_or(""), &[], out);
            out.fresh();
        }
    }
    let mut seen: Vec<String> = Vec::new();
    for r in rels.iter().filter(|r| r.kind == "header" || r.kind == "footer") {
        let mut o = Out::new(2000, stop);
        if let Some(x) = z.text(&r.to, stop) { story(&x, &[], &mut o); }
        let t = o.end();
        // The same one on the first page, the left ones and the right ones; and a number of a page alone says nothing.
        if t.chars().any(char::is_alphabetic) && !seen.contains(&t) { out.fresh(); if seen.is_empty() { out.line(); out.add("Headers and footers:\n"); } out.add(&t); out.line(); seen.push(t); }
    }
}

pub fn slides(z: &Zip, main: &str, out: &mut Out) {
    let stop = out.stop;
    let rel = rels(z, main, stop);
    let Some(x) = z.text(main, stop) else { return };
    let ids: Vec<String> = Xml::new(&x).filter_map(|p| match p { Piece::Open(t) if t.name == "sldId" => t.each().find(|(n, _)| n.ends_with(":id")).map(|(_, v)| v.to_string()), _ => None }).collect();
    for (i, slide) in ids.iter().filter_map(|id| rel.iter().find(|r| r.id == *id)).enumerate() {
        if out.is_full() { return; }
        let Some(x) = z.text(&slide.to, stop) else { continue };
        let shown = !Xml::new(&x).find_map(|p| match p { Piece::Open(t) => Some(t.raw("show") == Some("0")), _ => None }).unwrap_or(false);
        out.fresh(); out.line();
        out.add(&format!("## Slide {}{}\n", i + 1, if shown { "" } else { " (hidden)" }));
        story(&x, &[], out);
        for r in rels(z, &slide.to, stop) {
            let what = match r.kind.as_str() { "diagramData" => "", "notesSlide" => "Notes: ", "comments" => "Comments: ", _ => continue };
            let mut o = Out::new(100_000, stop);
            if let Some(x) = z.text(&r.to, stop) { if r.kind == "comments" { comments(&x, &mut o); } else { story(&x, &[], &mut o); } }
            let t = o.end();
            if !t.is_empty() { out.fresh(); out.add(what); out.add(&t); out.line(); }
        }
    }
}
/// The older ones keep their words in one piece each.
fn comments(x: &str, out: &mut Out) { let mut x = Xml::new(x); while let Some(p) = x.next() { if let Piece::Open(t) = p && matches!(t.name, "text" | "t") { out.add(&x.text(t.name)); out.line(); } } }

pub fn open_document(x: &str, out: &mut Out) {
    let mut x = Xml::new(x);
    let (mut deep, mut cells, mut slide, mut before) = (0u32, 0u32, 0, String::new());
    while let Some(p) = x.next() {
        match p {
            Piece::Text(t) if deep > 0 => { let t = plain(t); if !before.is_empty() && !t.trim().is_empty() { out.add(&std::mem::take(&mut before)); } html::words(&t, false, out); }
            Piece::Plain(t) if deep > 0 => out.add(t),
            Piece::Open(t) => match t.name {
                "p" => deep += 1,
                "h" => { deep += 1; before = "#".repeat(t.raw("outline-level").and_then(|l| l.parse().ok()).unwrap_or(1).clamp(1, 6)) + " "; }
                "s" => out.add(&" ".repeat(t.raw("c").and_then(|c| c.parse().ok()).unwrap_or(1).clamp(1, 200))),
                "tab" => out.add("\t"),
                "line-break" => if cells > 0 { out.blank(); } else { out.line(); },
                "list-item" => before = "- ".into(),
                "tracked-changes" | "forms" | "settings" => x.past(t.name),
                "annotation" => {
                    let (mut words, mut who) = (Vec::new(), String::new());
                    while let Some(p) = x.next() { match p { Piece::Open(t) if t.name == "creator" => who = x.text("creator"), Piece::Open(t) if t.name == "p" => words.push(x.text("p")), Piece::Close("annotation") => break, _ => {} } }
                    out.blank(); out.add(&format!("[Comment by {who}: {}] ", words.join(" ")));
                }
                "note" => { out.trim(); out.add(" ["); } "note-body" => out.blank(),
                "table-cell" | "covered-table-cell" => cells += 1,
                "page" => { slide += 1; out.fresh(); out.line(); out.add(&format!("## Slide {slide}\n")); }
                "notes" => { out.fresh(); before = "Notes: ".into(); }
                _ => {}
            },
            Piece::Close(n) => match n {
                "p" | "h" => { deep = deep.saturating_sub(1); before.clear(); if cells > 0 || deep > 0 { out.blank(); } else { out.line(); } }
                "note" => { out.trim(); out.add("]"); }
                "table-cell" | "covered-table-cell" => { cells = cells.saturating_sub(1); out.cell(); }
                "table-row" => if cells == 0 { out.line(); },
                _ => {}
            },
            _ => {}
        }
        if out.is_full() { return; }
    }
}

fn percent(t: &str) -> String {
    let b = t.as_bytes();
    let (mut out, mut i) = (Vec::with_capacity(b.len()), 0);
    while let Some(&c) = b.get(i) { if c == b'%' && let Some(v) = b.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok()) { out.push(v); i += 3; } else { out.push(c); i += 1; } }
    String::from_utf8_lossy(&out).into_owned()
}
pub fn book(z: &Zip, out: &mut Out) -> Option<()> {
    let stop = out.stop;
    let list = z.text("META-INF/container.xml", stop)?;
    let main = Xml::new(&list).find_map(|p| match p { Piece::Open(t) if t.name == "rootfile" => t.get("full-path").map(String::from), _ => None })?;
    let x = z.text(&main, stop)?;
    let mut parts: Vec<(String, String)> = Vec::new();
    for p in Xml::new(&x) {
        let Piece::Open(t) = p else { continue };
        match t.name {
            "item" => if let (Some(id), Some(to)) = (t.get("id"), t.get("href")) { parts.push((id.into(), from(&main, &percent(&to)))); },
            "itemref" => if let Some(page) = t.get("idref").and_then(|id| parts.iter().find(|p| p.0 == id)).and_then(|p| z.read(&p.1, stop)) { out.fresh(); out.line(); html::text(&html::decoded(&page), out); },
            _ => {}
        }
        if out.is_full() { break; }
    }
    Some(())
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::zip::{Making, Source};
    pub fn zipped(parts: &[(&str, &str)]) -> Vec<u8> { let mut z = Making::default(); for (n, x) in parts { z.add(n, x.as_bytes()); } z.end() }
    pub fn a_word() -> Vec<u8> {
        zipped(&[("[Content_Types].xml", "<Types><Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/></Types>"),
            ("_rels/.rels", "<Relationships><Relationship Id=\"a\" Type=\"http://x/officeDocument\" Target=\"word/document.xml\"/></Relationships>"),
            ("word/_rels/document.xml.rels", "<Relationships><Relationship Id=\"1\" Type=\"http://x/styles\" Target=\"styles.xml\"/><Relationship Id=\"2\" Type=\"http://x/footnotes\" Target=\"/word/footnotes.xml\"/><Relationship Id=\"3\" Type=\"http://x/comments\" Target=\"../word/comments.xml\"/><Relationship Id=\"4\" Type=\"http://x/header\" Target=\"header1.xml\"/><Relationship Id=\"5\" Type=\"http://x/header\" Target=\"header1.xml\"/><Relationship Id=\"6\" Type=\"http://x/hyperlink\" TargetMode=\"External\" Target=\"https://example.com\"/></Relationships>"),
            ("word/styles.xml", "<w:styles><w:style w:styleId=\"Rubrik1\"><w:name w:val=\"heading 1\"/></w:style><w:style w:styleId=\"Own\"><w:name w:val=\"Mine\"/><w:basedOn w:val=\"Rubrik1\"/></w:style><w:style w:styleId=\"Round\"><w:basedOn w:val=\"Round\"/></w:style></w:styles>"),
            ("word/footnotes.xml", "<w:footnotes><w:footnote w:type=\"separator\" w:id=\"-1\"><w:p><w:r><w:separator/></w:r></w:p></w:footnote><w:footnote w:id=\"2\"><w:p><w:r><w:t>Below.</w:t></w:r></w:p></w:footnote></w:footnotes>"),
            ("word/comments.xml", "<w:comments><w:comment w:id=\"0\" w:author=\"A &amp; B\"><w:p><w:r><w:t>So?</w:t></w:r></w:p></w:comment></w:comments>"),
            ("word/header1.xml", "<w:hdr><w:p><w:r><w:t>Top</w:t></w:r></w:p></w:hdr>"),
            ("word/document.xml", "<?xml version=\"1.0\"?><!DOCTYPE x [<!ENTITY a \"boom\"><!ENTITY b \"&a;&a;\">]><w:document><w:body><w:p><w:pPr><w:pStyle w:val=\"Own\"/></w:pPr><w:r><w:t>Head&#228;</w:t></w:r></w:p><w:p><w:pPr><w:tabs><w:tab w:val=\"left\"/></w:tabs><w:numPr/></w:pPr><w:r><w:t xml:space=\"preserve\">One </w:t><w:tab/><w:t>two&b;</w:t><w:footnoteReference w:id=\"2\"/></w:r><w:del><w:r><w:delText>gone</w:delText></w:r></w:del><w:moveFrom><w:r><w:t>moved</w:t></w:r></w:moveFrom><w:r><w:rPr><w:vanish/></w:rPr><w:t>hidden</w:t></w:r><w:r><w:rPr><w:vanish w:val=\"0\"/></w:rPr><w:t>.</w:t></w:r></w:p><w:tbl><w:tr><w:tc><w:p><w:r><w:t>a</w:t></w:r></w:p><w:p><w:r><w:t>b</w:t></w:r></w:p></w:tc><w:tc><w:p/></w:tc><w:tc><w:p><w:r><w:t>c</w:t></w:r></w:p></w:tc></w:tr></w:tbl><w:p><w:r><mc:AlternateContent><mc:Choice><wp:docPr descr=\"A cat\"/><w:txbxContent><w:p><w:r><w:t>box</w:t></w:r></w:p></w:txbxContent></mc:Choice><mc:Fallback><w:t>box</w:t></mc:Fallback></mc:AlternateContent></w:r></w:p></w:body></w:document>")])
    }
    const A_BOOK: &[(&str, &str)] = &[("mimetype", "application/epub+zip"), ("META-INF/container.xml", "<container><rootfiles><rootfile full-path=\"OEBPS/a.opf\"/></rootfiles></container>"), ("OEBPS/a.opf", "<package><manifest><item id=\"x\" href=\"b%20c.html\"/><item id=\"y\" href=\"../d.html\"/></manifest><spine><itemref idref=\"y\"/><itemref idref=\"x\"/><itemref idref=\"none\"/></spine></package>"), ("OEBPS/b c.html", "<h1>Two</h1>"), ("d.html", "<h1>One</h1><p>&aring;</p>")];
    fn told(f: impl FnOnce(&mut Out)) -> String { let s = Stop::new(); let mut o = Out::new(10_000, &s); f(&mut o); o.end() }
    #[test]
    fn word_as_it_reads() {
        let b = a_word();
        let z = Zip::open(Source::Bytes(&b)).unwrap();
        let (main, kind) = main_part(&z, &Stop::new()).unwrap();
        assert!(main == "word/document.xml" && kind.contains("wordprocessingml"));
        assert_eq!(told(|o| word(&z, &main, o)), "# Headä\n- One \ttwo&b;[2].\na b\t\tc\n[Picture: A cat]\nbox\n\nFootnotes:\n[2] Below.\n\nComments:\nA & B: So?\n\nHeaders and footers:\nTop");
    }
    #[test]
    fn slides_books_and_open_ones() {
        let slide = |t: &str| format!("<p:sld{}><p:sp><a:p><a:r><a:t>{t}</a:t></a:r><a:br/><a:r><a:t>more</a:t></a:r></a:p><a:p><a:fld type=\"slidenum\"><a:t>9</a:t></a:fld></a:p></p:sp></p:sld>", if t == "B" { " show=\"0\"" } else { "" });
        let b = zipped(&[("ppt/presentation.xml", "<p:presentation><p:sldIdLst><p:sldId id=\"256\" r:id=\"r2\"/><p:sldId id=\"257\" r:id=\"r1\"/></p:sldIdLst></p:presentation>"), ("ppt/_rels/presentation.xml.rels", "<Relationships><Relationship Id=\"r1\" Type=\"/slide\" Target=\"slides/slide1.xml\"/><Relationship Id=\"r2\" Type=\"/slide\" Target=\"slides/slide2.xml\"/></Relationships>"), ("ppt/slides/slide1.xml", &slide("B")), ("ppt/slides/slide2.xml", &slide("A")), ("ppt/slides/_rels/slide2.xml.rels", "<Relationships><Relationship Id=\"r1\" Type=\"/notesSlide\" Target=\"../notesSlides/n.xml\"/></Relationships>"), ("ppt/notesSlides/n.xml", "<p:notes><a:p><a:r><a:t>Say it</a:t></a:r></a:p></p:notes>")]);
        let z = Zip::open(Source::Bytes(&b)).unwrap();
        assert_eq!(told(|o| slides(&z, "ppt/presentation.xml", o)), "## Slide 1\nA\nmore\n\nNotes: Say it\n\n## Slide 2 (hidden)\nB\nmore");
        let b = zipped(A_BOOK);
        let z = Zip::open(Source::Bytes(&b)).unwrap();
        assert_eq!(told(|o| book(&z, o).unwrap()), "# One\nå\n\n# Two");
        let x = "<office:document-content><office:body><office:text><text:tracked-changes><text:p>gone</text:p></text:tracked-changes><text:h text:outline-level=\"2\">Head</text:h><text:p>a<text:s text:c=\"2\"/>b<text:tab/><text:span>c\n d</text:span><office:annotation><dc:creator>Me</dc:creator><dc:date>x</dc:date><text:p>why</text:p></office:annotation><text:note><text:note-citation>1</text:note-citation><text:note-body><text:p>below</text:p></text:note-body></text:note></text:p><text:list><text:list-item><text:p>x</text:p></text:list-item></text:list><table:table><table:table-row><table:table-cell><text:p>1</text:p></table:table-cell><table:table-cell><text:p>2</text:p></table:table-cell></table:table-row></table:table></office:text></office:body></office:document-content>";
        assert_eq!(told(|o| open_document(x, o)), "## Head\na  b\tc d [Comment by Me: why] [1 below]\n- x\n1\t2");
    }
    #[test]
    fn broken_ones_come_to_an_end() {
        let s = Stop::new();
        let all = [a_word(), zipped(A_BOOK)];
        let mut seed = 5u32;
        let mut next = || { seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345); (seed >> 8) as usize };
        for b in &all { for _ in 0..1500 {
            let mut b = b.clone();
            for _ in 0..1 + next() % 6 { let at = next() % b.len(); b[at] = next() as u8; }
            let cut = if next() % 9 == 0 { next() % b.len() } else { b.len() };
            if let Some(z) = Zip::open(Source::Bytes(&b[..cut])) { let mut o = Out::new(5000, &s); word(&z, "word/document.xml", &mut o); book(&z, &mut o); slides(&z, "word/document.xml", &mut o); main_part(&z, &s); }
        } }
        // The parts themselves broken, inside of a zip that is whole.
        let x = "<w:p><w:r><w:t>å</w:t><w:tab/></w:r></w:p><w:tbl><w:tr><w:tc><w:p/></w:tc></w:tr></w:tbl><text:h>b</text:h><table:table-cell table:number-columns-repeated=\"9\"><text:p>c</text:p>";
        for (i, _) in x.char_indices() { told(|o| story(&x[i..], &[], o)); told(|o| story(&x[..i], &[], o)); told(|o| open_document(&x[i..], o)); told(|o| open_document(&x[..i], o)); }
        assert_eq!((from("a/b.xml", "../../../c"), from("a/b.xml", "/x/./y"), from("b.xml", "c")), ("c".into(), "x/y".into(), "c".into()));
    }
}
