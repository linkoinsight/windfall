// Changed for Windfall: see ../../README.md.
//! Words out of tokens, with quotes that pair up.

use alloc::string::String;
use alloc::vec::Vec;

use crate::model::{LangInfo, Token};

/// A word with the times (s) of its first and last token; `lp`: log-probability of its `n` tokens together, those
/// without a letter or figure left out (which mark ends a sentence is chance).
#[derive(Clone, Debug, Default)]
pub struct W {
    pub w: String,
    pub t: f32,
    pub te: f32,
    pub lp: f32,
    pub n: usize,
}

/// The model's end-of-utterance token (v5.6): not text.
pub const EOU_TOKEN: u32 = 12;

/// Pieces -> words; "▁" starts a word, punctuation sticks to the word before.
pub fn words(pieces: &[String], tk: &[Token]) -> Vec<W> {
    let mut out: Vec<W> = Vec::new();
    for k in tk.iter().filter(|k| k.id != EOU_TOKEN) {
        let p = pieces.get(k.id as usize).map_or("", |s| s.as_str());
        let t = k.frame as f32 * crate::FRAME;
        let (lp, n) = if p.chars().any(char::is_alphanumeric) { (k.logp, 1) } else { (0.0, 0) };
        match out.last_mut() {
            Some(last) if !p.starts_with('▁') => {
                last.w.push_str(p);
                last.te = t;
                last.lp += lp;
                last.n += n;
            }
            _ => out.push(W { w: p.replace('▁', ""), t, te: t, lp, n }),
        }
    }
    out.retain(|w| !w.w.is_empty());
    out
}

/// The quote marks as the language writes them: the model writes « » (two shared tokens), shown as the model file
/// says for the language (Khmer: “ ”).
pub fn show_quotes(w: String, lang: &LangInfo) -> String {
    match lang.quotes {
        Some((a, b)) if w.contains(['«', '»']) => w.replace('«', a.encode_utf8(&mut [0; 4])).replace('»', b.encode_utf8(&mut [0; 4])),
        _ => w,
    }
}

/// A frozen sentence keeps only quotes that pair up. The model (v5.6) puts quote marks in the right places but often picks
/// the wrong direction, so the direction comes from the position first: a mark in front of a word opens, one after it
/// closes; then unmatched marks are dropped.
pub fn balance_quotes(ws: Vec<W>) -> Vec<W> {
    let edge = |s: &str, front: bool| -> usize {
        // bytes of the leading (front) or trailing run of non-letters / non-digits
        if front {
            s.char_indices().find(|(_, c)| c.is_alphanumeric()).map_or(s.len(), |(i, _)| i)
        } else {
            s.len() - s.char_indices().rev().find(|(_, c)| c.is_alphanumeric()).map_or(0, |(i, c)| i + c.len_utf8())
        }
    };
    let mut out: Vec<W> = ws
        .into_iter()
        .map(|mut w| {
            let n = edge(&w.w, true);
            w.w = crate::compat::cat2(&w.w[..n].replace('»', "«"), &w.w[n..]);
            let n = w.w.len() - edge(&w.w, false);
            w.w = crate::compat::cat2(&w.w[..n], &w.w[n..].replace('«', "»"));
            w
        })
        .collect();
    let mut open = Vec::new();
    for (i, w) in out.iter_mut().enumerate() {
        let mut t = String::new();
        for c in w.w.chars() {
            match c {
                '«' => {
                    open.push(i);
                    t.push(c);
                }
                '»' => {
                    if open.pop().is_some() {
                        t.push(c);
                    }
                }
                c => t.push(c),
            }
        }
        w.w = t;
    }
    for i in open {
        if let Some(k) = out[i].w.rfind('«') {
            out[i].w.replace_range(k..k + '«'.len_utf8(), "");
        }
    }
    out.retain(|w| !w.w.is_empty());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bq(s: &str) -> String {
        let ws = s.split(' ').map(|w| W { w: w.into(), ..W::default() }).collect();
        balance_quotes(ws).iter().map(|w| w.w.as_str()).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn quotes() {
        assert_eq!(bq("Проект «Кто сверху"), "Проект Кто сверху");
        assert_eq!(bq("Фильм Одиссея» собрал"), "Фильм Одиссея собрал");
        assert_eq!(bq("фильм »Одиссея« собрал"), "фильм «Одиссея» собрал");
        assert_eq!(bq("«Да», сказал он"), "«Да», сказал он");
        assert_eq!(bq("сказал « да"), "сказал да");
    }
}
