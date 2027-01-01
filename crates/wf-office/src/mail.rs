//! Mails as they are sent (.eml, and pages saved whole, which are made the same way) and as Outlook keeps them (.msg).
use crate::old::Old;
use crate::text::{Out, any, base64, decode, in_charset, utf16};
use crate::zip::{u16_at, u32_at, u64_at};
use crate::{html, rtf};
use wf_base::stop::Stop;

/// So many mails inside of mails.
const DEEPEST: u32 = 12;

struct Headers(Vec<(String, String)>);
impl Headers {
    fn get(&self, name: &str) -> &str { self.0.iter().find(|h| h.0.eq_ignore_ascii_case(name)).map_or("", |h| &h.1) }
    /// `boundary` in `multipart/mixed; boundary="x"`, also in the way for long and foreign names: `name*0*=UTF-8''a; name*1*=b`.
    fn part(&self, name: &str, part: &str) -> Option<String> {
        let (mut whole, mut set, mut rest) = (String::new(), None, self.get(name).split_once(';')?.1);
        let mut bytes: Vec<u8> = Vec::new();
        while let Some((n, r)) = rest.split_once('=') {
            let (n, r) = (n.trim().trim_start_matches(';').trim(), r.trim_start());
            let (v, after) = match r.strip_prefix('"') { Some(q) => { let end = q.char_indices().scan(false, |esc, (i, c)| { let e = *esc; *esc = c == '\\' && !e; Some((i, c == '"' && !e)) }).find(|x| x.1).map_or(q.len(), |x| x.0); (q[..end].replace("\\\"", "\"").replace("\\\\", "\\"), q.get(end + 1..).unwrap_or("")) } None => { let end = r.find(';').unwrap_or(r.len()); (r[..end].trim().to_string(), &r[end..]) } };
            rest = after;
            let (stem, more) = n.split_once('*').map_or((n, None), |(s, m)| (s, Some(m)));
            if !stem.eq_ignore_ascii_case(part) { continue; }
            let Some(more) = more else { whole = v; break };
            if !more.ends_with('*') && !more.is_empty() { bytes.extend(v.as_bytes()); continue; }
            let v = if set.is_none() && let Some((s, v)) = v.split_once('\'') { set = Some(s.to_string()); v.split_once('\'').map_or(v, |x| x.1).to_string() } else { v };
            bytes.extend(escaped(v.as_bytes(), b'%'));
        }
        if !bytes.is_empty() { whole = in_charset(set.as_deref().filter(|s| !s.is_empty()).or(Some("utf-8")), &bytes); }
        Some(whole).filter(|w| !w.is_empty())
    }
}

/// `=C3=A5` and `%C3%A5`.
fn escaped(b: &[u8], sign: u8) -> Vec<u8> {
    let (mut out, mut i) = (Vec::with_capacity(b.len()), 0);
    while let Some(&c) = b.get(i) {
        if c != sign { out.push(c); i += 1; continue; }
        match b.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok()) {
            Some(v) => { out.push(v); i += 3; }
            // A line that goes on below: the sign at its end, with or without blanks after it.
            None => { let end = b[i + 1..].iter().position(|c| !matches!(c, b' ' | b'\t' | b'\r')).map_or(b.len(), |n| i + 1 + n); if b.get(end) == Some(&b'\n') || end == b.len() { i = end + 1; } else { out.push(c); i += 1; } }
        }
    }
    out
}

/// `=?utf-8?Q?p=C3=A5?=`: other letters in a line that may only have plain ones. One letter may be split over two of them.
fn unfolded(t: &str) -> String {
    let (mut out, mut rest) = (String::with_capacity(t.len()), t);
    let mut held: Option<(String, Vec<u8>)> = None;
    while !rest.is_empty() {
        let one = rest.strip_prefix("=?").and_then(|r| { let (set, r) = r.split_once('?')?; let (how, r) = r.split_once('?')?; let (word, r) = r.split_once("?=")?; (set.len() < 40 && how.len() == 1).then_some((set.split('*').next().unwrap_or(""), how, word, r)) });
        if let Some((set, how, word, r)) = one {
            let b = if how.eq_ignore_ascii_case("b") { base64(word.as_bytes()) } else { escaped(word.replace('_', " ").as_bytes(), b'=') };
            match &mut held { Some((s, h)) if s == set => h.extend(b), _ => { if let Some((s, h)) = held.take() { out += &in_charset(Some(&s), &h); } held = Some((set.into(), b)); } }
            rest = r;
            // Blanks between two of them are not part of the text.
            if rest.trim_start().starts_with("=?") { rest = rest.trim_start(); }
            continue;
        }
        if let Some((s, h)) = held.take() { out += &in_charset(Some(&s), &h); }
        let end = rest.char_indices().skip(1).find(|(i, _)| rest[*i..].starts_with("=?")).map_or(rest.len(), |x| x.0);
        out += &rest[..end];
        rest = &rest[end..];
    }
    if let Some((s, h)) = held { out += &in_charset(Some(&s), &h); }
    out
}

fn next_line(b: &[u8]) -> (&[u8], &[u8]) { let n = b.iter().position(|c| *c == b'\n').map_or(b.len(), |n| n + 1); b.split_at(n) }
fn headers(b: &[u8]) -> (Headers, &[u8]) {
    let (mut all, mut rest): (Vec<(String, Vec<u8>)>, _) = (Vec::new(), b);
    loop {
        let (line, r) = next_line(rest);
        let l = line.trim_ascii_end();
        if l.is_empty() || all.len() > 2000 { rest = r; break; }
        if matches!(l[0], b' ' | b'\t') { if let Some(h) = all.last_mut() { h.1.push(b' '); h.1.extend(l.trim_ascii_start()); } }
        else if let Some(at) = l.iter().position(|c| *c == b':') { all.push((String::from_utf8_lossy(&l[..at]).trim().into(), l[at + 1..].trim_ascii().to_vec())); }
        else if !all.is_empty() { break; }
        rest = r;
    }
    (Headers(all.into_iter().map(|(n, v)| (n, any(&v))).collect()), rest)
}

/// Whether it begins as a mail does: with lines of names and what they are.
pub fn is_mail(head: &[u8]) -> bool {
    const KNOWN: &[&str] = &["from", "to", "cc", "subject", "date", "message-id", "mime-version", "received", "return-path", "content-type", "delivered-to", "reply-to", "content-transfer-encoding", "x-sender", "x-mailer", "x-unsent", "snapshot-content-location"];
    let (mut known, mut rest) = (Vec::new(), head);
    for _ in 0..40 {
        let (line, r) = next_line(rest);
        let l = line.trim_ascii_end();
        if l.is_empty() || r.is_empty() { break; }
        rest = r;
        if matches!(l[0], b' ' | b'\t') { continue; }
        let Some(at) = l.iter().position(|c| *c == b':').filter(|a| l[..*a].iter().all(|c| c.is_ascii_alphanumeric() || *c == b'-')) else { if l.starts_with(b"From ") { continue; } return false };
        let n = String::from_utf8_lossy(&l[..at]).to_ascii_lowercase();
        if KNOWN.contains(&n.as_str()) && !known.contains(&n) { known.push(n); }
    }
    known.len() >= 3 || known.len() == 2 && known.iter().any(|k| k == "mime-version" || k == "message-id")
}

#[derive(Default)]
struct Found { plain: String, page: String, attached: Vec<String>, mails: Vec<String> }

fn part(b: &[u8], deep: u32, most: usize, stop: &Stop, found: &mut Found) {
    if stop.is_set() || deep > DEEPEST { return; }
    let (h, body) = headers(b);
    body_of(&h, body, deep, most, stop, found);
}
fn body_of(h: &Headers, body: &[u8], deep: u32, most: usize, stop: &Stop, found: &mut Found) {
    let kind = h.get("Content-Type").split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    if kind.starts_with("multipart/") && let Some(mark) = h.part("Content-Type", "boundary") {
        let mark = format!("--{mark}");
        // From one line with the mark on it to the next.
        let (mut from, mut at, mut n) = (None, 0, 0);
        while at < body.len() {
            let len = next_line(&body[at..]).0.len();
            let l = body[at..at + len].trim_ascii_end();
            if l.starts_with(mark.as_bytes()) {
                if let Some(f) = from { part(&body[f..at], deep + 1, most, stop, found); n += 1; }
                from = Some(at + len);
                if &l[mark.len()..] == b"--" || n > 1000 { from = None; break; }
            }
            at += len;
        }
        if let Some(f) = from { part(&body[f..], deep + 1, most, stop, found); }
        return;
    }
    let code = h.get("Content-Transfer-Encoding").trim().to_ascii_lowercase();
    let name = h.part("Content-Disposition", "filename").or_else(|| h.part("Content-Type", "name")).map(|n| unfolded(&n));
    let is_attached = h.get("Content-Disposition").trim_start().to_ascii_lowercase().starts_with("attachment");
    let is_text = kind.is_empty() || kind.starts_with("text/");
    if (!is_text || is_attached) && kind != "message/rfc822" { if name.is_some() || is_attached { let size = if code == "base64" { body.len() / 4 * 3 } else { body.len() }; found.attached.push(format!("{} ({} KB)", name.unwrap_or_else(|| "without a name".into()), size.div_ceil(1024))); } return; }
    let b = match code.as_str() { "base64" => base64(body), "quoted-printable" => escaped(body, b'='), _ => body.to_vec() };
    if kind == "message/rfc822" { let mut o = Out::new(most, stop); mail_at(&b, deep + 1, &mut o); found.mails.push(o.end()); return; }
    let set = h.part("Content-Type", "charset");
    let into = if kind == "text/html" { &mut found.page } else if matches!(kind.as_str(), "text/plain" | "") { &mut found.plain } else { return };
    if !into.is_empty() { *into += "\n"; }
    *into += &if kind == "text/html" && set.is_none() { html::decoded(&b) } else { in_charset(set.as_deref(), &b) };
}

pub fn mail(b: &[u8], out: &mut Out) { mail_at(b, 0, out); }
fn mail_at(b: &[u8], deep: u32, out: &mut Out) {
    let (h, body) = headers(b);
    for n in ["From", "To", "Cc", "Date", "Subject"] { let v = h.get(n); if !v.is_empty() { out.add(&format!("{n}: {}\n", unfolded(v))); } }
    let mut f = Found::default();
    body_of(&h, body, deep, out.left(), out.stop, &mut f);
    told(f, out);
}
fn told(f: Found, out: &mut Out) {
    if !f.attached.is_empty() { out.add(&format!("Attachments: {}\n", f.attached.join(", "))); }
    out.line();
    let mut page = Out::new(out.left(), out.stop);
    if !f.page.is_empty() { html::text(&f.page, &mut page); }
    let page = page.end();
    // Some send only "your program cannot show this" as plain text.
    let plain = f.plain.replace("\r\n", "\n");
    out.add(if plain.trim().is_empty() || plain.len() < 300 && page.len() > plain.len() * 3 { &page } else { plain.trim() });
    for m in f.mails { out.fresh(); out.line(); out.add("Attached mail:\n"); out.add(&m); }
}

// ---- as Outlook keeps them

pub fn outlook(o: &Old, out: &mut Out) { outlook_at(o, 0, 0, out); }
fn outlook_at(o: &Old, folder: usize, deep: u32, out: &mut Out) {
    if deep > DEEPEST { return; }
    let inside = o.inside(folder);
    let fixed = o.find(folder, "__properties_version1.0").map(|i| o.read(i)).unwrap_or_default();
    let number = |id: u16| fixed.get(if deep == 0 { 32 } else { 24 }..).unwrap_or_default().chunks(16).find(|e| u16_at(e, 2) == Some(id)).and_then(|e| u64_at(e, 8));
    let page = number(0x3FFD).or(number(0x3FDE)).map(|n| n as u32).filter(|n| *n != 0).unwrap_or(1252);
    let bytes = |list: &[usize], id: &str| list.iter().find_map(|i| { let kind = o.all[*i].name.strip_prefix("__substg1.0_")?.strip_prefix(id)?; Some((o.read(*i), kind.to_ascii_uppercase())) });
    let words = |list: &[usize], id: &str| bytes(list, id).map(|(b, kind)| if kind.starts_with("001F") { utf16(&b) } else { decode(page, &b) }).map(|t| t.trim_end_matches('\0').trim().to_string()).filter(|t| !t.is_empty());
    let from = (words(&inside, "0C1A"), words(&inside, "5D01").or_else(|| words(&inside, "0C1F").filter(|a| a.contains('@'))));
    let from = match from { (Some(n), Some(a)) if n != a => format!("{n} <{a}>"), (Some(n), _) => n, (_, a) => a.unwrap_or_default() };
    // Since 1601, in tenths of millionths of a second.
    let date = number(0x0039).or(number(0x0E06)).map(|t| wf_base::time::stamp(t as f64 / 10_000.0 - 11_644_473_600_000.0)).unwrap_or_default();
    for (n, v) in [("From", from), ("To", words(&inside, "0E04").unwrap_or_default()), ("Cc", words(&inside, "0E03").unwrap_or_default()), ("Date", date), ("Subject", words(&inside, "0037").unwrap_or_default())] { if !v.is_empty() { out.add(&format!("{n}: {v}\n")); } }
    let mut f = Found { plain: words(&inside, "1000").unwrap_or_default(), ..Found::default() };
    if let Some((b, kind)) = bytes(&inside, "1013") { f.page = if kind.starts_with("001F") { words(&inside, "1013").unwrap_or_default() } else { number(0x3FDE).map_or_else(|| html::decoded(&b), |cp| decode(cp as u32, &b)) }; }
    if f.plain.is_empty() && f.page.is_empty() && let Some((b, _)) = bytes(&inside, "1009") { let mut r = Out::new(out.left(), out.stop); rtf::text(&unpacked(&b), &mut r); f.plain = r.end(); }
    for i in inside.iter().filter(|i| o.all[**i].name.starts_with("__attach_version1.0_")).take(1000) {
        let of = o.inside(*i);
        if let Some(m) = of.iter().find(|i| o.all[**i].is_folder && o.all[**i].name.ends_with("3701000D")) { let mut r = Out::new(out.left(), out.stop); outlook_at(o, *m, deep + 1, &mut r); f.mails.push(r.end()); continue; }
        f.attached.push(words(&of, "3707").or_else(|| words(&of, "3704")).or_else(|| words(&of, "3001")).unwrap_or_else(|| "without a name".into()));
    }
    told(f, out);
}

/// Rich text the way Outlook packs it: it begins with words that every one has.
fn unpacked(b: &[u8]) -> Vec<u8> {
    const FIRST: &[u8] = b"{\\rtf1\\ansi\\mac\\deff0\\deftab720{\\fonttbl;}{\\f0\\fnil \\froman \\fswiss \\fmodern \\fscript \\fdecor MS Sans SerifSymbolArialTimes New RomanCourier{\\colortbl\\red0\\green0\\blue0\r\n\\par \\pard\\plain\\f0\\fs20\\b\\i\\u\\tab\\tx";
    let raw = u32_at(b, 4).unwrap_or(0) as usize;
    if u32_at(b, 8) == Some(0x414C_454D) { return b.get(16..).unwrap_or_default().iter().copied().take(raw).collect(); }
    if u32_at(b, 8) != Some(0x7546_5A4C) { return Vec::new(); }
    let mut known = [b' '; 4096];
    known[..FIRST.len()].copy_from_slice(FIRST);
    let (mut to, mut out, mut i) = (FIRST.len(), Vec::with_capacity(raw.min(b.len().saturating_mul(9))), 16);
    while let Some(&marks) = b.get(i) {
        i += 1;
        for bit in 0..8 {
            if marks >> bit & 1 == 0 { let Some(&c) = b.get(i) else { return out }; out.push(c); known[to] = c; to = (to + 1) % 4096; i += 1; continue; }
            let Some(two) = b.get(i..i + 2) else { return out };
            let v = u16::from_be_bytes([two[0], two[1]]) as usize;
            i += 2;
            let from = v >> 4;
            if from == to { return out; }
            for k in 0..(v & 15) + 2 { let c = known[(from + k) % 4096]; out.push(c); known[to] = c; to = (to + 1) % 4096; }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::old::made;
    fn t(b: &[u8]) -> String { let s = Stop::new(); let mut o = Out::new(100_000, &s); mail(b, &mut o); o.end() }
    const MAIL: &str = "Received: from a\r\n by b\r\nFrom: =?utf-8?B?w4VrZSDDhA==?= <ake@example.com>\r\nTo: b@example.com\r\nSubject: =?iso-8859-1?Q?M=F6te_p=E5?=\r\n =?iso-8859-1?Q?_m=E5ndag?=\r\nMIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=\"x;1\"\r\n\r\npreamble\r\n--x;1\r\nContent-Type: multipart/alternative; boundary=y\r\n\r\n--y\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: quoted-printable\r\n\r\nHej p=C3=A5 dig, vi ses klock=\r\nan nio.\r\n--y\r\nContent-Type: text/html\r\n\r\n<p>Hej</p>\r\n--y--\r\n--x;1\r\nContent-Type: application/pdf\r\nContent-Disposition: attachment; filename*0*=utf-8''r%C3%A4k; filename*1=ning.pdf\r\nContent-Transfer-Encoding: base64\r\n\r\nAAAA\r\n--x;1--\r\n";
    #[test]
    fn as_they_are_sent() {
        assert!(is_mail(MAIL.as_bytes()) && !is_mail(b"note: this\nand: that\n") && !is_mail(b"{\"a\": 1}"));
        assert_eq!(t(MAIL.as_bytes()), "From: Åke Ä <ake@example.com>\nTo: b@example.com\nSubject: Möte på måndag\nAttachments: räkning.pdf (1 KB)\n\nHej på dig, vi ses klockan nio.");
        let page = "From: a@example.com\nMIME-Version: 1.0\nContent-Type: text/html; charset=iso-8859-1\nContent-Transfer-Encoding: base64\n\nPHA+5TwvcD4=\n";
        assert_eq!(t(page.as_bytes()), "From: a@example.com\n\nå");
    }
    #[test]
    fn broken_ones_come_to_an_end() {
        for i in 0..MAIL.len() { t(&MAIL.as_bytes()[..i]); t(&MAIL.as_bytes()[i..]); is_mail(&MAIL.as_bytes()[i..]); }
        let mut deep = String::new();
        for i in 0..3000 { deep += &format!("Content-Type: multipart/mixed; boundary=b{i}\n\n--b{i}\n"); }
        t(deep.as_bytes());
        for w in ["=?", "=?a?b?c", "=?utf-8?q?=?=", "=?utf-8?q?=C3?= =?utf-8?q?=A5?=", "a=?x?z?å?="] { unfolded(w); }
        assert_eq!(unfolded("=?utf-8?q?=C3?= =?utf-8?q?=A5?= b"), "å b");
    }
    #[test]
    fn as_outlook_keeps_them() {
        let w = |t: &str| t.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<u8>>();
        let mut fixed = vec![0u8; 32];
        for (tag, v) in [(0x3FFD_0003u32, 1252u64), (0x0039_0040, 134_115_336_000_000_000)] { fixed.extend(tag.to_le_bytes()); fixed.extend([0; 4]); fixed.extend(v.to_le_bytes()); }
        let mut parts = vec![("__properties_version1.0", fixed), ("__substg1.0_0037001F", w("Möte")), ("__substg1.0_0C1A001E", b"\xc5ke".to_vec()), ("__substg1.0_5D01001F", w("ake@example.com")), ("__attach_version1.0_#00000000/__substg1.0_3707001F", w("bild.png"))];
        // The example in Microsoft's own description of the packing.
        let packed = [0x2du8, 0, 0, 0, 0x2b, 0, 0, 0, 0x4c, 0x5a, 0x46, 0x75, 0xf1, 0xc5, 0xc7, 0xa7, 0x03, 0, 0x0a, 0, 0x72, 0x63, 0x70, 0x67, 0x31, 0x32, 0x35, 0x42, 0x32, 0x0a, 0xf3, 0x20, 0x68, 0x65, 0x6c, 0x09, 0, 0x20, 0x62, 0x77, 0x05, 0xb0, 0x6c, 0x64, 0x7d, 0x0a, 0x80, 0x0f, 0xa0];
        assert_eq!(unpacked(&packed), b"{\\rtf1\\ansi\\ansicpg1252\\pard hello world}\r\n");
        parts.push(("__substg1.0_10090102", packed.to_vec()));
        let b = made(&parts);
        let o = Old::open(&b).unwrap();
        let s = Stop::new();
        let mut out = Out::new(1000, &s);
        outlook(&o, &mut out);
        let t = out.end();
        assert!(t.starts_with("From: Åke <ake@example.com>\nDate: 2025-12-") && t.ends_with("\nSubject: Möte\nAttachments: bild.png\n\nhello world"), "{t}");
        for i in 0..packed.len() { unpacked(&packed[..i]); let mut p = packed; p[i] ^= 0xFF; unpacked(&p); }
    }
}
