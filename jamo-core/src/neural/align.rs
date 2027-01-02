//! モデルの出力を、辞書を使って読みに位置合わせする
//!
//! モデルは読み全体の変換結果を 1 本の文字列で返す。
//! IME は文節ごとに候補を出すので、出力のどこからどこまでが読みのどこに当たるかが要る。
//! 読みと出力を同時に端まで読む道のうち、辞書の語と、かなのままの文字とで説明できない部分 (辞書に無い語をモデルが書いた所) が最も少ないものを探す。
//! 説明できない部分は、それぞれ 1 語として扱う。
//!
//! そういう道が複数あるときは、その上の語だけのラティスを変換と同じコストで解いて 1 本に決める。
//! 文節の分け方も変換と同じ (自立語で始まり、付属語が付く)。
//!
//! 出力の数字の並びと英字の並びの途中では切らない (「45」の 4 と 5 に、別々の読みは無い)。

use std::collections::HashSet;

use crate::dict::{Dictionary, POS_CONTENT};
use crate::lattice::{Lattice, Node};
use crate::viterbi::{ConnectionCost, clause_boundaries, decode_nbest};

/// 辞書の語で説明できない部分を 1 語にしたときの、読み 1 文字あたりのコスト (1 文字の未知語と同じ)
const UNEXPLAINED_COST: i64 = 30_000;

/// 説明できない部分 1 つの重さ。
/// 読みと出力の文字数に足す。
/// 1 文字だけ偶然合った所で、説明できない部分を 2 つに割らないため
const GAP_OPEN: u32 = 2;

/// かなのまま 1 語として扱う文字数の上限
const MAX_KANA_WORD: usize = 16;

/// 1 語の出力 1 文字が受け持てる読みの文字数の上限。
/// これを超える語があれば、モデルが読みの一部を書き落としたとみなす
const MAX_READING_PER_CHAR: usize = 8;

/// 届かない組の重さ
const UNREACHED: u32 = u32::MAX / 2;

/// モデルの出力と、その読みへの位置合わせ
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Aligned {
    text: String,
    /// 語の切れ目。
    /// (読みのバイト位置、出力のバイト位置) を前から順に。
    /// 先頭は (0, 0)、末尾は読みと出力の長さ
    cuts: Vec<(usize, usize)>,
    /// 文節の終わりの、読みのバイト位置
    boundaries: Vec<usize>,
}

impl Aligned {
    /// モデルの出力
    pub fn text(&self) -> &str {
        &self.text
    }

    /// 文節の終わりの、読みのバイト位置 (最後は読みの長さ)
    pub fn boundaries(&self) -> &[usize] {
        &self.boundaries
    }

    /// 読みの `start..end` に当たる出力。両端が語の切れ目でないときは None
    pub fn surface(&self, start: usize, end: usize) -> Option<&str> {
        let at = |reading: usize| {
            self.cuts
                .binary_search_by_key(&reading, |&(r, _)| r)
                .ok()
                .map(|i| self.cuts[i].1)
        };
        (start < end).then_some(())?;
        Some(&self.text[at(start)?..at(end)?])
    }

    /// 読みの先頭 `offset` バイトを取り除いたあとの位置合わせ。
    /// `offset` が語の切れ目でないときは None
    pub fn after(&self, offset: usize) -> Option<Aligned> {
        let first = self.cuts.binary_search_by_key(&offset, |&(r, _)| r).ok()?;
        let (_, text_offset) = self.cuts[first];
        let cuts: Vec<(usize, usize)> = self.cuts[first..]
            .iter()
            .map(|&(r, t)| (r - offset, t - text_offset))
            .collect();
        (cuts.len() > 1).then_some(())?;
        Some(Aligned {
            text: self.text[text_offset..].to_string(),
            cuts,
            boundaries: self
                .boundaries
                .iter()
                .filter(|&&b| b > offset)
                .map(|&b| b - offset)
                .collect(),
        })
    }

    /// 全体を 1 語 1 文節にした位置合わせ
    fn whole(kana: &str, text: &str) -> Aligned {
        Aligned {
            text: text.to_string(),
            cuts: vec![(0, 0), (kana.len(), text.len())],
            boundaries: vec![kana.len()],
        }
    }
}

/// 途中で切らない並びの種類 (数字、英字)
fn run_kind(c: char) -> Option<u8> {
    match c {
        '0'..='9' | '０'..='９' => Some(0),
        'a'..='z' | 'A'..='Z' | 'ａ'..='ｚ' | 'Ａ'..='Ｚ' => Some(1),
        _ => None,
    }
}

/// カタカナをひらがなにそろえる (読みはひらがな、モデルはカタカナで書くことがある)
fn fold(c: char) -> char {
    match c {
        'ァ'..='ヶ' => char::from_u32(c as u32 - 0x60).unwrap_or(c),
        _ => c,
    }
}

/// 読みの a 文字目と出力の b 文字目の組 (どちらもそこまで読み終えた、という位置)
type State = (usize, usize);

/// 文字の位置とバイト位置の対応
struct Chars {
    chars: Vec<char>,
    /// 文字の位置 → バイト位置 (最後は全体の長さ)
    byte: Vec<usize>,
    /// バイト位置 → 文字の位置 (文字の境目だけ)
    index: Vec<usize>,
}

impl Chars {
    fn new(s: &str) -> Self {
        let chars: Vec<char> = s.chars().collect();
        let mut byte: Vec<usize> = s.char_indices().map(|(at, _)| at).collect();
        byte.push(s.len());
        let mut index = vec![usize::MAX; s.len() + 1];
        for (k, &at) in byte.iter().enumerate() {
            index[at] = k;
        }
        Chars { chars, byte, index }
    }

    fn len(&self) -> usize {
        self.chars.len()
    }
}

/// 読みと出力を同時に読み進む道の上の探索。
///
/// 進み方は 3 つ。
/// 辞書の語 (読みと出力をその語のぶん進む)、同じかなの 1 文字、説明できない部分 (読みを 1 文字以上、出力を 1 文字以上、まとめて進む)。
/// 前の 2 つに重さは無く、説明できない部分の重さは `GAP_OPEN` と進んだ文字数の和。
struct Walk<'a> {
    text: &'a str,
    words: &'a [Node],
    kana: Chars,
    out: Chars,
    /// 読みの各文字の位置から始まる語 (表層の順)
    starts: Vec<Vec<usize>>,
    /// 出力の各文字の位置が、数字の並びや英字の並びの途中か (そこでは切らない)
    inside: Vec<bool>,
}

/// 各組までの最も軽い道の重さ
struct Weights {
    /// 語の切れ目にいるとき
    cut: Vec<u32>,
    /// 説明できない部分の途中で、読みだけを進めたとき
    reading: Vec<u32>,
    /// 説明できない部分の途中で、出力も進めたとき
    output: Vec<u32>,
}

impl<'a> Walk<'a> {
    fn new(kana: &str, text: &'a str, words: &'a [Node]) -> Self {
        let kana = Chars::new(kana);
        let mut starts = vec![Vec::new(); kana.len() + 1];
        for (k, w) in words.iter().enumerate() {
            starts[kana.index[w.start]].push(k);
        }
        for at in &mut starts {
            at.sort_by(|&x, &y| words[x].surface.cmp(&words[y].surface));
        }
        let out = Chars::new(text);
        let mut inside = vec![false; out.len() + 1];
        for b in 1..out.len() {
            let kind = run_kind(out.chars[b]);
            inside[b] = kind.is_some() && kind == run_kind(out.chars[b - 1]);
        }
        Walk {
            text,
            words,
            kana,
            out,
            starts,
            inside,
        }
    }

    fn goal(&self) -> State {
        (self.kana.len(), self.out.len())
    }

    fn cell(&self, (a, b): State) -> usize {
        a * (self.out.len() + 1) + b
    }

    /// `(a, b)` から重さなしで 1 歩で行ける先。辞書の語 (その添字つき) と、同じ文字 (切れる所まで)
    fn step(&self, (a, b): State, mut visit: impl FnMut(State, Option<usize>)) {
        let Some(&c) = self.out.chars.get(b) else {
            return;
        };
        let rest = &self.text[self.out.byte[b]..];
        let at = &self.starts[a];
        // 表層の順に並んでいるので、出力の次の文字で始まる語はひとかたまり
        let first = at.partition_point(|&k| {
            self.words[k]
                .surface
                .chars()
                .next()
                .is_none_or(|head| head < c)
        });
        for &k in &at[first..] {
            let w = &self.words[k];
            if !w.surface.starts_with(c) {
                break;
            }
            if rest.starts_with(w.surface.as_str()) {
                let end = self.out.index[self.out.byte[b] + w.surface.len()];
                if !self.inside[end] {
                    visit((self.kana.index[w.end], end), Some(k));
                }
            }
        }
        let same = self.same((a, b));
        if let Some(n) = (1..=same).find(|&n| !self.inside[b + n]) {
            visit((a + n, b + n), None);
        }
    }

    /// `(a, b)` から、読みと出力に同じ文字 (かなは種類を問わない) が続く文字数
    fn same(&self, (a, b): State) -> usize {
        let pairs = self.kana.chars[a..].iter().zip(&self.out.chars[b..]);
        pairs.take_while(|&(&k, &c)| fold(k) == fold(c)).count()
    }

    /// 始めから各組までの最も軽い道の重さ
    fn weights(&self) -> Weights {
        let (rows, cols) = (self.kana.len() + 1, self.out.len() + 1);
        let mut w = Weights {
            cut: vec![UNREACHED; rows * cols],
            reading: vec![UNREACHED; rows * cols],
            output: vec![UNREACHED; rows * cols],
        };
        w.cut[0] = 0;
        for a in 0..rows {
            for b in 0..cols {
                let s = self.cell((a, b));
                if a > 0 {
                    let from = self.cell((a - 1, b));
                    w.reading[s] = (w.cut[from] + GAP_OPEN + 1).min(w.reading[from] + 1);
                }
                if b > 0 {
                    let from = self.cell((a, b - 1));
                    w.output[s] = w.reading[from].min(w.output[from]) + 1;
                }
                if !self.inside[b] {
                    w.cut[s] = w.cut[s].min(w.output[s]);
                }
                let here = w.cut[s];
                if here < UNREACHED {
                    self.step((a, b), |to, _| {
                        let to = self.cell(to);
                        w.cut[to] = w.cut[to].min(here);
                    });
                }
            }
        }
        w
    }

    /// 最も軽い道のどれかが通る語の切れ目の印。`w` は `weights` の結果
    fn on_best(&self, w: &Weights) -> Vec<bool> {
        let (rows, cols) = (self.kana.len() + 1, self.out.len() + 1);
        let mut cut = vec![false; rows * cols];
        let mut reading = vec![false; rows * cols];
        let mut output = vec![false; rows * cols];
        cut[self.cell(self.goal())] = true;
        // 終わりから戻りながら、その先が最も軽い道に乗っている組に印を付ける
        for a in (0..rows).rev() {
            for b in (0..cols).rev() {
                let s = self.cell((a, b));
                let down = (a + 1 < rows).then(|| self.cell((a + 1, b)));
                let right = (b + 1 < cols).then(|| self.cell((a, b + 1)));
                if w.cut[s] < UNREACHED && !cut[s] {
                    let mut on =
                        down.is_some_and(|t| reading[t] && w.reading[t] == w.cut[s] + GAP_OPEN + 1);
                    self.step((a, b), |to, _| {
                        let to = self.cell(to);
                        on |= cut[to] && w.cut[to] == w.cut[s];
                    });
                    cut[s] = on;
                }
                let next = right.is_some_and(|t| output[t] && w.output[t] == w.output[s] + 1);
                output[s] =
                    w.output[s] < UNREACHED && (next || (cut[s] && w.cut[s] == w.output[s]));
                reading[s] = w.reading[s] < UNREACHED
                    && (down.is_some_and(|t| reading[t] && w.reading[t] == w.reading[s] + 1)
                        || right.is_some_and(|t| output[t] && w.output[t] == w.reading[s] + 1));
            }
        }
        cut
    }
}

/// モデルの出力 `text` を読み `kana` に位置合わせする。
///
/// どちらかが空のときと、出力が読みの一部を書き落としているとみなせるときは None
pub fn align(
    kana: &str,
    text: &str,
    dict: &dyn Dictionary,
    conn: &dyn ConnectionCost,
) -> Option<Aligned> {
    if kana.is_empty() || text.is_empty() {
        return None;
    }
    let words = Lattice::words(kana, dict);
    let walk = Walk::new(kana, text, &words);
    let weights = walk.weights();
    let on_best = walk.on_best(&weights);
    let weight = |s: State| weights.cut[walk.cell(s)];
    let best: Vec<State> = (0..=walk.kana.len())
        .flat_map(|a| (0..=walk.out.len()).map(move |b| (a, b)))
        .filter(|&s| on_best[walk.cell(s)])
        .collect();

    // 辞書に無い語。
    // コストは読みの長さに比例させる (長さによらないと、辞書の語をつないだ道より、全体を 1 語にした道が安くなる)。
    // 2 文字以上は 1 だけ安くして、1 文字ずつに割れた道より先に選ばれるようにする
    let unexplained = |from: State, to: State| {
        let chars = (to.0 - from.0) as i64;
        Node::word(
            walk.kana.byte[from.0],
            walk.kana.byte[to.0],
            text[walk.out.byte[from.1]..walk.out.byte[to.1]].to_string(),
            0,
            0,
            UNEXPLAINED_COST * chars - (chars - 1).min(1),
            POS_CONTENT,
        )
    };
    // 最も軽い道の上にある語だけを集める
    let mut used = HashSet::new();
    let mut nodes = Vec::new();
    for &s in &best {
        walk.step(s, |to, word| {
            if let Some(k) = word
                && on_best[walk.cell(to)]
                && weight(to) == weight(s)
                && used.insert(k)
            {
                let w = &words[k];
                nodes.push(Node::word(
                    w.start,
                    w.end,
                    w.surface.clone(),
                    w.left_id,
                    w.right_id,
                    w.word_cost,
                    w.pos_type,
                ));
            }
        });
        // かなのままの語
        for len in 1..=walk.same(s).min(MAX_KANA_WORD) {
            let to = (s.0 + len, s.1 + len);
            if on_best[walk.cell(to)] {
                nodes.push(unexplained(s, to));
            }
        }
        // 説明できない部分
        for &to in &best {
            if to.0 > s.0
                && to.1 > s.1
                && weight(s) + GAP_OPEN + (to.0 - s.0 + to.1 - s.1) as u32 == weight(to)
            {
                nodes.push(unexplained(s, to));
            }
        }
    }

    let mut lattice = Lattice::from_words(kana.len(), nodes, dict);
    let result = decode_nbest(&mut lattice, kana, conn, 1);
    let mut cuts = vec![(0, 0)];
    let mut spelled = String::with_capacity(text.len());
    for segment in &result.segments {
        let (reading, surface) = (
            segment.yomi.chars().count(),
            segment.surface.chars().count(),
        );
        if reading > MAX_READING_PER_CHAR * surface {
            return None;
        }
        spelled.push_str(&segment.surface);
        let (r, _) = cuts[cuts.len() - 1];
        cuts.push((r + segment.yomi.len(), spelled.len()));
    }
    // 同じ読みの位置に出力の位置が 2 通りあると、語をつないだ結果が出力と違うことがある
    if spelled != text || cuts[cuts.len() - 1] != (kana.len(), text.len()) {
        return Some(Aligned::whole(kana, text));
    }
    Some(Aligned {
        text: spelled,
        cuts,
        boundaries: clause_boundaries(&result.clauses),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dict::{HashMapDict, POS_FUNCTION};
    use crate::viterbi::SimpleConnectionCost;

    fn dict() -> HashMapDict {
        let mut dict = HashMapDict::new();
        dict.add("きょう", "今日", 0, 0, -3000, POS_CONTENT);
        dict.add("きょう", "京", 0, 0, -2000, POS_CONTENT);
        dict.add("は", "は", 1, 1, -3000, POS_FUNCTION);
        dict.add("いい", "いい", 2, 2, -3000, POS_CONTENT);
        dict.add("いい", "良い", 2, 2, -2500, POS_CONTENT);
        dict.add("てんき", "天気", 0, 0, -5000, POS_CONTENT);
        dict.add("てん", "天", 0, 0, -2000, POS_CONTENT);
        dict.add("き", "気", 0, 0, -2000, POS_CONTENT);
        dict.add("です", "です", 4, 4, -3000, POS_FUNCTION);
        dict.add("ね", "ね", 1, 1, -2500, POS_FUNCTION);
        dict
    }

    fn aligned(kana: &str, text: &str) -> Aligned {
        align(kana, text, &dict(), &SimpleConnectionCost).unwrap()
    }

    /// 文節ごとの (読み、出力)
    fn clauses<'a>(a: &'a Aligned, kana: &'a str) -> Vec<(&'a str, &'a str)> {
        let mut start = 0;
        a.boundaries()
            .iter()
            .map(|&end| {
                let pair = (&kana[start..end], a.surface(start, end).unwrap());
                start = end;
                pair
            })
            .collect()
    }

    #[test]
    fn test_output_made_of_dictionary_words_follows_their_clauses() {
        let kana = "きょうはいいてんきですね";
        let a = aligned(kana, "今日はいい天気ですね");
        assert_eq!(
            clauses(&a, kana),
            [
                ("きょうは", "今日は"),
                ("いい", "いい"),
                ("てんきですね", "天気ですね")
            ]
        );
        assert_eq!(a.text(), "今日はいい天気ですね");
    }

    #[test]
    fn test_surface_needs_word_cuts_at_both_ends() {
        let a = aligned("きょうはいいてんきですね", "今日はいい天気ですね");
        assert_eq!(a.surface(0, 9), Some("今日"));
        assert_eq!(a.surface(9, 12), Some("は"));
        assert_eq!(a.surface(3, 12), None);
        assert_eq!(a.surface(0, 15), None);
        assert_eq!(a.surface(12, 12), None);
    }

    #[test]
    fn test_output_may_use_another_word_than_the_best_one() {
        let kana = "きょうはいいてんき";
        let a = aligned(kana, "京は良い天気");
        assert_eq!(
            clauses(&a, kana),
            [("きょうは", "京は"), ("いい", "良い"), ("てんき", "天気")]
        );
    }

    #[test]
    fn test_kana_left_as_kana_is_one_word() {
        let kana = "きょうはぱんですね";
        let a = aligned(kana, "今日はパンですね");
        assert_eq!(
            clauses(&a, kana),
            [("きょうは", "今日は"), ("ぱんですね", "パンですね")]
        );
        assert_eq!(a.surface(12, 18), Some("パン"));
    }

    #[test]
    fn test_output_equal_to_the_reading_still_follows_the_dictionary_words() {
        // 実際の辞書と同じく、語のコストが正のとき
        let mut dict = HashMapDict::new();
        dict.add("わあ", "わあ", 0, 0, 12000, POS_CONTENT);
        dict.add("いい", "いい", 2, 2, 12000, POS_CONTENT);
        dict.add("の", "の", 1, 1, 9000, POS_FUNCTION);
        let kana = "わあいいの";
        let a = align(kana, "わあいいの", &dict, &SimpleConnectionCost).unwrap();
        assert_eq!(clauses(&a, kana), [("わあ", "わあ"), ("いいの", "いいの")]);
    }

    #[test]
    fn test_word_missing_from_the_dictionary_becomes_one_word() {
        let kana = "きょうはいいてんきですね";
        let a = aligned(kana, "今日は良い転機ですね");
        assert_eq!(
            clauses(&a, kana),
            [
                ("きょうは", "今日は"),
                ("いい", "良い"),
                ("てんきですね", "転機ですね")
            ]
        );
        assert_eq!(a.surface(18, 27), Some("転機"));
    }

    #[test]
    fn test_each_unexplained_part_is_its_own_word() {
        // 数字のように辞書に無い書き方が 2 か所あっても、あいだの語は辞書の語のまま
        let mut dict = dict();
        dict.add("じ", "時", 5, 5, -3000, POS_FUNCTION);
        dict.add("に", "に", 1, 1, -3000, POS_FUNCTION);
        dict.add("から", "から", 1, 1, -3000, POS_FUNCTION);
        dict.add("あく", "開く", 6, 6, -3000, POS_CONTENT);
        let kana = "じゅうじにあくきょうはしちじから";
        let a = align(
            kana,
            "10時に開く今日は7時から",
            &dict,
            &SimpleConnectionCost,
        )
        .unwrap();
        assert_eq!(
            clauses(&a, kana),
            [
                ("じゅうじに", "10時に"),
                ("あく", "開く"),
                ("きょうは", "今日は"),
                ("しちじから", "7時から")
            ]
        );
        assert_eq!(a.surface(0, 9), Some("10"));
        assert_eq!(a.surface(33, 39), Some("7"));
    }

    #[test]
    fn test_digits_and_letters_are_not_cut_apart() {
        // 「よん」に 4 が当たっても、45 の途中では切らない
        let mut dict = dict();
        dict.add("よん", "4", 7, 7, -3000, POS_CONTENT);
        dict.add("ご", "5", 7, 7, -3000, POS_CONTENT);
        dict.add("えぬ", "N", 8, 8, -3000, POS_CONTENT);
        let kana = "よんじゅうごきろはきょう";
        let a = align(kana, "45kmは今日", &dict, &SimpleConnectionCost).unwrap();
        assert_eq!(
            clauses(&a, kana),
            [("よんじゅうごきろは", "45kmは"), ("きょう", "今日")]
        );
        // 続けて説明できない「45」と「km」は 1 語
        assert_eq!(a.surface(0, 24), Some("45km"));

        let kana = "えぬえいちけーはきょう";
        let a = align(kana, "NHKは今日", &dict, &SimpleConnectionCost).unwrap();
        assert_eq!(
            clauses(&a, kana),
            [("えぬえいちけーは", "NHKは"), ("きょう", "今日")]
        );

        // 読みに数字がそのままあるとき
        let kana = "2026はきょう";
        let a = align(kana, "2026は今日", &dict, &SimpleConnectionCost).unwrap();
        assert_eq!(
            clauses(&a, kana),
            [("2026は", "2026は"), ("きょう", "今日")]
        );
    }

    #[test]
    fn test_output_that_drops_part_of_the_reading_has_no_alignment() {
        let dict = dict();
        // 「いいてんきですね」の 8 文字に「ね」の 1 文字: 上限ちょうどは通す
        let a = align(
            "きょうはいいてんきですね",
            "今日はQ",
            &dict,
            &SimpleConnectionCost,
        );
        assert_eq!(a.unwrap().surface(12, 36), Some("Q"));
        // 9 文字に 1 文字
        let a = align(
            "きょうはいいてんきですねね",
            "今日はQ",
            &dict,
            &SimpleConnectionCost,
        );
        assert_eq!(a, None);
    }

    #[test]
    fn test_one_matching_character_does_not_split_an_unexplained_part() {
        // 「は」が 1 文字合うだけでは、その前後を別々の語にしない
        let kana = "きょうはてんき";
        let a = aligned(kana, "QはZ天気");
        assert_eq!(a.surface(0, 12), Some("QはZ"));
        assert_eq!(a.surface(12, 21), Some("天気"));
    }

    #[test]
    fn test_output_with_nothing_in_common_is_one_clause() {
        let kana = "きょう";
        let a = aligned(kana, "QQ");
        assert_eq!(clauses(&a, kana), [("きょう", "QQ")]);
    }

    #[test]
    fn test_empty_reading_or_output_has_no_alignment() {
        let dict = dict();
        assert_eq!(align("", "今日", &dict, &SimpleConnectionCost), None);
        assert_eq!(align("きょう", "", &dict, &SimpleConnectionCost), None);
    }

    #[test]
    fn test_after_drops_the_committed_clauses() {
        let a = aligned("きょうはいいてんきですね", "今日はいい天気ですね");
        let rest = a.after(12).unwrap();
        assert_eq!(rest.text(), "いい天気ですね");
        assert_eq!(rest.boundaries(), [6, 24]);
        assert_eq!(rest.surface(0, 6), Some("いい"));
        assert_eq!(rest.surface(6, 24), Some("天気ですね"));
        assert_eq!(a.after(3), None);
        assert_eq!(a.after(36), None);
    }
}
