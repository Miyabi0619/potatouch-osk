//! Kana to romaji table. Owner: worker A.

/// Returns complete, unambiguous romaji for exactly one kana (or 'ー').
pub fn kana_to_romaji(c: char) -> Option<&'static str> {
    let romaji = match c {
        // あ行
        'あ' => "a",
        'い' => "i",
        'う' => "u",
        'え' => "e",
        'お' => "o",
        // か行
        'か' => "ka",
        'き' => "ki",
        'く' => "ku",
        'け' => "ke",
        'こ' => "ko",
        // さ行
        'さ' => "sa",
        'し' => "si",
        'す' => "su",
        'せ' => "se",
        'そ' => "so",
        // た行
        'た' => "ta",
        'ち' => "ti",
        'つ' => "tu",
        'て' => "te",
        'と' => "to",
        // な行
        'な' => "na",
        'に' => "ni",
        'ぬ' => "nu",
        'ね' => "ne",
        'の' => "no",
        // は行
        'は' => "ha",
        'ひ' => "hi",
        'ふ' => "hu",
        'へ' => "he",
        'ほ' => "ho",
        // ま行
        'ま' => "ma",
        'み' => "mi",
        'む' => "mu",
        'め' => "me",
        'も' => "mo",
        // や行
        'や' => "ya",
        'ゆ' => "yu",
        'よ' => "yo",
        // ら行
        'ら' => "ra",
        'り' => "ri",
        'る' => "ru",
        'れ' => "re",
        'ろ' => "ro",
        // わ行・ん
        'わ' => "wa",
        'ゐ' => "wyi",
        'ゑ' => "wye",
        'を' => "wo",
        'ん' => "nn",
        // が行
        'が' => "ga",
        'ぎ' => "gi",
        'ぐ' => "gu",
        'げ' => "ge",
        'ご' => "go",
        // ざ行
        'ざ' => "za",
        'じ' => "zi",
        'ず' => "zu",
        'ぜ' => "ze",
        'ぞ' => "zo",
        // だ行
        'だ' => "da",
        'ぢ' => "di",
        'づ' => "du",
        'で' => "de",
        'ど' => "do",
        // ば行
        'ば' => "ba",
        'び' => "bi",
        'ぶ' => "bu",
        'べ' => "be",
        'ぼ' => "bo",
        // ぱ行
        'ぱ' => "pa",
        'ぴ' => "pi",
        'ぷ' => "pu",
        'ぺ' => "pe",
        'ぽ' => "po",
        // ゔ
        'ゔ' => "vu",
        // 小書き
        'ぁ' => "xa",
        'ぃ' => "xi",
        'ぅ' => "xu",
        'ぇ' => "xe",
        'ぉ' => "xo",
        'っ' => "xtu",
        'ゃ' => "xya",
        'ゅ' => "xyu",
        'ょ' => "xyo",
        'ゎ' => "xwa",
        // 長音
        'ー' => "-",
        _ => return None,
    };
    Some(romaji)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn representative_kana() {
        assert_eq!(kana_to_romaji('ん'), Some("nn"));
        assert_eq!(kana_to_romaji('を'), Some("wo"));
        assert_eq!(kana_to_romaji('っ'), Some("xtu"));
        assert_eq!(kana_to_romaji('ゃ'), Some("xya"));
        assert_eq!(kana_to_romaji('が'), Some("ga"));
        assert_eq!(kana_to_romaji('ぱ'), Some("pa"));
        assert_eq!(kana_to_romaji('ー'), Some("-"));
        assert_eq!(kana_to_romaji('a'), None);
        assert_eq!(kana_to_romaji('漢'), None);
    }

    #[test]
    fn all_basic_hiragana_are_covered() {
        let kana = "あいうえおかきくけこさしすせそたちつてとなにぬねのはひふへほまみむめもやゆよらりるれろわをんー";
        for c in kana.chars() {
            assert!(kana_to_romaji(c).is_some(), "missing romaji for {c:?}");
        }
    }
}
