//! Temporary probe: can Windows give kana-kanji candidates without an IME window?
use std::time::Instant;
use windows::core::HSTRING;
use windows::Data::Text::{TextConversionGenerator, TextPredictionGenerator};

fn main() -> windows::core::Result<()> {
    let conv = TextConversionGenerator::Create(&HSTRING::from("ja"))?;
    println!(
        "conv resolved={} not_installed={}",
        s(&conv.ResolvedLanguage()?),
        conv.LanguageAvailableButNotInstalled()?
    );
    for reading in [
        "かんじ",
        "きょうはいいてんきです",
        "はし",
        "こうせい",
        "わたしのなまえはなかのです",
        "ありがとう",
        "きしゃのきしゃがきしゃできしゃした",
    ] {
        let t = Instant::now();
        let list = conv
            .GetCandidatesWithMaxCountAsync(&HSTRING::from(reading), 20)?
            .join()?;
        let mut items = Vec::new();
        for i in 0..list.Size()? {
            items.push(s(&list.GetAt(i)?));
        }
        println!(
            "conv {reading} ({:?}) -> {}",
            t.elapsed(),
            items.join(" | ")
        );
    }
    let pred = TextPredictionGenerator::Create(&HSTRING::from("ja"))?;
    println!(
        "pred resolved={} not_installed={}",
        s(&pred.ResolvedLanguage()?),
        pred.LanguageAvailableButNotInstalled()?
    );
    for reading in ["あり", "おは", "きょう", "よろしく"] {
        let t = Instant::now();
        let list = pred
            .GetCandidatesWithMaxCountAsync(&HSTRING::from(reading), 10)?
            .join()?;
        let mut items = Vec::new();
        for i in 0..list.Size()? {
            items.push(s(&list.GetAt(i)?));
        }
        println!(
            "pred {reading} ({:?}) -> {}",
            t.elapsed(),
            items.join(" | ")
        );
    }
    Ok(())
}

fn s(h: &HSTRING) -> String {
    String::from_utf16_lossy(h)
}
