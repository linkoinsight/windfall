// Changed for Windfall: see ../../README.md.
//! Hints for the RNN-T / TDT beam search: phrases as an Aho-Corasick automaton over the model's pieces. Each piece of a phrase that is being
//! written is favoured a little, and what a phrase got is taken back when it breaks off (Icefall / Sherpa-ONNX ContextGraph semantics).

use alloc::collections::VecDeque;
use alloc::string::String;
use alloc::vec::Vec;

/// Default per-BPE-token log-probability bonus for context biasing.
/// Partial matches are 100% refunded on failure fallback; 1.3 sits in the sweet spot for beam=4
/// (strong enough to rescue rare / cross-script words without crowding out true paths).
pub const DEFAULT_CONTEXT_SCORE: f32 = 1.3;

/// More phrases than this are left out, the last ones first.
const MAX_PHRASES: usize = 64;

#[derive(Clone, Debug)]
struct Node {
    edges: Vec<(u32, u16)>, // sorted by token id
    fail: u16,
    pending: f32, // uncommitted bonus along current partial prefix (0 at root and at complete-match nodes)
    output: f32,  // bonus committed when entering this node (non-zero at complete-match nodes)
}

/// Compact Aho-Corasick context graph over BPE token IDs for one language.
#[derive(Clone, Debug)]
pub struct ContextGraph {
    nodes: Vec<Node>,
    /// Fast O(1) root transition table indexed by token id (`0` = no root edge).
    root: Vec<u16>,
}

impl ContextGraph {
    /// Build a context graph from explicit phrases using `pieces` and `allowed_ids`.
    /// `None` if the language can write none of them.
    pub fn from_phrases(pieces: &[String], allowed_ids: &[u32], phrases: &[&str], score: f32) -> Option<Self> {
        let score = if score > 0.0 && score.is_finite() { score } else { DEFAULT_CONTEXT_SCORE };
        let bpe = BpeEncoder::new(pieces, allowed_ids);
        let mut seqs: Vec<Vec<u32>> = Vec::new();
        for &raw in phrases.iter().take(MAX_PHRASES) {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                continue;
            }
            // Add original casing, lowercase, and title-case variants so cased models match mid-sentence & sentence-start.
            let mut variants: Vec<String> = Vec::with_capacity(3);
            variants.push(String::from(trimmed));
            let lower = to_lower(trimmed);
            if lower != trimmed {
                variants.push(lower.clone());
            }
            let titled = title_case(&lower);
            if titled != trimmed && titled != lower {
                variants.push(titled);
            }
            for v in variants {
                if let Some(ids) = bpe.encode_phrase(&v) {
                    if ids.len() <= 12 && !seqs.contains(&ids) {
                        seqs.push(ids);
                    }
                }
            }
        }
        if seqs.is_empty() {
            return None;
        }
        Some(Self::from_token_seqs(&seqs, pieces.len(), score))
    }

    /// Build the Aho-Corasick automaton directly from token ID sequences (also used by unit tests).
    pub(crate) fn from_token_seqs(seqs: &[Vec<u32>], vocab_size: usize, score: f32) -> Self {
        let mut nodes = vec![Node { edges: Vec::new(), fail: 0, pending: 0.0, output: 0.0 }];
        let mut is_end = vec![false];

        // 1. Insert all sequences into trie.
        for seq in seqs {
            if seq.is_empty() {
                continue;
            }
            let mut cur = 0usize;
            for &tok in seq {
                if let Some(&(_, next)) = nodes[cur].edges.iter().find(|&&(t, _)| t == tok) {
                    cur = next as usize;
                } else {
                    if nodes.len() >= u16::MAX as usize {
                        break;
                    }
                    let next = nodes.len() as u16;
                    nodes[cur].edges.push((tok, next));
                    nodes.push(Node { edges: Vec::new(), fail: 0, pending: 0.0, output: 0.0 });
                    is_end.push(false);
                    cur = next as usize;
                }
            }
            is_end[cur] = true;
        }

        for n in &mut nodes {
            n.edges.sort_unstable_by_key(|&(t, _)| t);
        }

        // 2. BFS: compute pending/output scores and Aho-Corasick failure links.
        let mut q = VecDeque::new();
        let root_edges = nodes[0].edges.clone();
        for &(_, child) in &root_edges {
            let c = child as usize;
            nodes[c].fail = 0;
            if is_end[c] {
                nodes[c].output = score;
                nodes[c].pending = 0.0;
            } else {
                nodes[c].pending = score;
            }
            q.push_back(c);
        }

        while let Some(u) = q.pop_front() {
            let u_pending = nodes[u].pending;
            let u_edges = nodes[u].edges.clone();
            for &(tok, child) in &u_edges {
                let c = child as usize;
                if is_end[c] {
                    nodes[c].output = u_pending + score;
                    nodes[c].pending = 0.0;
                } else {
                    nodes[c].pending = u_pending + score;
                }
                let mut f = nodes[u].fail as usize;
                while f != 0 && find_edge(&nodes[f].edges, tok).is_none() {
                    f = nodes[f].fail as usize;
                }
                let fail_target = find_edge(&nodes[f].edges, tok).unwrap_or(0);
                nodes[c].fail = fail_target;
                q.push_back(c);
            }
        }

        // 3. Build O(1) root transition lookup table.
        let mut root = vec![0u16; vocab_size.max(1)];
        for &(tok, child) in &nodes[0].edges {
            if (tok as usize) < root.len() {
                root[tok as usize] = child;
            }
        }

        ContextGraph { nodes, root }
    }

    /// Advance from `state` on emitted non-blank `token_id`, returning `(next_state, logp_delta)`.
    #[inline]
    pub fn step(&self, state: u16, token_id: u32) -> (u16, f32) {
        if state == 0 {
            let next = self.root.get(token_id as usize).copied().unwrap_or(0);
            if next == 0 {
                return (0, 0.0);
            }
            return match self.nodes.get(next as usize) {
                Some(n) => (next, n.pending + n.output),
                None => (0, 0.0),
            };
        }
        let Some(prev) = self.nodes.get(state as usize) else {
            return (0, 0.0);
        };
        let prev_pending = prev.pending;
        let mut cur = state as usize;
        let next = loop {
            let Some(cn) = self.nodes.get(cur) else {
                break 0;
            };
            if let Some(n) = find_edge(&cn.edges, token_id) {
                break n;
            }
            if cur == 0 {
                break 0;
            }
            cur = cn.fail as usize;
            if cur == 0 {
                break self.root.get(token_id as usize).copied().unwrap_or(0);
            }
        };
        match self.nodes.get(next as usize) {
            Some(n) => (next, n.pending + n.output - prev_pending),
            None => (0, -prev_pending),
        }
    }

    /// Score delta only (used in inner beam loop before creating a surviving hypothesis).
    #[inline]
    pub fn delta(&self, state: u16, token_id: u32) -> f32 {
        self.step(state, token_id).1
    }

    /// Score adjustment at end of utterance: refunds any uncommitted partial prefix bonus.
    #[inline]
    pub fn finalize(&self, state: u16) -> f32 {
        -self.nodes.get(state as usize).map_or(0.0, |n| n.pending)
    }
}

#[inline]
fn find_edge(edges: &[(u32, u16)], tok: u32) -> Option<u16> {
    if edges.len() <= 8 {
        edges.iter().find(|&&(t, _)| t == tok).map(|&(_, n)| n)
    } else {
        edges.binary_search_by_key(&tok, |&(t, _)| t).ok().map(|i| edges[i].1)
    }
}

/// Optimal SentencePiece BPE encoder (minimum pieces, tie-broken by lowest piece-ID sum = highest
/// training frequency) restricted to one language's allowed token IDs.
struct BpeEncoder<'a> {
    pieces: &'a [String],
    allowed: Vec<u32>,
}

impl<'a> BpeEncoder<'a> {
    fn new(pieces: &'a [String], allowed_ids: &[u32]) -> Self {
        let mut allowed: Vec<u32> = allowed_ids
            .iter()
            .copied()
            .filter(|&id| {
                id != 0
                    && id != crate::text::EOU_TOKEN
                    && pieces.get(id as usize).is_some_and(|p| !p.is_empty() && !p.starts_with('<'))
            })
            .collect();
        allowed.sort_unstable();
        allowed.dedup();
        BpeEncoder { pieces, allowed }
    }

    /// Encode a single word (prepends SentencePiece `▁`) using DP to find the minimum-piece,
    /// highest-frequency segmentation. Returns `None` if any byte cannot be covered.
    fn encode_word(&self, word: &str) -> Option<Vec<u32>> {
        if word.is_empty() {
            return None;
        }
        let mut s = String::with_capacity(word.len() + 3);
        s.push('▁');
        s.push_str(word);
        let n = s.len();
        // dp[i] = (piece_count, piece_id_sum, prev_byte_pos, piece_id)
        let mut dp: Vec<(usize, u64, usize, u32)> = vec![(usize::MAX, u64::MAX, 0, 0); n + 1];
        dp[0] = (0, 0, 0, 0);
        for pos in 0..n {
            let (cnt, sum, _, _) = dp[pos];
            if cnt == usize::MAX {
                continue;
            }
            let Some(rem) = s.get(pos..) else {
                continue;
            };
            for &id in &self.allowed {
                let Some(p) = self.pieces.get(id as usize) else {
                    continue;
                };
                let plen = p.len();
                if plen == 0 || plen > rem.len() || !rem.starts_with(p.as_str()) {
                    continue;
                }
                let next = pos + plen;
                let ncnt = cnt + 1;
                let nsum = sum.saturating_add(id as u64);
                let cur = dp[next];
                if ncnt < cur.0 || (ncnt == cur.0 && nsum < cur.1) {
                    dp[next] = (ncnt, nsum, pos, id);
                }
            }
        }
        if dp[n].0 == usize::MAX {
            return None;
        }
        let mut out = Vec::with_capacity(dp[n].0);
        let mut cur = n;
        while cur > 0 {
            let (_, _, prev, id) = dp[cur];
            out.push(id);
            if prev >= cur {
                return None;
            }
            cur = prev;
        }
        out.reverse();
        Some(out)
    }

    /// Encode a single word or multi-word phrase (space-separated).
    fn encode_phrase(&self, phrase: &str) -> Option<Vec<u32>> {
        let mut out = Vec::new();
        for w in phrase.split_whitespace() {
            let ids = self.encode_word(w)?;
            out.extend_from_slice(&ids);
        }
        if out.is_empty() { None } else { Some(out) }
    }
}

fn to_lower(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        for lc in c.to_lowercase() {
            out.push(lc);
        }
    }
    out
}

fn title_case(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut cap_next = true;
    for c in s.chars() {
        if c.is_whitespace() {
            out.push(c);
            cap_next = true;
        } else if cap_next {
            for uc in c.to_uppercase() {
                out.push(uc);
            }
            cap_next = false;
        } else {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aho_corasick_complete_and_partial_refund() {
        // Phrase [10, 20, 30] with score 1.5
        let cg = ContextGraph::from_token_seqs(&[vec![10, 20, 30]], 64, 1.5);

        // Complete match: 10 -> 20 -> 30 -> 99
        let (s1, d1) = cg.step(0, 10);
        let (s2, d2) = cg.step(s1, 20);
        let (s3, d3) = cg.step(s2, 30);
        let (s4, d4) = cg.step(s3, 99);
        let total_complete = d1 + d2 + d3 + d4 + cg.finalize(s4);
        assert!((total_complete - 4.5).abs() < 1e-5, "expected +4.5, got {total_complete}");

        // Abandoned partial match: 10 -> 20 -> 99 (must refund to exact 0.0!)
        let (p1, pd1) = cg.step(0, 10);
        let (p2, pd2) = cg.step(p1, 20);
        let (p3, pd3) = cg.step(p2, 99);
        let total_abandoned = pd1 + pd2 + pd3 + cg.finalize(p3);
        assert!(total_abandoned.abs() < 1e-5, "expected 0.0 refund, got {total_abandoned}");

        // Partial match cut off at EOF: 10 -> 20 -> finalize (must refund to exact 0.0!)
        let total_eof_partial = pd1 + pd2 + cg.finalize(p2);
        assert!(total_eof_partial.abs() < 1e-5, "expected 0.0 at EOF, got {total_eof_partial}");
    }

    #[test]
    fn one_piece_is_a_hint_too() {
        let pieces: Vec<String> = ["<blk>", "▁stop", "▁s", "t"].into_iter().map(String::from).collect();
        let g = ContextGraph::from_phrases(&pieces, &[1, 2, 3], &["stop"], 0.0).expect("written with one piece");
        let (s, d) = g.step(0, 1);
        assert_eq!((d, g.finalize(s)), (DEFAULT_CONTEXT_SCORE, 0.0));
    }

    #[test]
    fn context_never_panics_on_arbitrary_utf8_and_edge_cases() {
        let pieces: Vec<String> = vec!["<blk>", "▁a", "b", "▁д", "о", "б", "р", "ы", "й"]
            .into_iter()
            .map(String::from)
            .collect();
        let allowed: Vec<u32> = (1..pieces.len() as u32).collect();
        let nasty = [
            "",
            " ",
            "@",
            "@@@",
            "д",
            "д@а",
            "добрый день 🎉🚀🔥",
            "مرحبا بالعالم 中文 日本語 한국어 ខ្មែរ",
            "e\u{0301}xample\u{200d}test",
            "https://t.me/канал/123 user@домен.рф",
            "a_b_c 1234567890 ---...!!!",
        ];
        for s in nasty {
            let _ = ContextGraph::from_phrases(&pieces, &allowed, &[s], 0.0);
            let _ = ContextGraph::from_phrases(&pieces, &allowed, &[s, s], f32::NAN);
        }
        if let Some(cg) = ContextGraph::from_phrases(&pieces, &allowed, &["добрый"], 1.5) {
            // Out-of-bounds state and token IDs must never panic.
            let _ = cg.step(u16::MAX, u32::MAX);
            let _ = cg.delta(u16::MAX, u32::MAX);
            let _ = cg.finalize(u16::MAX);
        }
    }

    #[test]
    fn dp_bpe_finds_minimum_piece_segmentation() {
        // Greedy longest-match on "Aviasales" would pick "▁Avia" + "s" + "a" + "l" + "e" + "s" (6 pieces),
        // or "▁Avias" + "a" + "l" + "e" + "s" (5 pieces), whereas DP finds "▁Avia" + "sales" (2 pieces)!
        let pieces: Vec<String> = vec![
            "<blk>", "▁Avias", "▁Avia", "sales", "a", "l", "e", "s",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        let allowed: Vec<u32> = (1..pieces.len() as u32).collect();
        let bpe = BpeEncoder::new(&pieces, &allowed);
        assert_eq!(bpe.encode_word("Aviasales"), Some(vec![2, 3]));
    }
}
