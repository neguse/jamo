//! かな・文字種の変換ユーティリティ (ひらがな⇔カタカナ、半角カタカナ、半角⇔全角英数)

/// ひらがなをカタカナに変換 (ひらがな以外はそのまま)
pub fn to_katakana(s: &str) -> String {
    s.chars()
        .map(|c| {
            let cp = c as u32;
            // ひらがな (U+3041..U+3096) → カタカナ (U+30A1..U+30F6)
            if (0x3041..=0x3096).contains(&cp) {
                char::from_u32(cp + 0x60).unwrap_or(c)
            } else {
                c
            }
        })
        .collect()
}

/// カタカナをひらがなに変換 (カタカナ以外はそのまま)
pub fn to_hiragana(s: &str) -> String {
    s.chars()
        .map(|c| {
            let cp = c as u32;
            if (0x30A1..=0x30F6).contains(&cp) {
                char::from_u32(cp - 0x60).unwrap_or(c)
            } else {
                c
            }
        })
        .collect()
}

/// 半角カタカナに 1 文字で対応する全角カタカナ・記号と、同じ並びの半角
const FULL_KATAKANA: &str = "アイウエオカキクケコサシスセソタチツテトナニヌネノハヒフヘホマミムメモヤユヨラリルレロワヲンァィゥェォャュョッー。「」、・゛゜";
const HALF_KATAKANA: &str = "ｱｲｳｴｵｶｷｸｹｺｻｼｽｾｿﾀﾁﾂﾃﾄﾅﾆﾇﾈﾉﾊﾋﾌﾍﾎﾏﾐﾑﾒﾓﾔﾕﾖﾗﾘﾙﾚﾛﾜｦﾝｧｨｩｪｫｬｭｮｯｰ｡｢｣､･ﾞﾟ";
/// 濁音・半濁音と、濁点・半濁点を外した字 (半角では 2 文字になる)
const VOICED: &str = "ガギグゲゴザジズゼゾダヂヅデドバビブベボヴ";
const VOICED_BASE: &str = "カキクケコサシスセソタチツテトハヒフヘホウ";
const SEMI_VOICED: &str = "パピプペポ";
const SEMI_VOICED_BASE: &str = "ハヒフヘホ";
/// 半角に小書きがなく、大きい字で代える字
const NO_HALF_SMALL: &str = "ヮヰヱヵヶ";
const NO_HALF_SMALL_BASE: &str = "ワイエカケ";

/// from の中の c と同じ位置にある to の文字
fn map_char(c: char, from: &str, to: &str) -> Option<char> {
    from.chars()
        .position(|f| f == c)
        .and_then(|i| to.chars().nth(i))
}

/// ひらがな・カタカナと和文の句読点を半角カタカナに、全角の英数字・記号を半角に変換する
/// (それ以外はそのまま)。濁点・半濁点は別の文字になる (が → ｶﾞ)
pub fn to_half_katakana(s: &str) -> String {
    let mut out = String::new();
    for c in to_katakana(s).chars() {
        let (base, mark) = if let Some(b) = map_char(c, VOICED, VOICED_BASE) {
            (b, Some('ﾞ'))
        } else if let Some(b) = map_char(c, SEMI_VOICED, SEMI_VOICED_BASE) {
            (b, Some('ﾟ'))
        } else {
            (
                map_char(c, NO_HALF_SMALL, NO_HALF_SMALL_BASE).unwrap_or(c),
                None,
            )
        };
        out.push(match base {
            '\u{3000}' => ' ',
            '！'..='～' => char::from_u32(base as u32 - 0xFF01 + 0x21).unwrap_or(base),
            _ => map_char(base, FULL_KATAKANA, HALF_KATAKANA).unwrap_or(base),
        });
        out.extend(mark);
    }
    out
}

/// ひらがな・カタカナ・長音記号だけの空でない文字列か
pub fn is_kana(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| matches!(c as u32, 0x3041..=0x3096 | 0x30A1..=0x30F6) || c == 'ー')
}

/// ASCII の印字可能文字を全角に変換 (それ以外はそのまま)。空白は全角空白
pub fn to_wide(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            ' ' => '\u{3000}',
            '!'..='~' => char::from_u32(c as u32 - 0x21 + 0xFF01).unwrap_or(c),
            _ => c,
        })
        .collect()
}

/// 記号だけの文字列の全角/半角を反転する (和文句読点は打鍵した ASCII 記号に戻す)。
/// 記号以外を含む・空なら None
pub fn flip_symbol_width(s: &str) -> Option<String> {
    if s.is_empty() {
        return None;
    }
    s.chars()
        .map(|c| {
            if c.is_ascii_punctuation() {
                return Some(to_wide(&c.to_string()));
            }
            let narrow = char::from_u32((c as u32).wrapping_sub(0xFF01 - 0x21));
            match narrow {
                Some(n) if n.is_ascii_punctuation() => Some(n.to_string()),
                _ => crate::romaji::punct_to_ascii(c).map(String::from),
            }
        })
        .collect()
}

/// 先頭だけ大文字、残りは小文字 (ASCII のみ)
pub fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => {
            first.to_ascii_uppercase().to_string() + &chars.as_str().to_ascii_lowercase()
        }
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_katakana_roundtrip() {
        assert_eq!(to_katakana("きょうはーabc"), "キョウハーabc");
        assert_eq!(to_hiragana("キョウハーabc"), "きょうはーabc");
    }

    #[test]
    fn test_is_kana() {
        assert!(is_kana("ひらがな"));
        assert!(is_kana("カタカナー"));
        assert!(!is_kana("漢字かな"));
        assert!(!is_kana("abc"));
        assert!(!is_kana(""));
    }

    #[test]
    fn test_wide() {
        assert_eq!(to_wide("Rust 1.0!"), "Ｒｕｓｔ　１．０！");
        assert_eq!(to_wide("あ"), "あ");
    }

    #[test]
    fn test_flip_symbol_width() {
        assert_eq!(flip_symbol_width("？").as_deref(), Some("?"));
        assert_eq!(flip_symbol_width("！？").as_deref(), Some("!?"));
        assert_eq!(flip_symbol_width("(").as_deref(), Some("（"));
        assert_eq!(flip_symbol_width("（").as_deref(), Some("("));
        // 和文句読点は ASCII の打鍵記号へ
        assert_eq!(flip_symbol_width("。").as_deref(), Some("."));
        assert_eq!(flip_symbol_width("「」").as_deref(), Some("[]"));
        assert_eq!(flip_symbol_width("〜").as_deref(), Some("~"));
        // 記号以外を含むものは対象外
        assert_eq!(flip_symbol_width("何？"), None);
        assert_eq!(flip_symbol_width("1"), None);
        assert_eq!(flip_symbol_width(""), None);
    }

    #[test]
    fn test_half_katakana() {
        assert_eq!(to_half_katakana("かたかな"), "ｶﾀｶﾅ");
        assert_eq!(to_half_katakana("カタカナ"), "ｶﾀｶﾅ");
        // 濁点・半濁点は別の文字になる
        assert_eq!(to_half_katakana("がっこう"), "ｶﾞｯｺｳ");
        assert_eq!(to_half_katakana("ぱーてぃー"), "ﾊﾟｰﾃｨｰ");
        assert_eq!(to_half_katakana("ヴァイオリン"), "ｳﾞｧｲｵﾘﾝ");
        assert_eq!(to_half_katakana("きゃ・きゅ、きょ。"), "ｷｬ･ｷｭ､ｷｮ｡");
        assert_eq!(to_half_katakana("「を」"), "｢ｦ｣");
        // 全角の英数字・記号は半角に、かなでないものはそのまま
        assert_eq!(to_half_katakana("Ａｂ１！？　"), "Ab1!? ");
        assert_eq!(to_half_katakana("abc漢字"), "abc漢字");
    }

    #[test]
    fn test_capitalize() {
        assert_eq!(capitalize("rUST"), "Rust");
        assert_eq!(capitalize(""), "");
    }
}
