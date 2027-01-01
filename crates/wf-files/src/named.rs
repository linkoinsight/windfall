//! What a command line names, so that what is there can be kept before the line does something to it. A guess on the safe side: too much costs
//! little, for only what is really changed is copied.
use crate::{disk, paths};
use std::path::{Path, PathBuf};

const MOST: usize = 60;

/// For [`crate::Keep::before`]: first the files and folders that the line names, also in programs it hands on in quotes, then the folder it works
/// in. What a script does that it only calls is not known here, but the folder is watched as a whole.
pub fn named_in(line: &str, folder: Option<&Path>) -> Vec<PathBuf> {
    let folder = folder.map_or_else(paths::home, Path::to_path_buf);
    let mut out = Vec::new();
    // Nothing is asked of another computer here, for that may take long.
    let is_near = !disk::is_far(&folder);
    look(line.get(..line.floor_char_boundary(100_000)).unwrap_or(line), &folder, is_near, 0, &mut out);
    // What nobody changes without being asked by Windows first.
    let not: Vec<PathBuf> = ["SystemRoot", "ProgramFiles", "ProgramFiles(x86)"].iter().filter_map(|v| std::env::var_os(v).map(PathBuf::from)).collect();
    out.retain(|p| !not.iter().any(|n| disk::is_in(p, n)));
    out.truncate(MOST);
    if !out.iter().any(|p| disk::same(p, &folder)) { out.push(folder); }
    out
}
fn look(line: &str, folder: &Path, is_near: bool, depth: usize, out: &mut Vec<PathBuf>) {
    for (word, is_quoted) in words(line) {
        if out.len() > MOST * 2 { return; }
        let found = path(&word, is_quoted, folder, is_near);
        // Not one itself: a line for another program, or a text with one in it.
        if found.is_none() && is_quoted && depth < 3 && word.contains(['\\', '/', '.', ' ']) { look(&word, folder, is_near, depth + 1, out); }
        if let Some(p) = found && !out.iter().any(|o| disk::same(o, &p)) { out.push(p); }
    }
}
/// What stands between quotes in one piece, and everything else as far as nothing of the language comes between.
fn words(line: &str) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    let mut c = line.chars().peekable();
    let mut word = String::new();
    while let Some(x) = c.next() {
        match x {
            '\'' | '"' | '‘' | '’' | '“' | '”' => {
                let is_end = |y: char| if matches!(x, '"' | '“' | '”') { matches!(y, '"' | '“' | '”') } else { matches!(y, '\'' | '‘' | '’') };
                let mut text = String::new();
                while let Some(y) = c.next() {
                    if is_end(y) { if c.peek().is_some_and(|z| is_end(*z)) { c.next(); text.push(y); continue; } break; }
                    // An escaped one, in PowerShell and in most others.
                    if matches!(y, '`' | '\\') && x == '"' && c.peek() == Some(&'"') { text.push('"'); c.next(); continue; }
                    text.push(y);
                }
                // "-out:'x y'" and "C:\Users\"$name"\x": what stands before belongs to it.
                if word.ends_with(['\\', '/']) { text.insert_str(0, &word); word.clear(); } else if !word.is_empty() { out.push((std::mem::take(&mut word), false)); }
                out.push((text, true));
            }
            c if c.is_whitespace() || ";|,(){}<>&=`@[]\n".contains(c) => if !word.is_empty() { out.push((std::mem::take(&mut word), false)); },
            _ => word.push(x),
        }
    }
    if !word.is_empty() { out.push((word, false)); }
    out
}
fn path(word: &str, is_quoted: bool, folder: &Path, is_near: bool) -> Option<PathBuf> {
    let mut w = word.trim();
    if w.is_empty() || w.len() > 32_000 || w.contains("://") || w.contains(['\n', '<', '>', '|', '"']) { return None; }
    // "-Path:C:\x", "/out:C:\x", and a text that has one at its end.
    let b = w.as_bytes();
    let drive = (1..b.len()).find(|&i| b.get(i) == Some(&b':') && b.get(i - 1).is_some_and(u8::is_ascii_alphabetic) && matches!(b.get(i + 1), Some(b'\\' | b'/')) && (i < 2 || !b.get(i - 2).is_some_and(u8::is_ascii_alphanumeric)));
    if let Some(i) = drive { if i > 1 { if is_quoted { return None; } w = w.get(i - 1..)?; } }
    else if !is_quoted && w.starts_with('-') { w = w.split_once(':')?.1; }
    let low = w.to_ascii_lowercase();
    let is_from_top = drive.is_some() || w.starts_with(r"\\") || low.starts_with("~\\") || low.starts_with("~/") || low == "~" || low.starts_with("$home") || low.starts_with("$env:") || low.starts_with("${env:") || low.starts_with('%');
    // As .NET calls them: "MyDocuments".
    if is_quoted && let Some(p) = paths::known(&w.strip_prefix("My").filter(|r| r.starts_with(char::is_uppercase)).map_or_else(|| w.to_string(), |r| format!("my {r}"))) { return Some(p); }
    let named = |t: &str| Some(paths::where_it_is_now(paths::tidied(&paths::opened_up(t).ok()?)));
    let whole = if is_from_top { named(w)? } else {
        let t = w.replace('/', "\\");
        // "/c" is what cmd is told, and not a disk.
        if !is_quoted && w.starts_with('/') && !w[1..].contains(['/', '\\']) { return None; }
        if t.starts_with('\\') { return paths::whole_path(w).ok().filter(|p| disk::at(p).is_ok_and(|f| f.is_some())); }
        paths::where_it_is_now(paths::tidied(&format!("{}\\{t}", folder.display())))
    };
    // Up to where nothing is certain any more: a pattern, or something that is only known when it runs.
    let mut p = PathBuf::new();
    let mut is_cut = false;
    for c in whole.components() { if let std::path::Component::Normal(n) = c && n.to_string_lossy().contains(['*', '?', '$', '%', ':']) { is_cut = true; break; } p.push(c); }
    p.file_name()?;
    if is_from_top { return Some(p); }
    // Inside the folder it is watched already; it only comes first when it is there.
    if disk::is_in(&p, folder) { return (is_near && !(is_cut && disk::same(&p, folder)) && disk::at(&p).is_ok_and(|f| f.is_some())).then_some(p); }
    word.contains(['\\', '/']).then_some(p)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Folder;
    #[test]
    fn what_a_line_names() {
        let d = Folder::new("named");
        for n in ["a.txt", "b c.txt", "sub/x.txt", "it's.txt"] { d.file(n, ""); }
        let home = paths::home();
        let docs = paths::known("documents").unwrap();
        let here = |line: &str| -> Vec<String> { named_in(line, Some(&d.path("sub/.."))).into_iter().map(|p| if disk::same(&p, &d.path("sub/..")) || disk::same(&p, &d.0) { ".".into() } else { p.strip_prefix(&d.0).map_or_else(|_| p.display().to_string(), |r| r.display().to_string()) }).collect() };
        let folder = d.0.clone();
        let named = |line: &str| -> Vec<String> { named_in(line, Some(&folder)).into_iter().map(|p| if p == folder { ".".into() } else { p.strip_prefix(&folder).map_or_else(|_| p.display().to_string(), |r| r.display().to_string()) }).collect() };
        assert_eq!(here("dir").last().unwrap(), ".");
        for (line, want) in [
            ("Get-Date", vec!["."]), ("Remove-Item a.txt, 'b c.txt'", vec!["a.txt", "b c.txt", "."]), ("rm 'it''s.txt' -Force", vec!["it's.txt", "."]), ("Remove-Item *.txt; del sub/*.tmp", vec!["sub", "."]),
            (r"Set-Content -Path:C:\wfx\y.txt -Value hi; 'z'>D:\wfz\q.txt", vec![r"C:\wfx\y.txt", r"D:\wfz\q.txt", "."]), (r"tool --out=C:/wfx/y.txt /log:C:\wfx\l.txt", vec![r"C:\wfx\y.txt", r"C:\wfx\l.txt", "."]),
            (r#"cmd /c "del C:\wfx\y.txt & copy a.txt C:\wfx\z""#, vec![r"C:\wfx\y.txt", "a.txt", r"C:\wfx\z", "."]), (r#"node -e "require('fs').writeFileSync('C:/wfx/o.txt','x')""#, vec![r"C:\wfx\o.txt", "."]),
            (r"Copy-Item ..\other\y.txt .", vec![r"..", "."]), (r"Get-ChildItem C:\wfx\*\a*.txt | Remove-Item", vec![r"C:\wfx", "."]), (r#"Remove-Item "C:\wfx\$name.txt""#, vec![r"C:\wfx", "."]),
            ("Invoke-WebRequest https://example.org/a/b.txt -OutFile sub\\x.txt", vec![r"sub\x.txt", "."]), (r"$t -replace '\d+\\w', ''", vec!["."]), (r"C:\Windows\System32\ipconfig.exe /all", vec!["."]), (r"Get-Item C:\", vec!["."]),
        ] {
            let up = folder.parent().unwrap().join("other").join("y.txt").display().to_string();
            assert_eq!(named(line), want.iter().map(|w| if *w == ".." { up.clone() } else { w.to_string() }).collect::<Vec<_>>(), "{line}");
        }
        assert_eq!(named_in("[Environment]::GetFolderPath('MyDocuments')", Some(&folder))[0], docs);
        assert_eq!(named_in(r"Remove-Item $env:USERPROFILE\wfx\a.txt, ~\wfx\b.txt, $HOME\wfx\c.txt, %USERPROFILE%\wfx\d.txt", Some(&folder))[..4], ["a", "b", "c", "d"].map(|n| home.join("wfx").join(format!("{n}.txt"))));
        assert_eq!(named_in(r"Remove-Item Documents\wfx-none.txt; dir Documents", None), [docs, home]);
        for odd in ["'", "\"", "'a", "a\\", "\\", "\\\\", "\\\\?\\", "$env:", "${env:", "C:", ":\\", "-:", "~", "å:\\x", &"\"".repeat(1001), &"å".repeat(60_000), "\0", "a\0b"] { named_in(odd, Some(&folder)); }
    }
}
