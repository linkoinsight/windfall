//! What a page is about, as Markdown: without its menus, its advertisements and what stands around it. The same way for a page that
//! was fetched and for one that stands in the browser.
use crate::html::{Tree, is_block, parse};
use crate::page::address_of;
use crate::private;
use std::fmt::Write as _;
use wf_base::net;
use wf_base::stop::Stop;
use wf_base::text::{cut, is_unseen, plain_name};

/// The main text of a page that needs no browser, as Markdown: many times quicker. None when it has to be opened to be read.
pub fn read(address: &str, most: usize, own: &private::Private, stop: &Stop) -> Result<Option<String>, String> {
    let address = address_of(address)?;
    if address.starts_with("file:") { return Ok(None); }
    if private::is_private_page("", &address, own) { return Err("This page is private, and can be neither read nor used.".into()); }
    let r = net::Request { patience: 8000, ..net::Request::get(&address) }.header("Accept", "text/html,application/xhtml+xml,application/json;q=0.9,text/*;q=0.8,*/*;q=0.1").header("User-Agent", net::NAME);
    let a = match net::fetch(&r, 12 << 20, stop) {
        Ok(a) => a,
        Err(_) if stop.is_set() => return Err("it was stopped".into()),
        // Not for programs, or too much of it: a browser may fare better.
        Err(t) if matches!(t.status, 200..=299 | 401 | 403 | 405 | 406 | 418 | 429 | 500..=599) => return Ok(None),
        Err(t) => return Err(format!("{} could not be read: {}.", private::host_of(&address), t.why)),
    };
    let kind = a.header("content-type").unwrap_or("text/html").to_ascii_lowercase();
    let text = decoded(&a.body, &kind);
    if kind.contains("html") || kind.contains("xml") && text.get(..2000).unwrap_or(&text).contains("<html") {
        let tree = parse(&text);
        let title = title_of(&tree);
        if private::is_private_page(&title, &a.url, own) { return Err("This page is private, and can be neither read nor used.".into()); }
        if needs_browser(&tree) { return Ok(None); }
        return Ok(Some(of_tree(&tree, &title, &a.url, most)));
    }
    if kind.starts_with("text/") || kind.contains("json") || kind.contains("xml") || kind.contains("javascript") { return Ok(Some(shorten(text.trim().to_string(), most))); }
    Err(format!("That is no page but a file ({}). Fetch it, and read the file.", cut(kind.split(';').next().unwrap_or(""), 60)))
}
/// In the letters the page says it is written in, or in those it plainly is.
fn decoded(b: &[u8], kind: &str) -> String {
    let head = String::from_utf8_lossy(b.get(..2048).unwrap_or(b)).to_ascii_lowercase();
    let said = kind.split("charset=").nth(1).or_else(|| head.split("charset=").nth(1)).map(|s| s.trim_start_matches(['"', '\'']).split(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_')).next().unwrap_or("").to_string()).unwrap_or_default();
    if std::str::from_utf8(b).is_ok() { return wf_base::files::text_of(b); }
    let page = match said.as_str() {
        "" | "utf-8" | "utf8" => { let s = String::from_utf8_lossy(b); if s.chars().filter(|c| *c == '\u{FFFD}').count() * 200 < s.len() || !said.is_empty() { return s.into_owned(); } 1252 }
        "shift_jis" | "sjis" | "x-sjis" => 932, "gb2312" | "gbk" | "gb18030" => 936, "euc-kr" | "ks_c_5601-1987" => 949, "big5" => 950, "euc-jp" => 20932, "koi8-r" => 20866, "koi8-u" => 21866, "utf-16" | "utf-16le" => return wf_base::files::text_of(b),
        // What calls itself Latin 1 is that of Windows.
        "iso-8859-1" | "latin1" | "us-ascii" => 1252, "iso-8859-9" => 1254,
        s => if let Some(n) = s.strip_prefix("iso-8859-").and_then(|n| n.parse::<u32>().ok()).filter(|n| (2..=15).contains(n)) { 28590 + n } else { s.strip_prefix("windows-").or(s.strip_prefix("cp")).and_then(|n| n.parse().ok()).unwrap_or(1252) },
    };
    let b = b.get(..b.len().min(i32::MAX as usize)).unwrap_or(b);
    // SAFETY: both pieces are told with their lengths.
    let ask = |out: Option<&mut [u16]>| unsafe { windows::Win32::Globalization::MultiByteToWideChar(page, windows::Win32::Globalization::MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), b, out) };
    let mut out = vec![0u16; ask(None).max(0) as usize];
    if out.is_empty() { return String::from_utf8_lossy(b).into_owned(); }
    let n = ask(Some(&mut out)).max(0) as usize;
    String::from_utf16_lossy(out.get(..n).unwrap_or(&out))
}
fn title_of(t: &Tree) -> String { t.first("title").map(|i| t.text(i)).unwrap_or_default() }
/// A page that is put together by its script holds next to nothing before that has run; and one that sends one on is not yet the page.
fn needs_browser(t: &Tree) -> bool {
    if t.nodes.iter().any(|n| n.tag == "meta" && n.get("http-equiv").eq_ignore_ascii_case("refresh") && n.get("content").to_ascii_lowercase().contains("url")) { return true; }
    let text = t.text(t.first("body").unwrap_or(0)).chars().count();
    // What only stands there for those without script says that there is something for the others.
    let said = t.nodes.iter().enumerate().filter(|(_, n)| n.tag == "noscript").any(|(i, n)| n.kids.iter().any(|k| t.text(*k).split_whitespace().count() > 3) && i > 0);
    t.scripts > 0 && text < if said { 900 } else { 220 }
}

pub(crate) fn markdown(html: &str, title: &str, address: &str, most: usize) -> String { let t = parse(html); let title = if title.is_empty() { title_of(&t) } else { title.into() }; of_tree(&t, &title, address, most) }

/// At most so many characters, ending with a whole line, and it is said how much is missing.
fn shorten(s: String, most: usize) -> String {
    let all = s.chars().count();
    if all <= most { return s; }
    let end = s.char_indices().nth(most.saturating_sub(60)).map_or(0, |(i, _)| i);
    let head = &s[..end];
    let head = match head.rfind('\n') { Some(n) if n * 2 > head.len() => &head[..n], _ => head };
    format!("{}\n… ({} of {all} characters are left out)", head.trim_end(), all - head.chars().count())
}

/// What is known of a part of the page: letters in it, those of them in links, how many links, and whether it is left out.
#[derive(Clone, Copy, Default)]
struct Weight { text: u32, links: u32, count: u32, out: bool }

/// Words that makers of pages use in class and id for what is not the page itself. They only count for a part that is a small part of it.
const ASIDE: [&str; 39] = ["ad", "ads", "advert", "advertisement", "annons", "banner", "breadcrumb", "breadcrumbs", "consent", "cookie", "cookies", "dropdown", "editsection", "flyout", "footer", "gdpr", "masthead", "menu", "modal", "nav", "navbar", "navigation", "newsletter", "pagination", "popup", "promo", "promotion", "recommended", "related", "share", "sharing", "sidebar", "skip", "social", "sponsor", "sponsored", "subscribe", "toolbar", "tooltip"];
fn is_aside(words: &str) -> bool {
    // "SideBar", "side-bar" and "c-nav__item" all say what they are.
    let mut word = String::new();
    let mut last = ' ';
    for c in words.chars().chain([' ']) {
        let is_new = !c.is_ascii_alphanumeric() || c.is_ascii_uppercase() && last.is_ascii_lowercase();
        if is_new { if ASIDE.binary_search(&word.as_str()).is_ok() { return true; } word.clear(); }
        if c.is_ascii_alphanumeric() { word.push(c.to_ascii_lowercase()); }
        last = c;
    }
    false
}

struct Page<'a> { t: &'a Tree<'a>, w: Vec<Weight>, base: String, out: String, /** The page is a list of links, and what is a menu elsewhere is what it is about. */ is_index: bool }

fn of_tree(t: &Tree, title: &str, address: &str, most: usize) -> String {
    let mut p = Page { t, w: vec![Weight::default(); t.nodes.len()], base: t.first("base").map(|b| t.nodes[b as usize].get("href")).filter(|h| h.starts_with("http")).unwrap_or(address).to_string(), out: String::new(), is_index: false };
    p.weigh(false);
    let body = t.first("body").unwrap_or(0);
    p.leave_out(p.w[body as usize].text);
    let root = p.root(body);
    p.write(root, title);
    // Better too much than nothing of it: some pages call what they are about by the name of a menu.
    if p.out.chars().count() < 300 && t.text(body).chars().count() > 800 { p.weigh(false); p.is_index = true; p.write(body, title); }
    let s = std::mem::take(&mut p.out);
    if s.trim().is_empty() { return "(the page has no text)".into(); }
    shorten(s, most)
}

impl Page<'_> {
    /// Adds up from the inside out. One stands always before what is in it, so once through from the back is enough.
    fn weigh(&mut self, keep: bool) {
        for i in (0..self.t.nodes.len()).rev() {
            let n = &self.t.nodes[i];
            let mut w = Weight { out: keep && self.w[i].out, ..Default::default() };
            if w.out { self.w[i] = w; continue; }
            if n.tag == "#" { w.text = n.text.chars().filter(|c| !c.is_whitespace()).count() as u32; }
            else if matches!(n.tag, "noscript" | "template" | "svg" | "iframe" | "head" | "input" | "select" | "textarea" | "object" | "audio" | "video" | "dialog") || n.tag == "button" && !matches!(self.t.nodes[n.above as usize].tag, "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "dt") || n.has("hidden") || n.get("aria-hidden") == "true" || n.get("style").replace(' ', "").contains("display:none") { w.out = true; }
            else {
                for k in &n.kids { let k = self.w[*k as usize]; w.text += k.text; w.links += k.links; w.count += k.count; }
                if n.tag == "a" { w.links = w.text; w.count = 1; }
            }
            self.w[i] = w;
        }
    }
    fn is_in(&self, id: u32, what: &dyn Fn(&str, &str) -> bool) -> bool {
        let mut at = id;
        while at != 0 { at = self.t.nodes[at as usize].above; let n = &self.t.nodes[at as usize]; if what(n.tag, n.get("role")) { return true; } }
        false
    }
    /// Takes away what stands around the page.
    fn leave_out(&mut self, all: u32) {
        let holds = |tag: &'static str| {
            let mut has = vec![false; self.t.nodes.len()];
            for (i, n) in self.t.nodes.iter().enumerate().skip(1).rev() {
                has[i] |= n.tag == tag || tag == "main" && n.get("role") == "main";
                if has[i] { has[n.above as usize] = true; }
            }
            has
        };
        let (has_main, has_h1) = (holds("main"), holds("h1"));
        for i in 1..self.t.nodes.len() {
            let n = &self.t.nodes[i];
            if n.tag == "#" || self.w[i].out || has_main[i] || matches!(n.tag, "html" | "body" | "main") { continue; }
            let w = self.w[i];
            let role = n.get("role");
            let part = w.text as f32 / all.max(1) as f32;
            let in_text = |p: &Self| p.is_in(i as u32, &|t, _| t == "article" || t == "main" || t == "blockquote");
            let out = match (n.tag, role) {
                ("nav", _) | (_, "navigation" | "search" | "menu" | "menubar" | "toolbar" | "alertdialog" | "tooltip" | "banner") | ("search" | "menu", _) => !has_h1[i],
                ("footer", _) | (_, "contentinfo") => part < 0.5,
                ("aside", _) | (_, "complementary" | "dialog") => part < 0.4,
                ("header", _) => !has_h1[i] && !in_text(self),
                _ => (is_block(n.tag) || n.tag == "span") && part < 0.35 && (is_aside(n.get("class")) || is_aside(n.get("id"))) && !has_h1[i] && !matches!(n.tag, "article" | "table" | "tr" | "td" | "tbody" | "p"),
            };
            if out { self.w[i].out = true; }
        }
        self.weigh(true);
    }
    /// The part that the page is about: where it says so itself, else as far in as nearly all of the text goes along.
    fn root(&self, body: u32) -> u32 {
        // Text in links says less about where the page is than text between them.
        let worth = |i: u32| { let w = self.w[i as usize]; (w.text - w.links) as f32 + 0.3 * w.links as f32 };
        let all = worth(body).max(1.0);
        let mains: Vec<u32> = (0..self.t.nodes.len() as u32).filter(|i| { let n = &self.t.nodes[*i as usize]; !self.w[*i as usize].out && (n.tag == "main" || n.get("role") == "main") }).collect();
        let mut at = body;
        if let Some(m) = mains.iter().copied().max_by(|a, b| worth(*a).total_cmp(&worth(*b))) && (worth(m) > 400.0 || worth(m) > all * 0.4) { at = m; }
        let whole = worth(at).max(1.0);
        // One article and what stands around it, or many beside each other.
        let best = (0..self.t.nodes.len() as u32).filter(|i| self.t.nodes[*i as usize].tag == "article" && !self.w[*i as usize].out && (at == body || self.is_within(*i, at))).max_by(|a, b| worth(*a).total_cmp(&worth(*b)));
        if let Some(a) = best && worth(a) > whole * 0.6 { return a; }
        for _ in 0..60 {
            match self.t.nodes[at as usize].kids.iter().copied().filter(|k| is_block(self.t.nodes[*k as usize].tag) || self.t.nodes[*k as usize].tag.is_empty()).max_by(|a, b| worth(*a).total_cmp(&worth(*b))) { Some(k) if worth(k) > worth(at) * 0.85 && !matches!(self.t.nodes[k as usize].tag, "table" | "ul" | "ol" | "p") => at = k, _ => break }
        }
        at
    }
    fn is_within(&self, id: u32, of: u32) -> bool { let mut at = id; while at != 0 { if at == of { return true; } at = self.t.nodes[at as usize].above; } of == 0 }

    fn write(&mut self, root: u32, title: &str) {
        self.out.clear();
        let w = self.w[root as usize];
        self.is_index |= w.links * 10 > w.text * 7;
        let mut l = Line::default();
        self.block(root, &mut l, Place::default());
        self.end(&mut l, Place::default());
        let has_head = self.out.lines().take(6).any(|l| l.starts_with("# "));
        let title = one(title);
        if !has_head && !title.is_empty() { self.out = format!("# {title}\n\n{}", self.out); }
        self.out.truncate(self.out.trim_end().len());
    }

    /// Whether it is a menu: short words, all of them links.
    fn is_menu(&self, id: u32) -> bool {
        let w = self.w[id as usize];
        !self.is_index && w.count >= 4 && w.links * 100 > w.text * 85 && w.links / w.count < 22
    }

    fn block(&mut self, id: u32, l: &mut Line, at: Place) {
        let t = self.t;
        let n = &t.nodes[id as usize];
        if self.w[id as usize].out { return; }
        match n.tag {
            "#" => { l.push(&n.text, at.pre); return; }
            "br" => { if at.pre { l.text.push('\n'); } else { self.end(l, at); } return; }
            "hr" => { self.end(l, at); return; }
            "img" => { return; }
            "a" => return self.link(id, l, at),
            "code" | "kbd" | "tt" if !at.pre => { let s = one(&t.text(id)); if !s.is_empty() { l.push(&if s.contains('`') { s } else { format!("`{s}`") }, false); } return; }
            "sup" => { let s = one(&t.text(id)); // Marks for notes are of no use without the note.
                if !(s.starts_with('[') || self.w[id as usize].links > 0) { l.push(&if s.chars().all(|c| c.is_ascii_digit()) && !s.is_empty() { format!("^{s}") } else { s }, false); } return; }
            "table" => { self.end(l, at); return self.table(id, at); }
            "pre" => {
                self.end(l, at);
                let mut code = Line::default();
                for k in &n.kids { self.block(*k, &mut code, Place { pre: true, ..at }); }
                let code = code.text.trim_matches('\n').trim_end().to_string();
                if !code.trim().is_empty() { self.gap(); let _ = write!(self.out, "```\n{code}\n```\n"); self.gap(); }
                return;
            }
            _ => {}
        }
        let block = is_block(n.tag);
        if !block { for k in &n.kids { self.block(*k, l, at); } return; }
        self.end(l, at);
        if matches!(n.tag, "ul" | "ol" | "div" | "section" | "dl") && !at.cell && self.is_menu(id) { return; }
        let mut at = at;
        match n.tag {
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                let mut h = Line::default();
                for k in &n.kids { self.block(*k, &mut h, at); }
                let s = h.take(true);
                if !s.is_empty() { self.gap(); let _ = writeln!(self.out, "{} {s}", "#".repeat(n.tag.as_bytes().get(1).map_or(2, |b| (b - b'0') as usize))); self.gap(); }
                return;
            }
            "ul" | "ol" | "menu" => {
                if at.list == 0 { self.gap(); }
                let mut nr = 1;
                for k in &n.kids {
                    if self.w[*k as usize].out { continue; }
                    let is_item = t.nodes[*k as usize].tag == "li";
                    l.mark = (is_item && !at.cell).then(|| if n.tag == "ol" { format!("{nr}. ") } else { "- ".into() });
                    if is_item { nr += 1; }
                    for c in if is_item { t.nodes[*k as usize].kids.as_slice() } else { std::slice::from_ref(k) } { self.block(*c, l, Place { list: at.list + 1, ..at }); }
                    self.end(l, Place { list: at.list + 1, ..at });
                    l.mark = None;
                }
                if at.list == 0 { self.gap(); }
                return;
            }
            "blockquote" => { self.gap(); at.quote = true; }
            "p" | "article" | "section" | "figure" | "dl" if at.list == 0 => self.gap(),
            "dd" => l.mark = Some(": ".into()),
            _ => {}
        }
        for k in &n.kids { self.block(*k, l, at); }
        self.end(l, at);
        l.mark = l.mark.take().filter(|_| n.tag != "dd");
        if matches!(n.tag, "p" | "article" | "blockquote" | "section" | "figure" | "dl") && at.list == 0 { self.gap(); }
    }
    /// Where it leads only when it stands by itself: in running text it would be longer than what it says.
    fn link(&mut self, id: u32, l: &mut Line, at: Place) {
        let t = self.t;
        let n = &t.nodes[id as usize];
        let holds_blocks = |p: &Self| p.t.nodes[id as usize].kids.iter().any(|k| is_block(p.t.nodes[*k as usize].tag));
        let to = self.absolute(n.get("href")).map(|to| match to.split_once('#') { Some((page, _)) if page == self.base.split('#').next().unwrap_or("") => String::new(), _ => to });
        if holds_blocks(self) {
            // A card that is a link as a whole: its first line gets the address.
            self.end(l, at);
            let from = self.out.len();
            for k in &n.kids { self.block(*k, l, at); }
            self.end(l, at);
            if let Some(to) = to && !to.is_empty() && let Some(e) = self.out.get(from..).and_then(|s| { let a = s.find(|c: char| c != '\n')?; Some(from + a + s[a..].find('\n').unwrap_or(s.len() - a)) }) && !self.out[from..e].contains("](") { self.out.insert_str(e, &format!(" ({to})")); }
            return;
        }
        let mut words = Line::default();
        for k in &n.kids { self.block(*k, &mut words, at); }
        let s = one(&words.text);
        if words.text.starts_with(' ') { l.text.push(' '); }
        if s.is_empty() { return; }
        let is_first = l.text.trim().is_empty() && l.link.is_none();
        let from = l.text.len();
        l.text.push_str(&s);
        if let Some(to) = to && is_first && !at.pre { l.link = Some((from, l.text.len(), to)); }
        if words.text.ends_with(' ') { l.text.push(' '); }
    }
    fn absolute(&self, href: &str) -> Option<String> {
        let h = href.trim();
        if h.starts_with('#') { return Some(self.base.split('#').next().unwrap_or("").to_string() + h); }
        if h.is_empty() { return None; }
        if let Some((s, _)) = h.split_once(':') && s.bytes().all(|b| b.is_ascii_alphanumeric()) && !s.is_empty() { return (h.starts_with("http") || h.starts_with("mailto:")).then(|| h.replace(' ', "%20").replace(')', "%29")); }
        let (scheme, rest) = self.base.split_once("://")?;
        let host = rest.split(['/', '?', '#']).next()?;
        if let Some(r) = h.strip_prefix("//") { return Some(format!("{scheme}://{r}")); }
        if h.starts_with('/') { return Some(format!("{scheme}://{host}{h}")); }
        let path = rest.get(host.len()..)?.split(['?', '#']).next()?;
        if h.starts_with('?') { return Some(format!("{scheme}://{host}{path}{h}")); }
        let mut parts: Vec<&str> = path.split('/').skip(1).collect();
        parts.pop();
        let mut h = h;
        loop { if let Some(r) = h.strip_prefix("./") { h = r; } else if let Some(r) = h.strip_prefix("../") { parts.pop(); h = r; } else { break; } }
        parts.push(h);
        Some(format!("{scheme}://{host}/{}", parts.join("/")).replace(')', "%29"))
    }

    /// The line so far goes out, on its own.
    fn end(&mut self, l: &mut Line, at: Place) {
        // Nothing but a way to another place on the same page: what is there comes anyway.
        let is_way = !at.cell && l.link.as_ref().is_some_and(|(from, to, address)| address.is_empty() && l.text.get(..*from).is_some_and(|s| s.trim().is_empty()) && l.text.get(*to..).is_some_and(|s| s.trim().is_empty()));
        let s = l.take(at.list > 0);
        if is_way { l.mark = None; return; }
        if s.is_empty() || !s.contains(char::is_alphanumeric) && s.chars().count() < 3 { return; }
        let mark = l.mark.take();
        let inner = at.list.saturating_sub(1) as usize;
        let line = format!("{}{}{}{s}", if at.quote { "> " } else { "" }, "  ".repeat(inner), match (&mark, at.list) { (Some(m), _) => m.as_str(), (None, 1..) => "  ", _ => "" });
        // Said twice in a row, for the eye and for a screen reader.
        if self.out.trim_end().rsplit('\n').next().is_some_and(|b| plain_name(b) == plain_name(&line)) { return; }
        self.out.push_str(&line);
        self.out.push('\n');
    }
    fn gap(&mut self) { if !self.out.is_empty() && !self.out.ends_with("\n\n") { self.out.push('\n'); } }

    /// A table of facts as one, and one that only puts things beside each other as what stands in it.
    fn table(&mut self, id: u32, at: Place) {
        let t = self.t;
        let mut rows: Vec<Vec<u32>> = Vec::new();
        let mut title = None;
        let mut is_nested = false;
        let mut look = vec![id];
        while let Some(i) = look.pop() {
            for k in t.nodes[i as usize].kids.iter().rev() {
                match t.nodes[*k as usize].tag { _ if self.w[*k as usize].out => {} "tr" | "tbody" | "thead" | "tfoot" => look.push(*k), "caption" => title = Some(*k), _ => {} }
            }
            if t.nodes[i as usize].tag == "tr" { rows.push(t.nodes[i as usize].kids.iter().copied().filter(|k| matches!(t.nodes[*k as usize].tag, "td" | "th")).collect()); }
        }
        rows.retain(|r| !r.is_empty());
        let wide = rows.iter().map(Vec::len).max().unwrap_or(0);
        let cells = rows.iter().map(Vec::len).sum::<usize>().max(1);
        // What is in the cells: a page made of tables has whole parts of itself in them.
        let mut inner: Vec<u32> = rows.iter().flatten().copied().collect();
        while let Some(i) = inner.pop() {
            let n = &t.nodes[i as usize];
            if matches!(n.tag, "table" | "h1" | "h2" | "form") && self.w[i as usize].text > 0 { is_nested = true; break; }
            if inner.len() < 100_000 { inner.extend(&n.kids); }
        }
        let has_head = rows.iter().flatten().any(|c| t.nodes[*c as usize].tag == "th");
        if rows.len() < 2 && !has_head || wide < 2 || is_nested && !has_head || self.w[id as usize].text as usize / cells > 220 {
            for c in rows.iter().flatten() { let mut l = Line::default(); for k in &t.nodes[*c as usize].kids { self.block(*k, &mut l, at); } self.end(&mut l, at); }
            return;
        }
        self.gap();
        if let Some(c) = title { let s = one(&t.text(c)); if !s.is_empty() { let _ = writeln!(self.out, "{s}"); } }
        for (nr, r) in rows.iter().enumerate() {
            let mut line = String::from("|");
            let mut n = 0;
            for c in r {
                let node = &t.nodes[*c as usize];
                let _ = write!(line, " {} |", self.cell(*c).replace('|', "/"));
                n += 1;
                for _ in 1..node.get("colspan").parse::<usize>().unwrap_or(1).min(20) { line.push_str("  |"); n += 1; }
            }
            if nr > 0 && line.chars().all(|c| matches!(c, '|' | ' ')) { continue; }
            for _ in n..wide { line.push_str("  |"); }
            self.out.push_str(&line);
            self.out.push('\n');
            if nr == 0 { let _ = writeln!(self.out, "|{}", "---|".repeat(n.max(wide))); }
        }
        self.gap();
    }
    fn cell(&mut self, id: u32) -> String {
        let at = Place { cell: true, ..Default::default() };
        let had = std::mem::take(&mut self.out);
        let mut l = Line::default();
        let t = self.t;
        for k in &t.nodes[id as usize].kids { self.block(*k, &mut l, at); }
        self.end(&mut l, at);
        let s = std::mem::replace(&mut self.out, had);
        s.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("; ")
    }
}
#[derive(Clone, Copy, Default)]
struct Place { list: u32, quote: bool, pre: bool, /** In a table nothing is a menu. */ cell: bool }
/// A line that is being put together.
#[derive(Default)]
struct Line { text: String, mark: Option<String>, /** The link it begins with: from where to where, and where that leads. */ link: Option<(usize, usize, String)> }
impl Line {
    fn push(&mut self, s: &str, pre: bool) { if pre { self.text.push_str(s); } else { self.text.extend(s.chars().filter(|c| !is_unseen(*c)).map(|c| if c.is_whitespace() { ' ' } else { c })); } }
    /// What is in it. When all of it is one link, or with `begins` when it begins with one, that says where it leads.
    fn take(&mut self, begins: bool) -> String {
        let raw = std::mem::take(&mut self.text);
        let s = one(&raw);
        match self.link.take() {
            Some((_, to, address)) if !s.is_empty() && !address.is_empty() => if raw.get(to..).is_some_and(|r| r.trim().is_empty()) { format!("[{s}]({address})") } else if begins { format!("{s} ({address})") } else { s },
            _ => s,
        }
    }
}
fn one(s: &str) -> String { s.split_whitespace().collect::<Vec<_>>().join(" ") }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_is_left_out_and_what_is_not() {
        let links = |of: &str| ["One", "Two", "Three", "Four", "Five"].iter().map(|n| format!("<li><a href=/{n}>{n}</a></li>")).collect::<String>() + of;
        let words = "<p>This is what it is about, and it goes on for a while so that nobody takes it for something else than that, with a comma here and there.</p>".repeat(4);
        let page = format!("<title>T</title><a href='#main'>Skip to it</a><ul>{}</ul><main id=main><ul><li><a href='#h'>History</a></ul><h2>History</h2><span class='x-editsection'>[<a href=/edit>edit</a>]</span>{words}<table><tr><th>Kinds</th><td><ul>{}</ul></td></tr><tr><th>Rows</th><td>2</td></tr></table><p>See <a href='#h'>above</a>.</p></main>", links(""), links(""));
        let s = markdown(&page, "", "https://a.example/b", 9000);
        for has in ["# T", "## History", "This is what", "| Kinds | [One](https://a.example/One); [Two]", "| Rows | 2 |", "See above."] { assert!(s.contains(has), "{has} is not in\n{s}"); }
        for not in ["Skip", "edit", "[History]", "- History", "- One"] { assert!(!s.contains(not), "{not} is in\n{s}"); }
    }
    /// Whatever comes from outside, it goes on: a panic would end the whole program.
    #[test]
    fn nothing_breaks_it() {
        const BITS: [&str; 60] = ["<", ">", "/", "<!--", "-->", "<!", "<?", "<![CDATA[", "]]>", "<p", "<p>", "</p>", "<table>", "<tr>", "<td colspan=99999999999>", "<td>", "<th>", "</table>", "<ul><li>", "<ol>", "<li>", "</ul>", "<pre>", "</pre>", "<a href=", "<a href='/x'>", "</a>", "<h2>", "</h2>", "<script>", "</script", "<style>", "<title>", "</title>", "<select><option>", "<svg>", "<img alt=\"", "<main>", "<div class=menu>", "</div>", "<blockquote>", "<br>", "&", "&amp;", "&#x1F600;", "&#99999999999;", "&#0;", "&eacute;", "å", "𝄞", "\u{301}", "\"", "'", "=", " ", "\n", "\u{a0}", "\0", "|", "A longer piece of text, with commas, that says something. "];
        let mut x = 88_172_645_463_325_252u64;
        let mut next = |n: usize| { x ^= x << 13; x ^= x >> 7; x ^= x << 17; (x % n as u64) as usize };
        for _ in 0..4000 {
            let page: String = (0..next(80) + 1).map(|_| BITS[next(BITS.len())]).collect();
            let most = [0, 1, 7, 300, 20_000][next(5)];
            assert!(markdown(&page, "", "https://a.example/b/c", most).chars().count() <= most + 200, "{page:?}");
        }
        for deep in ["<div>", "<ul><li>", "<table><tr><td>", "<blockquote>", "<b>", "<a href=x>", "</p>", "<p>", "<!--", "<"] { markdown(&deep.repeat(50_000), "", "", 1000); }
    }
}
