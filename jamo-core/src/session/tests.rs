use super::*;
use crate::dict::HashMapDict;
use crate::viterbi::SimpleConnectionCost;

fn feed_str(s: &mut Session, text: &str) {
    for ch in text.chars() {
        s.feed(ch).unwrap();
    }
}

fn converting_session(input: &str) -> (Session, HashMapDict) {
    let dict = HashMapDict::test_dict();
    let mut s = Session::new();
    feed_str(&mut s, input);
    s.convert(&dict, &SimpleConnectionCost, 5, None, None)
        .unwrap();
    (s, dict)
}

#[test]
fn test_new_session_is_empty_input() {
    let s = Session::new();
    assert_eq!(s.state(), SessionState::Input);
    assert_eq!(s.preedit(), "");
    assert!(s.clauses().is_empty());
}

#[test]
fn test_feed_romaji_builds_kana() {
    let mut s = Session::new();
    s.feed('k').unwrap();
    assert_eq!(s.preedit(), "k"); // 未確定ローマ字も preedit に出る
    s.feed('y').unwrap();
    s.feed('o').unwrap();
    assert_eq!(s.preedit(), "きょ");
    s.feed('u').unwrap();
    assert_eq!(s.preedit(), "きょう");
}

#[test]
fn test_feed_hiragana_passthrough() {
    let mut s = Session::new();
    s.feed('き').unwrap();
    s.feed('ょ').unwrap();
    assert_eq!(s.preedit(), "きょ");
}

#[test]
fn test_backspace_pending_then_kana() {
    let mut s = Session::new();
    feed_str(&mut s, "kak");
    assert_eq!(s.preedit(), "かk");
    assert_eq!(s.backspace(), Ok(true)); // pending "k" を消す
    assert_eq!(s.preedit(), "か");
    assert_eq!(s.backspace(), Ok(true)); // かなを消す
    assert_eq!(s.preedit(), "");
    assert_eq!(s.backspace(), Ok(false)); // もう何もない
}

#[test]
fn test_backspace_resumes_settled_romaji() {
    let mut s = Session::new();
    feed_str(&mut s, "gk");
    assert_eq!(s.backspace(), Ok(true));
    assert_eq!(s.preedit(), "g");
    s.feed('a').unwrap();
    assert_eq!(s.preedit(), "が");

    let mut s = Session::new();
    feed_str(&mut s, "kagka");
    assert_eq!(s.backspace(), Ok(true)); // か を消すと g が綴りに戻る
    assert_eq!(s.preedit(), "かg");
    s.feed('a').unwrap();
    assert_eq!(s.preedit(), "かが");
}

#[test]
fn test_backspace_resumes_longest_spelling() {
    let mut s = Session::new();
    feed_str(&mut s, "sht");
    assert_eq!(s.backspace(), Ok(true));
    assert_eq!(s.preedit(), "sh");
    s.feed('a').unwrap();
    assert_eq!(s.preedit(), "しゃ");
}

#[test]
fn test_backspace_can_delete_resumed_romaji() {
    let mut s = Session::new();
    feed_str(&mut s, "gka");
    assert_eq!(s.backspace(), Ok(true));
    assert_eq!(s.backspace(), Ok(true));
    assert_eq!(s.preedit(), "");
    assert_eq!(s.backspace(), Ok(false));
    s.feed('a').unwrap();
    assert_eq!(s.preedit(), "あ");
}

#[test]
fn test_backspace_resumes_romaji_at_cursor() {
    let mut s = Session::new();
    feed_str(&mut s, "gkau");
    s.move_cursor(-1).unwrap(); // gか|う
    assert_eq!(s.backspace(), Ok(true));
    assert_eq!(s.preedit(), "gう");
    assert_eq!(s.cursor(), 1);
    s.feed('a').unwrap();
    assert_eq!(s.preedit(), "がう");
}

#[test]
fn test_backspace_keeps_alpha_mode_text_literal() {
    let mut s = Session::new();
    feed_str(&mut s, "Rust");
    assert_eq!(s.backspace(), Ok(true));
    s.feed('a').unwrap();
    assert_eq!(s.preedit(), "Rusa");
}

#[test]
fn test_convert_moves_to_converting() {
    let (s, _dict) = converting_session("kyouha");
    assert_eq!(s.state(), SessionState::Converting);
    assert_eq!(s.clauses().len(), 1);
    assert_eq!(s.clauses()[0].yomi, "きょうは");
    assert_eq!(s.preedit(), "今日は");
    assert_eq!(s.focus(), 0);
}

#[test]
fn test_convert_flushes_pending_n() {
    let dict = HashMapDict::test_dict();
    let mut s = Session::new();
    feed_str(&mut s, "kyoun"); // "n" が pending に残る
    s.convert(&dict, &SimpleConnectionCost, 5, None, None)
        .unwrap();
    let all_yomi: String = s.clauses().iter().map(|c| c.yomi.as_str()).collect();
    assert_eq!(all_yomi, "きょうん"); // flush で「ん」が確定してから変換される
}

#[test]
fn test_convert_empty_is_error() {
    let dict = HashMapDict::test_dict();
    let mut s = Session::new();
    assert_eq!(
        s.convert(&dict, &SimpleConnectionCost, 5, None, None),
        Err(SessionError::EmptyInput)
    );
}

#[test]
fn test_feed_while_converting_is_error() {
    let (mut s, _dict) = converting_session("kyouha");
    assert_eq!(s.feed('a'), Err(SessionError::InvalidState));
}

#[test]
fn test_select_candidate_changes_preedit() {
    let (mut s, _dict) = converting_session("kyouha");
    let candidates = s.clauses()[0].candidates.clone();
    let kyou_ha = candidates.iter().position(|c| c == "京は").unwrap();
    s.select(0, kyou_ha).unwrap();
    assert_eq!(s.preedit(), "京は");
    assert_eq!(s.clauses()[0].selected, kyou_ha);
    assert_eq!(s.select(0, 999), Err(SessionError::InvalidIndex));
}

#[test]
fn test_focus_and_range() {
    // きょうはてんき → [今日は][天][木]
    let (mut s, _dict) = converting_session("kyouhatenki");
    assert_eq!(s.clauses().len(), 3);
    assert_eq!(s.focused_range(), (0, 3)); // 今日は
    s.set_focus(1).unwrap();
    assert_eq!(s.focused_range(), (3, 1)); // 天
    assert_eq!(s.set_focus(99), Err(SessionError::InvalidIndex));
}

#[test]
fn test_resize_extends_focused_clause() {
    // [今日は][天][木] の文節0を1文字伸ばす → 読み「きょうはて」
    let (mut s, dict) = converting_session("kyouhatenki");
    s.resize(1, &dict, &SimpleConnectionCost, 5, None).unwrap();
    assert_eq!(s.clauses()[0].yomi, "きょうはて");
    assert_eq!(s.focus(), 0);
    // 全文節の読みを連結すると元のかなに戻る
    let all: String = s.clauses().iter().map(|c| c.yomi.as_str()).collect();
    assert_eq!(all, "きょうはてんき");
}

#[test]
fn test_resize_rejects_last_clause_extend() {
    let (mut s, dict) = converting_session("kyouha");
    // 1文節のみ → 最後の文節は伸縮不可
    assert_eq!(
        s.resize(1, &dict, &SimpleConnectionCost, 5, None),
        Err(SessionError::InvalidResize)
    );
}

#[test]
fn test_resize_shrink_last_clause_adds_clause() {
    let (mut s, dict) = converting_session("kyouha");
    s.resize(-1, &dict, &SimpleConnectionCost, 5, None).unwrap();
    let yomis: Vec<&str> = s.clauses().iter().map(|c| c.yomi.as_str()).collect();
    assert_eq!(yomis, ["きょう", "は"]);
    assert_eq!(s.focus(), 0);
}

#[test]
fn test_revert_returns_to_input_with_kana() {
    let (mut s, _dict) = converting_session("kyouha");
    s.revert().unwrap();
    assert_eq!(s.state(), SessionState::Input);
    assert_eq!(s.preedit(), "きょうは");
}

#[test]
fn test_commit_converting_returns_selection_and_resets() {
    let (mut s, _dict) = converting_session("kyouha");
    assert_eq!(s.commit(None), "今日は");
    assert_eq!(s.state(), SessionState::Input);
    assert_eq!(s.preedit(), "");
}

#[test]
fn test_commit_input_returns_kana_with_flush() {
    let mut s = Session::new();
    feed_str(&mut s, "kyoun"); // pending "n"
    assert_eq!(s.commit(None), "きょうん");
    assert_eq!(s.preedit(), "");
}

#[test]
fn test_convert_applies_learning() {
    let dict = HashMapDict::test_dict();
    let mut store = LearningStore::new(16);
    store.record("", "きょうは", "京は");
    let mut s = Session::new();
    feed_str(&mut s, "kyouha");
    s.convert(&dict, &SimpleConnectionCost, 5, Some(&store), None)
        .unwrap();
    assert_eq!(s.clauses()[0].candidates[0], "京は");
    assert_eq!(s.preedit(), "京は");
}

#[test]
fn test_commit_records_learning_and_next_convert_uses_it() {
    let dict = HashMapDict::test_dict();
    let mut store = LearningStore::new(16);
    let (mut s, _dict) = converting_session("kyouha");
    let idx = s.clauses()[0]
        .candidates
        .iter()
        .position(|c| c == "京は")
        .unwrap();
    s.select(0, idx).unwrap();
    s.commit(Some(&mut store));
    assert_eq!(store.get("", "きょうは"), Some("京は"));

    let mut s2 = Session::new();
    feed_str(&mut s2, "kyouha");
    s2.convert(&dict, &SimpleConnectionCost, 5, Some(&store), None)
        .unwrap();
    assert_eq!(s2.preedit(), "京は");
}

#[test]
fn test_reset_clears_everything() {
    let (mut s, _dict) = converting_session("kyouha");
    s.reset();
    assert_eq!(s.state(), SessionState::Input);
    assert_eq!(s.preedit(), "");
    assert!(s.clauses().is_empty());
}

// ---- T161: preedit カーソル ----

#[test]
fn test_cursor_starts_at_end_and_moves() {
    let mut s = Session::new();
    feed_str(&mut s, "kyou");
    assert_eq!(s.cursor(), 3);
    assert_eq!(s.focused_range(), (3, 0));
    assert!(s.move_cursor(-1).unwrap());
    assert_eq!(s.cursor(), 2);
    assert!(s.move_cursor(-5).unwrap()); // 端に丸める
    assert_eq!(s.cursor(), 0);
    assert!(!s.move_cursor(-1).unwrap()); // 端では動かない
    assert!(s.move_cursor(1).unwrap());
    assert_eq!(s.cursor(), 1);
    s.set_cursor(99).unwrap();
    assert_eq!(s.cursor(), 3);
}

#[test]
fn test_insert_at_cursor() {
    let mut s = Session::new();
    feed_str(&mut s, "kyu"); // きゅ
    s.move_cursor(-1).unwrap(); // き|ゅ
    feed_str(&mut s, "ka");
    assert_eq!(s.preedit(), "きかゅ");
    assert_eq!(s.cursor(), 2);
}

#[test]
fn test_pending_shows_at_cursor() {
    let mut s = Session::new();
    feed_str(&mut s, "ai");
    s.move_cursor(-1).unwrap();
    s.feed('k').unwrap();
    assert_eq!(s.preedit(), "あkい");
    assert_eq!(s.cursor(), 2);
    s.feed('a').unwrap();
    assert_eq!(s.preedit(), "あかい");
}

#[test]
fn test_move_cursor_flushes_pending() {
    let mut s = Session::new();
    feed_str(&mut s, "kan"); // か + pending n
    s.move_cursor(-1).unwrap();
    assert_eq!(s.preedit(), "かん");
    assert_eq!(s.cursor(), 1);
    let mut s = Session::new();
    feed_str(&mut s, "kak"); // か + pending k
    s.move_cursor(-1).unwrap();
    assert_eq!(s.preedit(), "かk"); // 未完成の子音は英字のまま残る
}

#[test]
fn test_backspace_and_delete_at_cursor() {
    let mut s = Session::new();
    feed_str(&mut s, "aiu");
    s.move_cursor(-1).unwrap(); // あい|う
    assert!(s.backspace().unwrap());
    assert_eq!(s.preedit(), "あう");
    assert_eq!(s.cursor(), 1);
    assert!(s.delete_forward().unwrap());
    assert_eq!(s.preedit(), "あ");
    assert!(!s.delete_forward().unwrap()); // 末尾では消すものがない
    s.set_cursor(0).unwrap();
    assert!(!s.backspace().unwrap()); // 先頭では消すものがない
    assert_eq!(s.preedit(), "あ");
}

#[test]
fn test_convert_uses_whole_kana_regardless_of_cursor() {
    let dict = HashMapDict::test_dict();
    let mut s = Session::new();
    feed_str(&mut s, "kyouha");
    s.set_cursor(1).unwrap();
    s.convert(&dict, &SimpleConnectionCost, 5, None, None)
        .unwrap();
    assert_eq!(s.preedit(), "今日は");
    s.revert().unwrap();
    assert_eq!(s.cursor(), 4); // revert 後のカーソルは末尾
}

#[test]
fn test_cursor_ops_rejected_while_converting() {
    let (mut s, _dict) = converting_session("kyouha");
    assert_eq!(s.move_cursor(-1), Err(SessionError::InvalidState));
    assert_eq!(s.delete_forward(), Err(SessionError::InvalidState));
}

// ---- T162: 入力モードと変換 ----

#[test]
fn test_uppercase_starts_alpha_mode() {
    let mut s = Session::new();
    assert!(!s.is_alpha());
    feed_str(&mut s, "Rust");
    assert!(s.is_alpha());
    assert_eq!(s.preedit(), "Rust");
    assert_eq!(s.commit(None), "Rust");
    assert!(!s.is_alpha()); // 確定で解除
}

#[test]
fn test_uppercase_mid_composition_switches_to_alpha() {
    let mut s = Session::new();
    feed_str(&mut s, "kyouhaJamo");
    assert_eq!(s.preedit(), "きょうはJamo");
    assert!(s.is_alpha());
}

#[test]
fn test_uppercase_flushes_pending_consonant() {
    let mut s = Session::new();
    feed_str(&mut s, "kKa");
    assert_eq!(s.preedit(), "kKa"); // 未完成の k は英字のまま
}

#[test]
fn test_set_alpha_explicit() {
    let mut s = Session::new();
    s.set_alpha(true).unwrap();
    feed_str(&mut s, "abc");
    assert_eq!(s.preedit(), "abc");
    s.set_alpha(false).unwrap();
    feed_str(&mut s, "ka");
    assert_eq!(s.preedit(), "abcか");
}

#[test]
fn test_convert_in_alpha_mode_offers_width_and_case() {
    let dict = HashMapDict::test_dict();
    let mut s = Session::new();
    feed_str(&mut s, "Rust");
    s.convert(&dict, &SimpleConnectionCost, 5, None, None)
        .unwrap();
    assert_eq!(s.state(), SessionState::Converting);
    assert_eq!(s.clauses().len(), 1);
    let c = &s.clauses()[0].candidates;
    assert_eq!(c[0], "Rust");
    assert!(c.contains(&"Ｒｕｓｔ".to_string()));
    assert!(c.contains(&"rust".to_string()));
    assert!(c.contains(&"RUST".to_string()));
}

#[test]
fn test_transform_katakana_and_back() {
    let mut s = Session::new();
    feed_str(&mut s, "jamo");
    s.transform(Transform::Katakana).unwrap();
    assert_eq!(s.state(), SessionState::Converting);
    assert_eq!(s.preedit(), "ジャモ");
    assert_eq!(s.focused_range(), (0, 3));
    s.transform(Transform::Hiragana).unwrap();
    assert_eq!(s.preedit(), "じゃも");
    assert_eq!(s.commit(None), "じゃも");
}

#[test]
fn test_transform_half_alpha_cycles_case() {
    let mut s = Session::new();
    feed_str(&mut s, "jamo");
    s.transform(Transform::HalfAlpha).unwrap();
    assert_eq!(s.preedit(), "jamo");
    s.transform(Transform::HalfAlpha).unwrap();
    assert_eq!(s.preedit(), "JAMO");
    s.transform(Transform::HalfAlpha).unwrap();
    assert_eq!(s.preedit(), "Jamo");
    s.transform(Transform::HalfAlpha).unwrap();
    assert_eq!(s.preedit(), "jamo"); // 一周
    s.transform(Transform::WideAlpha).unwrap();
    assert_eq!(s.preedit(), "ｊａｍｏ");
}

#[test]
fn test_transform_with_pending_consonant_restores_typing() {
    let mut s = Session::new();
    feed_str(&mut s, "rust"); // るst
    assert_eq!(s.preedit(), "るst");
    s.transform(Transform::HalfAlpha).unwrap();
    assert_eq!(s.preedit(), "rust");
}

#[test]
fn test_transform_from_converting_uses_whole_kana() {
    let (mut s, _dict) = converting_session("kyouha");
    s.transform(Transform::Katakana).unwrap();
    assert_eq!(s.preedit(), "キョウハ");
    assert_eq!(s.clauses().len(), 1);
}

#[test]
fn test_transform_empty_is_error() {
    let mut s = Session::new();
    assert_eq!(
        s.transform(Transform::Katakana),
        Err(SessionError::EmptyInput)
    );
}

#[test]
fn test_commit_after_katakana_transform_records_learning() {
    let mut store = LearningStore::new(16);
    let mut s = Session::new();
    feed_str(&mut s, "jamo");
    s.transform(Transform::Katakana).unwrap();
    s.commit(Some(&mut store));
    assert_eq!(store.get("", "じゃも"), Some("ジャモ"));
    // 英字変換は学習しない
    let mut s = Session::new();
    feed_str(&mut s, "jamo");
    s.transform(Transform::HalfAlpha).unwrap();
    s.commit(Some(&mut store));
    assert_eq!(store.get("", "じゃも"), Some("ジャモ"));
}

#[test]
fn test_revert_after_transform_returns_to_input() {
    let mut s = Session::new();
    feed_str(&mut s, "jamo");
    s.transform(Transform::Katakana).unwrap();
    s.revert().unwrap();
    assert_eq!(s.state(), SessionState::Input);
    assert_eq!(s.preedit(), "じゃも");
    assert!(!s.is_alpha());
}

// ---- T164: 文脈つき学習 ----

#[test]
fn test_commit_records_previous_clause_as_context() {
    // きょうはてんき → [今日は][天][木]。2文節目を選び直して確定すると
    // (文脈「今日は」, てん → 選択) が記録される
    let mut store = LearningStore::new(16);
    let (mut s, dict) = converting_session("kyouhatenki");
    assert_eq!(s.clauses().len(), 3);
    let alt = s.clauses()[1]
        .candidates
        .iter()
        .position(|c| c == "てん")
        .unwrap();
    s.select(1, alt).unwrap();
    s.commit(Some(&mut store));
    assert_eq!(store.get("今日は", "てん"), Some("てん"));
    // 選び直していない文節は記録しない
    assert_eq!(store.len(), 1);

    // 同じ文脈で再変換すると学習が効く
    let mut s2 = Session::new();
    feed_str(&mut s2, "kyouhatenki");
    s2.convert(&dict, &SimpleConnectionCost, 5, Some(&store), None)
        .unwrap();
    assert_eq!(s2.clauses()[1].candidates[0], "てん");
}

// ---- 部分確定 ----

#[test]
fn test_commit_prefix_commits_up_to_focus_and_keeps_rest() {
    // きょうはてんき → [今日は][天][木]
    let mut store = LearningStore::new(16);
    let (mut s, _dict) = converting_session("kyouhatenki");
    assert_eq!(s.commit_prefix(Some(&mut store)), "今日は");
    assert_eq!(s.state(), SessionState::Converting);
    assert_eq!(s.clauses().len(), 2);
    assert_eq!(s.preedit(), "天木");
    assert_eq!(s.focus(), 0);
    assert_eq!(s.focused_range(), (0, 1));
    assert!(store.is_empty());

    // 残りの確定は、部分確定した文節を文脈として記録する
    let alt = s.clauses()[0]
        .candidates
        .iter()
        .position(|c| c == "てん")
        .unwrap();
    s.select(0, alt).unwrap();
    s.set_focus(1).unwrap();
    assert_eq!(s.commit_prefix(Some(&mut store)), "てん木");
    assert_eq!(s.state(), SessionState::Input);
    assert_eq!(s.preedit(), "");
    assert_eq!(store.get("今日は", "てん"), Some("てん"));
    assert_eq!(store.len(), 1);
}

#[test]
fn test_commit_prefix_then_resize_rest() {
    let (mut s, dict) = converting_session("kyouhatenki");
    s.commit_prefix(None);
    // 残り「てんき」: 先頭文節「てん」を1文字伸ばして「てんき」→ 天気
    s.resize(1, &dict, &SimpleConnectionCost, 5, None).unwrap();
    assert_eq!(s.clauses().len(), 1);
    assert_eq!(s.clauses()[0].yomi, "てんき");
    assert!(s.clauses()[0].candidates.contains(&"天気".to_string()));
    assert_eq!(s.revert(), Ok(()));
    assert_eq!(s.preedit(), "てんき");
}

#[test]
fn test_commit_prefix_in_input_is_plain_commit() {
    let mut s = Session::new();
    feed_str(&mut s, "kyou");
    assert_eq!(s.commit_prefix(None), "きょう");
    assert_eq!(s.state(), SessionState::Input);
}

#[test]
fn test_backspace_to_empty_leaves_alpha_mode() {
    let mut s = Session::new();
    s.feed('R').unwrap();
    assert!(s.is_alpha());
    assert_eq!(s.backspace(), Ok(true));
    assert!(!s.is_alpha()); // 全部消したら英字モードも終わる
    feed_str(&mut s, "kyou");
    assert_eq!(s.preedit(), "きょう");
}

#[test]
fn test_backspace_keeps_alpha_mode_while_text_remains() {
    let mut s = Session::new();
    feed_str(&mut s, "kaR");
    assert_eq!(s.backspace(), Ok(true));
    assert!(s.is_alpha()); // か が残っている間は英字モードのまま
}

#[test]
fn test_delete_forward_to_empty_leaves_alpha_mode() {
    let mut s = Session::new();
    s.feed('R').unwrap();
    s.set_cursor(0).unwrap();
    assert_eq!(s.delete_forward(), Ok(true));
    assert!(!s.is_alpha());
    feed_str(&mut s, "kyou");
    assert_eq!(s.preedit(), "きょう");
}

#[test]
fn test_convert_kana_then_alpha_converts_kana_and_keeps_word() {
    let dict = HashMapDict::test_dict();
    let mut s = Session::new();
    feed_str(&mut s, "kyouRust");
    assert_eq!(s.preedit(), "きょうRust");
    s.convert(&dict, &SimpleConnectionCost, 5, None, None)
        .unwrap();
    assert_eq!(s.preedit(), "今日Rust");
    // Rust は 1 文字ずつの文節に割れない
    assert!(s.clauses().iter().any(|c| c.yomi.ends_with("Rust")));
}

fn half_alpha(typed: &str) -> String {
    let mut s = Session::new();
    feed_str(&mut s, typed);
    s.transform(Transform::HalfAlpha).unwrap();
    s.preedit()
}

#[test]
fn test_transform_alpha_restores_typed_spelling() {
    // かなからの逆変換では kat / kode / koffee / xinux になる綴り
    for typed in ["cat", "code", "coffee", "linux", "konnnichiha", "shi", "si"] {
        assert_eq!(half_alpha(typed), typed);
    }
    let mut s = Session::new();
    feed_str(&mut s, "cat");
    s.transform(Transform::WideAlpha).unwrap();
    assert_eq!(s.preedit(), "ｃａｔ");
}

#[test]
fn test_transform_alpha_follows_backspace_at_end() {
    let mut s = Session::new();
    feed_str(&mut s, "cat");
    s.backspace().unwrap();
    s.feed('p').unwrap();
    s.transform(Transform::HalfAlpha).unwrap();
    assert_eq!(s.preedit(), "cap");

    // かなの 1 文字を消したぶんは、残ったかなの綴りで補う (きょ → き)
    let mut s = Session::new();
    feed_str(&mut s, "cokyo");
    s.backspace().unwrap();
    assert_eq!(s.preedit(), "こき");
    s.transform(Transform::HalfAlpha).unwrap();
    assert_eq!(s.preedit(), "coki");
}

#[test]
fn test_transform_alpha_after_erasing_everything_starts_over() {
    let mut s = Session::new();
    s.feed('c').unwrap();
    s.backspace().unwrap();
    feed_str(&mut s, "ka");
    s.transform(Transform::HalfAlpha).unwrap();
    assert_eq!(s.preedit(), "ka");
}

#[test]
fn test_transform_alpha_after_mid_edit_falls_back_to_kana() {
    let mut s = Session::new();
    feed_str(&mut s, "coco");
    s.move_cursor(-1).unwrap();
    s.feed('a').unwrap();
    assert_eq!(s.preedit(), "こあこ");
    s.transform(Transform::HalfAlpha).unwrap();
    assert_eq!(s.preedit(), "koako");
}

#[test]
fn test_transform_alpha_after_revert_keeps_typed_spelling() {
    let (mut s, _dict) = converting_session("cat");
    s.revert().unwrap();
    s.transform(Transform::HalfAlpha).unwrap();
    assert_eq!(s.preedit(), "cat");
}

#[test]
fn test_transform_half_katakana() {
    let mut s = Session::new();
    feed_str(&mut s, "gakkou-");
    s.transform(Transform::HalfKatakana).unwrap();
    assert_eq!(s.state(), SessionState::Converting);
    assert_eq!(s.preedit(), "ｶﾞｯｺｳｰ");
    assert_eq!(s.focused_range(), (0, 6));
    s.transform(Transform::Katakana).unwrap();
    assert_eq!(s.preedit(), "ガッコウー");
    s.transform(Transform::HalfKatakana).unwrap();
    assert_eq!(s.commit(None), "ｶﾞｯｺｳｰ");
}

#[test]
fn test_transform_alpha_after_flushed_n_matches_preedit() {
    // 文字種変換を取り消すと末尾の n は ん に確定している。続けて打った綴りは
    // 打ち直すと同じ preedit になる (kani では かに になる)
    let mut s = Session::new();
    feed_str(&mut s, "kan");
    s.transform(Transform::Hiragana).unwrap();
    s.revert().unwrap();
    s.feed('i').unwrap();
    assert_eq!(s.preedit(), "かんい");
    s.transform(Transform::HalfAlpha).unwrap();
    assert_eq!(s.preedit(), "kanni");

    // カーソル移動で確定した ん も同じ
    let mut s = Session::new();
    feed_str(&mut s, "kan");
    s.move_cursor(-1).unwrap();
    s.set_cursor(usize::MAX).unwrap();
    s.feed('a').unwrap();
    assert_eq!(s.preedit(), "かんあ");
    s.transform(Transform::HalfAlpha).unwrap();
    assert_eq!(s.preedit(), "kanna");

    // 続けて打たなければ、打った綴りのまま (can が cann にならない)
    let mut s = Session::new();
    feed_str(&mut s, "can");
    s.transform(Transform::Hiragana).unwrap();
    s.revert().unwrap();
    s.transform(Transform::HalfAlpha).unwrap();
    assert_eq!(s.preedit(), "can");
}

// --- 読み全体の変換結果 (小型変換モデル) を使う変換 ---

fn whole_dict() -> HashMapDict {
    use crate::dict::{POS_CONTENT, POS_FUNCTION};
    let mut dict = HashMapDict::new();
    dict.add("きょう", "今日", 0, 0, -3000, POS_CONTENT);
    dict.add("きょう", "京", 0, 0, -2000, POS_CONTENT);
    dict.add("は", "は", 1, 1, -3000, POS_FUNCTION);
    dict.add("いい", "いい", 2, 2, -3000, POS_CONTENT);
    dict.add("いい", "良い", 2, 2, -2500, POS_CONTENT);
    dict.add("てんき", "天気", 0, 0, -5000, POS_CONTENT);
    dict.add("です", "です", 4, 4, -3000, POS_FUNCTION);
    dict.add("ね", "ね", 1, 1, -2500, POS_FUNCTION);
    dict
}

/// 決まった文字列を返すモデル
fn fixed<'a>(
    text: &'a str,
    dict: &'a HashMapDict,
) -> impl FnMut(&str, &str) -> Option<crate::neural::Aligned> + 'a {
    move |_left, kana| crate::neural::align(kana, text, dict, &SimpleConnectionCost)
}

fn texts(s: &Session) -> Vec<&str> {
    s.clauses().iter().map(|c| c.text()).collect()
}

#[test]
fn test_convert_without_model_output_is_unchanged() {
    let dict = whole_dict();
    let mut s = Session::new();
    feed_str(&mut s, "きょうはいいてんきですね");
    let mut whole = |_: &str, _: &str| None;
    s.convert(&dict, &SimpleConnectionCost, 5, None, Some(&mut whole))
        .unwrap();
    assert_eq!(texts(&s), ["今日は", "いい", "天気ですね"]);
}

#[test]
fn test_convert_puts_the_model_output_first_in_each_clause() {
    let dict = whole_dict();
    let mut s = Session::new();
    feed_str(&mut s, "きょうはいいてんきですね");
    let mut whole = fixed("京は良い天気ですね", &dict);
    s.convert(&dict, &SimpleConnectionCost, 5, None, Some(&mut whole))
        .unwrap();
    assert_eq!(texts(&s), ["京は", "良い", "天気ですね"]);
    assert_eq!(s.preedit(), "京は良い天気ですね");
    // 変換の候補は 2 番目以降に残る
    assert_eq!(s.clauses()[0].candidates[1], "今日は");
    assert_eq!(s.clauses()[1].candidates[1], "いい");
}

#[test]
fn test_model_word_missing_from_the_dictionary_is_still_first() {
    let dict = whole_dict();
    let mut s = Session::new();
    feed_str(&mut s, "きょうはいいてんきですね");
    let mut whole = fixed("今日は良い転機ですね", &dict);
    s.convert(&dict, &SimpleConnectionCost, 5, None, Some(&mut whole))
        .unwrap();
    assert_eq!(texts(&s), ["今日は", "良い", "転機ですね"]);
    assert_eq!(s.clauses()[2].candidates[1], "天気ですね");
}

#[test]
fn test_learned_surface_comes_before_the_model_output() {
    let dict = whole_dict();
    let mut store = LearningStore::default();
    store.record("", "きょうは", "今日は");
    let mut s = Session::new();
    feed_str(&mut s, "きょうはいいてんきですね");
    let mut whole = fixed("京は良い天気ですね", &dict);
    s.convert(
        &dict,
        &SimpleConnectionCost,
        5,
        Some(&store),
        Some(&mut whole),
    )
    .unwrap();
    assert_eq!(texts(&s), ["今日は", "良い", "天気ですね"]);
    assert_eq!(s.clauses()[0].candidates[1], "京は");
}

#[test]
fn test_resize_keeps_the_model_output_of_other_clauses() {
    let dict = whole_dict();
    let mut s = Session::new();
    feed_str(&mut s, "きょうはいいてんきですね");
    let mut whole = fixed("京は良い天気ですね", &dict);
    s.convert(&dict, &SimpleConnectionCost, 5, None, Some(&mut whole))
        .unwrap();
    // きょうは → きょう。後ろは区切り直されるが、モデルの語の切れ目に合う文節はモデルの出力のまま
    s.resize(-1, &dict, &SimpleConnectionCost, 5, None).unwrap();
    assert_eq!(texts(&s), ["京", "は", "良い", "天気ですね"]);
}

#[test]
fn test_commit_prefix_keeps_the_model_output_for_the_rest() {
    let dict = whole_dict();
    let mut s = Session::new();
    feed_str(&mut s, "きょうはいいてんきですね");
    let mut whole = fixed("京は良い天気ですね", &dict);
    s.convert(&dict, &SimpleConnectionCost, 5, None, Some(&mut whole))
        .unwrap();
    assert_eq!(s.commit_prefix(None), "京は");
    assert_eq!(texts(&s), ["良い", "天気ですね"]);
    // 残りを区切り直しても、モデルの出力が先頭に来る
    s.set_focus(1).unwrap();
    s.resize(-1, &dict, &SimpleConnectionCost, 5, None).unwrap();
    assert_eq!(texts(&s), ["良い", "天気です", "ね"]);
}

#[test]
fn test_revert_forgets_the_model_output() {
    let dict = whole_dict();
    let mut s = Session::new();
    feed_str(&mut s, "きょうは");
    let mut whole = fixed("京は", &dict);
    s.convert(&dict, &SimpleConnectionCost, 5, None, Some(&mut whole))
        .unwrap();
    s.revert().unwrap();
    s.convert(&dict, &SimpleConnectionCost, 5, None, None)
        .unwrap();
    assert_eq!(texts(&s), ["今日は"]);
}

#[test]
fn test_left_context_follows_commits() {
    let dict = whole_dict();
    let mut seen: Vec<(String, String)> = Vec::new();
    let mut s = Session::new();
    {
        let mut whole = |left: &str, kana: &str| {
            seen.push((left.to_string(), kana.to_string()));
            None
        };
        feed_str(&mut s, "きょうは");
        s.convert(&dict, &SimpleConnectionCost, 5, None, Some(&mut whole))
            .unwrap();
        assert_eq!(s.commit(None), "今日は");
        feed_str(&mut s, "いいてんき");
        s.convert(&dict, &SimpleConnectionCost, 5, None, Some(&mut whole))
            .unwrap();
        // 途中までの確定も左文脈に入る
        assert_eq!(s.commit_prefix(None), "いい");
    }
    assert_eq!(
        seen,
        [
            (String::new(), "きょうは".to_string()),
            ("今日は".to_string(), "いいてんき".to_string())
        ]
    );
    assert_eq!(s.left_context(), "今日はいい");

    s.set_left_context("あしたは");
    assert_eq!(s.left_context(), "あしたは");
    // 変換中の残り (てんき) を捨てても、カーソルの前は変わらない
    assert_eq!(s.state(), SessionState::Converting);
    s.reset();
    assert_eq!(s.state(), SessionState::Input);
    assert_eq!(s.left_context(), "あしたは");
    // カーソルの前が分からなくなったホストは、空にする
    s.set_left_context("");
    assert_eq!(s.left_context(), "");

    // 長い文字列は末尾だけ覚える
    s.set_left_context(&"あ".repeat(100));
    assert_eq!(s.left_context().chars().count(), 64);
    feed_str(&mut s, "ne");
    assert_eq!(s.commit(None), "ね");
    assert_eq!(s.left_context().chars().count(), 64);
    assert!(s.left_context().ends_with("あね"));
}

#[test]
fn test_alpha_conversion_does_not_ask_the_model() {
    let dict = whole_dict();
    let mut asked = false;
    let mut s = Session::new();
    feed_str(&mut s, "ABC");
    {
        let mut whole = |_: &str, _: &str| {
            asked = true;
            None
        };
        s.convert(&dict, &SimpleConnectionCost, 5, None, Some(&mut whole))
            .unwrap();
    }
    assert!(!asked);
}

// --- 学習が記録するもの ---

#[test]
fn test_accepting_the_first_candidate_is_not_learned() {
    let mut store = LearningStore::new(16);
    let (mut s, _dict) = converting_session("kyouha");
    assert_eq!(s.commit(Some(&mut store)), "今日は");
    assert!(store.is_empty());
}

#[test]
fn test_going_back_to_the_first_candidate_is_not_learned() {
    let mut store = LearningStore::new(16);
    let (mut s, _dict) = converting_session("kyouha");
    s.select(0, 1).unwrap();
    s.select(0, 0).unwrap();
    s.commit(Some(&mut store));
    assert!(store.is_empty());
}

#[test]
fn test_accepting_a_learned_candidate_keeps_it_newest() {
    let dict = HashMapDict::test_dict();
    let mut store = LearningStore::new(2);
    store.record("", "きょうは", "京は");
    store.record("", "てんき", "転機");
    let mut s = Session::new();
    feed_str(&mut s, "kyouha");
    s.convert(&dict, &SimpleConnectionCost, 5, Some(&store), None)
        .unwrap();
    assert_eq!(s.commit(Some(&mut store)), "京は");
    // 使った学習は新しくなり、容量を超えたときに先に消えるのは使っていないほう
    store.record("", "あめ", "飴");
    assert_eq!(store.get("", "きょうは"), Some("京は"));
    assert_eq!(store.get("", "てんき"), None);
}

#[test]
fn test_choosing_the_suggestion_over_a_learned_candidate_is_learned() {
    let dict = HashMapDict::test_dict();
    let mut store = LearningStore::new(16);
    store.record("", "きょうは", "京は");
    let mut s = Session::new();
    feed_str(&mut s, "kyouha");
    s.convert(&dict, &SimpleConnectionCost, 5, Some(&store), None)
        .unwrap();
    assert_eq!(s.clauses()[0].candidates[..2], ["京は", "今日は"]);
    s.select(0, 1).unwrap();
    s.commit(Some(&mut store));
    assert_eq!(store.get("", "きょうは"), Some("今日は"));
}

#[test]
fn test_accepting_the_model_output_is_not_learned() {
    let dict = whole_dict();
    let mut store = LearningStore::new(16);
    let mut s = Session::new();
    feed_str(&mut s, "きょうはいいてんきですね");
    let mut whole = fixed("京は良い天気ですね", &dict);
    s.convert(
        &dict,
        &SimpleConnectionCost,
        5,
        Some(&store),
        Some(&mut whole),
    )
    .unwrap();
    assert_eq!(s.commit(Some(&mut store)), "京は良い天気ですね");
    assert!(store.is_empty());

    // 次に同じ読みでモデルが別の出力をすれば、それが先頭に来る
    feed_str(&mut s, "きょうはいいてんきですね");
    let mut whole = fixed("今日はいい天気ですね", &dict);
    s.convert(
        &dict,
        &SimpleConnectionCost,
        5,
        Some(&store),
        Some(&mut whole),
    )
    .unwrap();
    assert_eq!(s.preedit(), "今日はいい天気ですね");
}

#[test]
fn test_choosing_over_the_model_output_is_learned() {
    let dict = whole_dict();
    let mut store = LearningStore::new(16);
    let mut s = Session::new();
    feed_str(&mut s, "きょうはいいてんきですね");
    let mut whole = fixed("京は良い天気ですね", &dict);
    s.convert(
        &dict,
        &SimpleConnectionCost,
        5,
        Some(&store),
        Some(&mut whole),
    )
    .unwrap();
    assert_eq!(s.clauses()[0].candidates[..2], ["京は", "今日は"]);
    s.select(0, 1).unwrap();
    s.commit(Some(&mut store));
    assert_eq!(store.get("", "きょうは"), Some("今日は"));
    assert_eq!(store.len(), 1);
}
