//! An answer as somebody would read it to another: one sentence or list item a line, links by their names, tables row by row, no code.
use wf_base::text::is_unseen;

/// Text without its Markdown, as it is read aloud: a line for each piece, each with an end. Code is left out when there is anything else.
pub fn aloud(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let (mut out, mut code, mut fence) = (Said::default(), Vec::new(), None::<char>);
    let mut at = 0;
    while let Some(line) = lines.get(at) {
        at += 1;
        let bare = line.trim();
        if let Some(sign) = ['`', '~'].into_iter().find(|s| bare.chars().take_while(|c| c == s).count() >= 3) {
            // "```x```" on one line is no block.
            if fence == Some(sign) { fence = None; out.end(); continue; }
            if fence.is_none() && !bare.trim_start_matches(sign).contains(sign) { fence = Some(sign); out.end(); continue; }
        }
        if fence.is_some() { code.push(bare); continue; }
        if let Some(head) = lines.get(at).filter(|next| line.contains('|') && is_ruler(next)).map(|_| cells(line)) {
            at += 1;
            let rows: Vec<Vec<String>> = lines.iter().skip(at).take_while(|l| l.contains('|')).map(|l| cells(l)).collect();
            at += rows.len();
            out.end();
            if head.len() == 2 { out.whole(&pair(&head)); }
            for row in rows { out.whole(&if head.len() == 2 { pair(&row) } else { by_head(&head, &row) }); }
            continue;
        }
        let (inner, starts, number) = block(bare);
        if inner.is_empty() || is_rule(inner) || is_reference(inner) { out.end(); continue; }
        if starts { out.end(); }
        for (i, part) in inline(inner).split('\n').enumerate() {
            if i > 0 { out.end(); }
            out.add(&match number.filter(|_| i == 0) { Some(n) => format!("{n}: {part}"), None => part.to_string() });
        }
        if starts && bare.starts_with('#') { out.end(); }
    }
    out.end();
    if out.lines.is_empty() && code.iter().map(|l| l.len()).sum::<usize>() <= 200 { for line in code { out.whole(line); } }
    out.lines.join("\n")
}

/// The lines as they come together. A line that goes on in small letters belongs to the one before.
#[derive(Default)]
struct Said { lines: Vec<String>, open: String }
impl Said {
    fn add(&mut self, part: &str) {
        let part = tidy(part);
        let goes_on = part.chars().next().is_some_and(char::is_lowercase) && !self.open.ends_with(['.', '!', '?', ':']);
        if !goes_on { self.end(); }
        if part.is_empty() { return; }
        if !self.open.is_empty() { self.open.push(' '); }
        self.open.push_str(&part);
    }
    fn whole(&mut self, line: &str) { self.end(); self.add(line); self.end(); }
    /// Without an end the voice would run into the next line.
    fn end(&mut self) {
        let mut line = std::mem::take(&mut self.open);
        if !line.chars().any(char::is_alphanumeric) { return; }
        while line.ends_with([',', ' ', '-', '–', '—']) { line.pop(); }
        if !line.trim_end_matches(['"', '”', '“', '»', '’', '\'', ')', ']']).ends_with(['.', '!', '?', ':', ';', '…', '。', '！', '？', '।', '؟']) { line.push('.'); }
        self.lines.push(line);
    }
}

/// What stands on a line without the marks of its kind, whether it begins something of its own, and its number in a list.
fn block(line: &str) -> (&str, bool, Option<&str>) {
    let mut line = line;
    while let Some(rest) = line.strip_prefix('>') { line = rest.trim_start(); }
    let heading = line.trim_start_matches('#');
    if heading.len() < line.len() && line.len() - heading.len() <= 6 && (heading.is_empty() || heading.starts_with(' ')) { return (heading.trim_end_matches('#').trim(), true, None); }
    if let Some(rest) = ["- ", "* ", "+ ", "• ", "◦ ", "▪ ", "– ", "· "].iter().find_map(|m| line.strip_prefix(m)) {
        let rest = rest.trim_start();
        return (["[ ] ", "[x] ", "[X] "].iter().find_map(|b| rest.strip_prefix(b)).unwrap_or(rest).trim(), true, None);
    }
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    if (1..=3).contains(&digits) && let (Some(number), Some(rest)) = (line.get(..digits), line.get(digits..)) && let Some(rest) = rest.strip_prefix(". ").or_else(|| rest.strip_prefix(") ")) {
        return (rest.trim(), true, Some(number));
    }
    (line, false, None)
}
fn is_rule(line: &str) -> bool {
    let mut signs = line.chars().filter(|c| !c.is_whitespace());
    signs.next().is_some_and(|first| "-*_=".contains(first) && signs.clone().count() >= 2 && signs.all(|c| c == first))
}
/// `[1]: https://…`, which only a link further up needs.
fn is_reference(line: &str) -> bool { line.starts_with('[') && line.split_once("]:").is_some_and(|(name, to)| !name.contains(' ') && to.trim_start().starts_with(['h', '<', '/', '#', 'm']) && !to.trim().contains(' ')) }
/// `|---|:--:|` under the names of a table.
fn is_ruler(line: &str) -> bool { line.contains('-') && line.contains('|') && line.trim().chars().all(|c| matches!(c, '|' | '-' | ':' | ' ' | '\t')) }

fn cells(line: &str) -> Vec<String> {
    let line = line.trim();
    let line = line.strip_prefix('|').unwrap_or(line);
    let line = if line.ends_with("\\|") { line } else { line.strip_suffix('|').unwrap_or(line) };
    let (mut all, mut cell, mut in_code, mut escaped) = (Vec::new(), String::new(), false, false);
    for c in line.chars() {
        if c == '|' && !in_code && !escaped { all.push(std::mem::take(&mut cell)); continue; }
        if c == '|' && escaped && in_code { cell.pop(); }
        if c == '`' { in_code = !in_code; }
        escaped = c == '\\' && !escaped;
        cell.push(c);
    }
    all.push(cell);
    all.iter().map(|c| tidy(&inline(c.trim()).replace('\n', ", "))).collect()
}
/// "Monday: rain"
fn pair(row: &[String]) -> String { row.iter().filter(|c| !c.is_empty()).map(String::as_str).collect::<Vec<_>>().join(": ") }
/// "Monday: Weather rain, Wind 3 m/s"
fn by_head(head: &[String], row: &[String]) -> String {
    let first = row.first().map(String::as_str).unwrap_or_default();
    let rest: Vec<String> = row.iter().enumerate().skip(1).filter(|(_, c)| c.chars().any(char::is_alphanumeric))
        .map(|(i, c)| match head.get(i).filter(|h| !h.is_empty()) { Some(h) => format!("{h} {c}"), None => c.clone() }).collect();
    match (first.is_empty(), rest.is_empty()) { (false, false) => format!("{first}: {}", rest.join(", ")), (false, true) => first.to_string(), _ => rest.join(", ") }
}

/// Where the piece that is opened here ends: the place of `close` that belongs to it, on the same line and not too far off.
fn closing(s: &[char], from: usize, open: char, close: char) -> Option<usize> {
    let mut depth = 0usize;
    for (i, c) in s.iter().enumerate().skip(from).take(4000) {
        if *c == '\\' || i > 0 && s.get(i - 1) == Some(&'\\') { continue; }
        if *c == close { if depth == 0 { return Some(i); } depth -= 1; } else if *c == open { depth += 1; }
    }
    None
}
const TAGS: [&str; 48] = ["a", "b", "i", "u", "s", "p", "q", "em", "strong", "br", "hr", "div", "span", "ul", "ol", "li", "sub", "sup", "code", "pre", "kbd", "h1", "h2", "h3", "h4", "h5", "h6", "table", "thead", "tbody", "tr", "td", "th", "details", "summary", "img", "small", "mark", "del", "ins", "blockquote", "center", "font", "big", "dl", "dt", "dd", "section"];

/// The words of a line without marks. A new line stands where `<br>` does.
fn inline(text: &str) -> String { let s: Vec<char> = text.chars().collect(); let mut out = String::with_capacity(text.len()); run(&s, &mut out, 0); out }
fn run(s: &[char], out: &mut String, depth: usize) {
    let is_word = |c: Option<&char>| c.is_some_and(|c| c.is_alphanumeric());
    let is_free = |c: Option<&char>| c.is_none_or(|c| c.is_whitespace());
    let starts = |at: usize, with: &str| with.chars().enumerate().all(|(i, c)| s.get(at + i).is_some_and(|x| x.eq_ignore_ascii_case(&c)));
    let of = |from: usize, to: usize| s.get(from..to).unwrap_or_default();
    let mut i = 0;
    while let Some(&c) = s.get(i) {
        let before = i.checked_sub(1).and_then(|b| s.get(b));
        match c {
            '\\' if s.get(i + 1).is_some_and(char::is_ascii_punctuation) && s.get(i + 1) != Some(&'\\') => { out.extend(s.get(i + 1)); i += 2; continue; }
            '`' => {
                let ticks = s.iter().skip(i).take_while(|c| **c == '`').count();
                let end = (i + ticks..s.len()).find(|e| s.iter().skip(*e).take_while(|c| **c == '`').count() == ticks && s.get(e - 1) != Some(&'`'));
                if let Some(end) = end { out.push_str(&name_of_path(&of(i + ticks, end).iter().collect::<String>())); i = end; }
                i += ticks; continue;
            }
            '!' if s.get(i + 1) == Some(&'[') => { i += 1; continue; }
            '[' => {
                if s.get(i + 1) == Some(&'^') && let Some(end) = closing(s, i + 1, '[', ']') { i = end + 1; continue; }
                if depth < 4 && let Some(end) = closing(s, i + 1, '[', ']') {
                    let (open, close) = match s.get(end + 1) { Some('(') => ('(', ')'), Some('[') => ('[', ']'), _ => (' ', ' ') };
                    if open != ' ' && let Some(last) = closing(s, end + 2, open, close) { run(of(i + 1, end), out, depth + 1); i = last + 1; continue; }
                }
            }
            '<' => if let Some(end) = closing(s, i + 1, '<', '>') {
                let inside: String = of(i + 1, end).iter().collect();
                let name: String = inside.trim_start_matches('/').chars().take_while(char::is_ascii_alphanumeric).collect::<String>().to_ascii_lowercase();
                if inside.starts_with("http") || inside.contains('@') && !inside.contains(' ') { run(of(i + 1, end), out, depth + 1); i = end + 1; continue; }
                if inside.starts_with("!--") || TAGS.contains(&name.as_str()) { if matches!(name.as_str(), "br" | "p" | "li" | "div" | "tr") { out.push('\n'); } i = end + 1; continue; }
            },
            '&' => if let Some(end) = (i + 2..i + 10).find(|e| s.get(*e) == Some(&';')) && let Some(c) = entity(&of(i + 1, end).iter().collect::<String>()) { out.push(c); i = end + 1; continue; },
            '*' | '_' | '~' | '=' => {
                let signs = s.iter().skip(i).take_while(|x| **x == c).count();
                let after = s.get(i + signs);
                let is_mark = match c {
                    '*' if signs == 1 => !(is_word(before) && is_word(after)) && !(is_free(before) && is_free(after)),
                    '*' => true,
                    '_' => !(is_word(before) && is_word(after)) && !(is_free(before) && is_free(after)),
                    _ => signs == 2 && is_free(before) != is_free(after),
                };
                if !is_mark { out.extend(of(i, i + signs)); }
                i += signs; continue;
            }
            'h' | 'H' | 'w' | 'W' if !is_word(before) && ["http://", "https://", "www."].iter().any(|a| starts(i, a)) => {
                let mut end = i + s.iter().skip(i).take_while(|c| !c.is_whitespace() && !matches!(c, '<' | '>' | '"' | '”' | '»' | '`' | '|')).count();
                while end > i && matches!(s.get(end - 1), Some('.' | ',' | ';' | ':' | '!' | '?' | '\'' | '*' | '_' | ']')) || s.get(end.wrapping_sub(1)) == Some(&')') && !of(i, end).contains(&'(') { end -= 1; }
                out.push_str(&site(&of(i, end).iter().collect::<String>())); i = end.max(i + 1); continue;
            }
            // A place on the disk is known by the name at its end. In quotation marks it can have spaces.
            'A'..='Z' | 'a'..='z' | '%' if !is_word(before) && (s.get(i + 1) == Some(&':') && s.get(i + 2) == Some(&'\\') || c == '%') => {
                let quoted = before.and_then(|b| [('"', '"'), ('“', '”'), ('”', '”'), ('„', '“'), ('„', '”'), ('«', '»'), ('»', '«'), ('\'', '\''), ('‘', '’')].iter().filter(|q| q.0 == *b).find_map(|q| (i..i + 300).find(|e| s.get(*e) == Some(&q.1))));
                let mut end = quoted.unwrap_or_else(|| i + s.iter().skip(i).take_while(|c| !c.is_whitespace() && !matches!(c, '"' | '<' | '>' | '|')).count());
                while quoted.is_none() && end > i + 1 && matches!(s.get(end - 1), Some('.' | ',' | ';' | ':' | '!' | '?' | '*' | ')')) { end -= 1; }
                out.push_str(&name_of_path(&of(i, end).iter().collect::<String>())); i = end.max(i + 1); continue;
            }
            '|' => { out.push(','); i += 1; continue; }
            '→' | '➜' | '➔' | '⇒' | '⟶' => { while out.ends_with(' ') { out.pop(); } out.push(','); i += 1; continue; }
            c if is_picture(c) => { i += 1; continue; }
            _ => {}
        }
        out.push(c);
        i += 1;
    }
}
/// "https://www.example.com/a/b?c" is "example.com" to whoever hears it.
fn site(address: &str) -> String {
    let rest = address.split_once("://").map_or(address, |(_, r)| r);
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = host.rsplit('@').next().unwrap_or_default().split(':').next().unwrap_or_default();
    host.strip_prefix("www.").unwrap_or(host).to_string()
}
fn name_of_path(path: &str) -> String {
    let is_path = path.contains('\\') && (path.starts_with('%') || path.starts_with("\\\\") || path.chars().nth(1) == Some(':'));
    if is_path { path.trim_end_matches('\\').rsplit('\\').next().filter(|n| !n.is_empty()).unwrap_or(path).to_string() } else { path.to_string() }
}
fn entity(name: &str) -> Option<char> {
    Some(match name {
        "amp" => '&', "lt" => '<', "gt" => '>', "quot" => '"', "apos" => '\'', "nbsp" => ' ', "ndash" => '–', "mdash" => '—', "hellip" => '…', "deg" => '°', "euro" => '€', "times" => '×',
        n => { let n = n.strip_prefix('#')?; return match n.strip_prefix(['x', 'X']) { Some(h) => u32::from_str_radix(h, 16), None => n.parse() }.ok().and_then(char::from_u32).filter(|c| !c.is_control()); }
    })
}
/// Faces, flags, ticks and what joins them.
fn is_picture(c: char) -> bool {
    matches!(c as u32, 0x1F000..=0x1FAFF | 0x2190..=0x21FF | 0x2300..=0x23FF | 0x2460..=0x24FF | 0x25A0..=0x27BF | 0x2900..=0x297F | 0x2B00..=0x2BFF | 0xFE00..=0xFE0F | 0x20E3 | 0xE0000..=0xE01EF)
}
/// One space at a time, and none before a comma that lost its word.
fn tidy(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for word in text.split_whitespace() {
        let mut chars = word.chars().filter(|c| !is_unseen(*c) || *c == '\u{200c}').peekable();
        let Some(first) = chars.peek().copied() else { continue };
        let joins = matches!(first, ',' | '.' | '!' | '?' | ';' | ':' | ')') && (word.chars().count() == 1 || first == ',');
        if out.is_empty() && matches!(first, ',' | ':' | ';') && word.chars().count() == 1 { continue; }
        if !out.is_empty() && !joins { out.push(' '); }
        out.extend(chars);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn it_is_said_without_marks() {
        let mut wrong = Vec::new();
        for (text, is) in [
            ("**Done.** Your _snake_ game is open.", "Done. Your snake game is open."), ("Klart", "Klart."), ("", ""), ("🎉 …\n\n", ""), ("Klart 🎉", "Klart."),
            ("# Three files\n\nThey were moved:\n\n- Rome\n- **Paris**\n* Photos (4)\n+ [x] Drafts,", "Three files.\nThey were moved:\nRome.\nParis.\nPhotos (4).\nDrafts."),
            ("- [x] Tidied\n- [ ] Sent", "Tidied.\nSent."), ("1. Open it\n2) Close it", "1: Open it.\n2: Close it."), ("> Said *so*\n> and so", "Said so and so."), ("One\nTwo\nand three", "One.\nTwo and three."),
            ("See [the page](https://example.com/a_(b)?c=d) and [that][1].\n\n[1]: https://example.com", "See the page and that."), ("It is at https://www.example.com/a/b?c=1.", "It is at example.com."), ("(https://example.com/x)", "(example.com)."),
            ("<https://example.com/x> or write to <anna@example.com>", "example.com or write to anna@example.com."), ("![A red house](house.png)", "A red house."), ("As said[^1].", "As said."),
            ("Run `npm test` in `C:\\Users\\x y\\Code`", "Run npm test in Code."), ("It lies in C:\\Users\\x\\Documents\\Report.docx now", "It lies in Report.docx now."), ("It lies in \"C:\\Users\\x y\\My plan.docx\", or (C:\\a\\b.txt).", "It lies in \"My plan.docx\", or (b.txt)."), ("50 % of 100 %, not %a", "50 % of 100 %, not %a."), ("Look in %TEMP%\\logs\\new.log.", "Look in new.log."),
            ("2 * 3 = 6, 5*3 = 15 and snake_case_name", "2 * 3 = 6, 5*3 = 15 and snake_case_name."),
            ("a **b**c ~~d~~ ==e== \\*f\\* __g__ ***h***", "a bc d e *f* g h."), ("Tom &amp; Jerry &#8211; &nbsp;5 &lt; 6 &unknown;", "Tom & Jerry – 5 < 6 &unknown;"), ("One<br>Two<b>!</b> <your name>", "One.\nTwo! <your name>."),
            ("Before\n```js\nlet a = 1;\n```\nAfter", "Before.\nAfter."), ("```\nnpm i\n```", "npm i."), ("Open\n---\nand shut", "Open.\nand shut."), ("Settings → Sound → Volume", "Settings, Sound, Volume."), ("He said \"yes.\"", "He said \"yes.\""), ("Θέλετε;", "Θέλετε;"),
            ("| Day | Weather |\n|---|:-:|\n| Monday | **Rain** |\n| Tuesday | |\nThat is all", "Day: Weather.\nMonday: Rain.\nTuesday.\nThat is all."),
            ("Name | Size | Changed\n--- | --- | ---\na\\|b.txt | 12 kB | `x|y`\n|| 3 kB | - |", "a|b.txt: Size 12 kB, Changed x|y.\nSize 3 kB."),
        ] { let got = aloud(text); if got != is { wrong.push(format!("{text:?}\n  is {got:?}\n not {is:?}")); } }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }
    #[test]
    fn nothing_breaks_it() {
        let signs: Vec<char> = "*_`~[]()<>!|\\-#>1. \nå🎉&;:=hw%C\u{301}".chars().collect();
        let mut n = 7u64;
        for _ in 0..60_000 {
            let text: String = (0..24).filter_map(|_| { n = n.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); signs.get((n >> 33) as usize % signs.len()) }).collect();
            std::hint::black_box(aloud(&text));
        }
        for long in ["[".repeat(20_000), "*".repeat(100_000), "`a".repeat(5_000), "<a".repeat(20_000), "|-".repeat(20_000), "[a](".repeat(10_000), "> ".repeat(50_000), "“C:\\ ".repeat(20_000)] {
            let clock = std::time::Instant::now();
            aloud(&long);
            println!("{}: {:?}", long.chars().take(4).collect::<String>(), clock.elapsed());
            assert!(clock.elapsed().as_millis() < 3000, "{} took {:?}", long.chars().take(4).collect::<String>(), clock.elapsed());
        }
    }
}
