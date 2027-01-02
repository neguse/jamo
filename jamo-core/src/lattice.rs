use crate::dict::{Dictionary, POS_CONTENT};

const UNKNOWN_WORD_COST: i64 = 30_000;
/// 辞書に数詞がないときの数字列ノードのコスト (1文字未知語の連鎖より十分良い)
const NUMBER_FALLBACK_COST: i64 = 5_000;

/// 数字列・英字列ノードの (left_id, right_id, word_cost)。
/// 辞書の数詞エントリ ("1" か「一」) から品詞 ID とコストを借りる
fn token_template(dict: &dyn Dictionary) -> (u16, u16, i64) {
    for (yomi, surface) in [("1", "1"), ("いち", "一")] {
        let found = dict
            .common_prefix_search(yomi)
            .into_iter()
            .filter(|(len, _)| *len == yomi.len())
            .flat_map(|(_, entries)| entries)
            .filter(|e| e.surface == surface)
            .min_by_key(|e| e.cost);
        if let Some(e) = found {
            return (e.left_id, e.right_id, e.cost as i64);
        }
    }
    (0, 0, NUMBER_FALLBACK_COST)
}

/// ラティスノード
#[derive(Debug, Clone)]
pub struct Node {
    /// かな列上の開始バイト位置
    pub start: usize,
    /// かな列上の終了バイト位置
    pub end: usize,
    /// 表層形
    pub surface: String,
    /// 左文脈品詞ID
    pub left_id: u16,
    /// 右文脈品詞ID
    pub right_id: u16,
    /// 単語コスト
    pub word_cost: i64,
    /// 品詞タイプ (POS_CONTENT or POS_FUNCTION)
    pub pos_type: u8,
    /// Viterbi累積コスト (デコード時に設定)
    pub total_cost: i64,
    /// 最適前ノードのインデックス (デコード時に設定)
    pub prev: Option<usize>,
}

/// ラティス: 各バイト位置で終了するノード群を管理
pub struct Lattice {
    /// 全ノード
    pub nodes: Vec<Node>,
    /// ends_at[byte_pos] = そのバイト位置で終了するノードのインデックス一覧
    pub ends_at: Vec<Vec<usize>>,
    /// 入力のバイト長
    pub input_len: usize,
}

impl Node {
    /// 語のノード (Viterbi の累積コストは未設定)
    pub fn word(
        start: usize,
        end: usize,
        surface: String,
        left_id: u16,
        right_id: u16,
        word_cost: i64,
        pos_type: u8,
    ) -> Self {
        Node {
            start,
            end,
            surface,
            left_id,
            right_id,
            word_cost,
            pos_type,
            total_cost: i64::MAX,
            prev: None,
        }
    }

    /// 1 文字の未知語ノード (どの語にも入らない文字で入力を落とさないため)
    pub fn unknown(start: usize, ch: char) -> Self {
        Node::word(
            start,
            start + ch.len_utf8(),
            ch.to_string(),
            0,
            0,
            UNKNOWN_WORD_COST,
            POS_CONTENT,
        )
    }
}

impl Lattice {
    /// 辞書を使ってラティスを構築
    pub fn build(input: &str, dict: &dyn Dictionary) -> Self {
        Self::from_words(input.len(), Self::words(input, dict), dict)
    }

    /// 入力の各位置から始まる語のノード (辞書の語、数字列と英字列、1 文字の未知語)
    pub fn words(input: &str, dict: &dyn Dictionary) -> Vec<Node> {
        let mut nodes = Vec::new();

        // 各文字位置から辞書引き。未知語でも入力を落とさないため、1文字未知語ノードも入れる。
        let char_positions: Vec<(usize, char)> = input.char_indices().collect();
        let token = input
            .bytes()
            .any(|b| b.is_ascii_alphanumeric())
            .then(|| token_template(dict));
        for (i, &(char_start, ch)) in char_positions.iter().enumerate() {
            let remaining = &input[char_start..];

            // 数字列と英字列はそれぞれ 1 トークン (2026 が 2|0|2|6 に、Rust が R|u|s|t に割れないように)
            let in_run: fn(&char) -> bool = if ch.is_ascii_digit() {
                char::is_ascii_digit
            } else {
                char::is_ascii_alphabetic
            };
            if let Some((left_id, right_id, cost)) = token
                && in_run(&ch)
                && !(i > 0 && in_run(&char_positions[i - 1].1))
            {
                let run_len = remaining.chars().take_while(in_run).count();
                nodes.push(Node::word(
                    char_start,
                    char_start + run_len,
                    remaining[..run_len].to_string(),
                    left_id,
                    right_id,
                    cost,
                    POS_CONTENT,
                ));
            }
            for (match_len, entries) in dict.common_prefix_search(remaining) {
                for entry in entries {
                    nodes.push(Node::word(
                        char_start,
                        char_start + match_len,
                        entry.surface,
                        entry.left_id,
                        entry.right_id,
                        entry.cost as i64,
                        entry.pos_type,
                    ));
                }
            }
            nodes.push(Node::unknown(char_start, ch));
        }
        nodes
    }

    /// 語のノード (開始・終了は入力上のバイト位置) から、BOS と EOS を足したラティスを作る。
    /// 入力の先頭で始まる語と末尾で終わる語には、文節境界ペナルティを足す
    pub fn from_words(input_len: usize, words: Vec<Node>, dict: &dyn Dictionary) -> Self {
        let mut nodes = Vec::with_capacity(words.len() + 2);
        let mut ends_at = vec![Vec::new(); input_len + 1];

        // BOS (文頭) ノード: 位置0で終了する特殊ノード
        let mut bos = Node::word(0, 0, String::new(), 0, 0, 0, 0);
        bos.total_cost = 0;
        nodes.push(bos);
        ends_at[0].push(0);

        for mut node in words {
            // 文節境界ペナルティ: 先頭で始まるノードに PREFIX、末尾で終わるノードに SUFFIX
            // (mozc の boundary.def。「いく」単独で非自立動詞が勝つ等を抑える)
            if node.start == 0 {
                node.word_cost += dict.prefix_penalty(node.left_id) as i64;
            }
            if node.end == input_len {
                node.word_cost += dict.suffix_penalty(node.right_id) as i64;
            }
            ends_at[node.end].push(nodes.len());
            nodes.push(node);
        }

        // EOS (文末) ノード: 入力末尾で開始・終了する特殊ノード
        ends_at[input_len].push(nodes.len());
        nodes.push(Node::word(input_len, input_len, String::new(), 0, 0, 0, 0));

        Lattice {
            nodes,
            ends_at,
            input_len,
        }
    }

    /// BOS ノードのインデックス (常に 0)
    pub fn bos_index(&self) -> usize {
        0
    }

    /// EOS ノードのインデックス (常に最後)
    pub fn eos_index(&self) -> usize {
        self.nodes.len() - 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dict::HashMapDict;

    #[test]
    fn test_lattice_build_kyou() {
        let dict = HashMapDict::test_dict();
        let lattice = Lattice::build("きょう", &dict);

        // BOS + "き"(木) + "き"(気) + "きょう"(今日) + "きょう"(京) + EOS = 6 ノード
        assert!(
            lattice.nodes.len() >= 4,
            "少なくとも BOS + 辞書エントリ + EOS が必要: got {}",
            lattice.nodes.len()
        );

        // BOS は位置0で終了
        assert!(!lattice.ends_at[0].is_empty());

        // "きょう" は9バイトなので位置9で終了するノードがあるはず
        let at_9: Vec<&str> = lattice.ends_at[9]
            .iter()
            .map(|&i| lattice.nodes[i].surface.as_str())
            .collect();
        assert!(
            at_9.contains(&"今日"),
            "位置9に「今日」があるはず: {:?}",
            at_9
        );
        assert!(at_9.contains(&"京"), "位置9に「京」があるはず: {:?}", at_9);
    }

    #[test]
    fn test_lattice_build_kyouha() {
        let dict = HashMapDict::test_dict();
        let lattice = Lattice::build("きょうは", &dict);

        // "は" は位置9-12 (3bytes)
        let at_12: Vec<&str> = lattice.ends_at[12]
            .iter()
            .map(|&i| lattice.nodes[i].surface.as_str())
            .collect();
        assert!(
            at_12.contains(&"は"),
            "位置12に「は」があるはず: {:?}",
            at_12
        );
    }

    #[test]
    fn test_lattice_has_bos_eos() {
        let dict = HashMapDict::test_dict();
        let lattice = Lattice::build("きょう", &dict);

        let bos = &lattice.nodes[lattice.bos_index()];
        assert_eq!(bos.start, 0);
        assert_eq!(bos.end, 0);

        let eos = &lattice.nodes[lattice.eos_index()];
        assert_eq!(eos.start, 9); // "きょう" = 9 bytes
        assert_eq!(eos.end, 9);
    }

    #[test]
    fn test_lattice_ascii_alpha_run_is_one_node() {
        let dict = HashMapDict::test_dict();
        let lattice = Lattice::build("きょうRust2026", &dict);
        let word = |start: usize, end: usize| {
            lattice
                .nodes
                .iter()
                .find(|n| n.start == start && n.end == end)
                .map(|n| n.surface.as_str())
        };
        assert_eq!(word(9, 13), Some("Rust"));
        assert_eq!(word(13, 17), Some("2026"));
        // 英字列と数字列は別のトークン。列の途中からは始めない
        assert_eq!(word(9, 17), None);
        assert_eq!(word(10, 13), None);
    }

    #[test]
    fn test_lattice_adds_unknown_nodes() {
        let dict = HashMapDict::test_dict();
        let lattice = Lattice::build("ぴゃ", &dict);

        let at_3: Vec<&str> = lattice.ends_at[3]
            .iter()
            .map(|&i| lattice.nodes[i].surface.as_str())
            .collect();
        let at_6: Vec<&str> = lattice.ends_at[6]
            .iter()
            .map(|&i| lattice.nodes[i].surface.as_str())
            .collect();
        assert!(at_3.contains(&"ぴ"));
        assert!(at_6.contains(&"ゃ"));
    }
}
