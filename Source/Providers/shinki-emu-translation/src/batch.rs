//! Provider-independent constraints for translating multiple displayed pieces.
use crate::{TranslationError, TranslationSegment};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Deserialize)]
struct Line {
    id: String,
    kind: u32,
    text: String,
    speaker: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Answer {
    translations: Vec<Translation>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Translation {
    id: String,
    text: String,
}

fn lines(input: &str) -> Result<Vec<Line>, TranslationError> {
    let rows: Vec<Line> =
        serde_json::from_str(input).map_err(|_| TranslationError::InvalidRequest("items"))?;
    if !(1..=128).contains(&rows.len())
        || rows.iter().enumerate().any(|(i, r)| {
            r.id.is_empty()
                || r.id.len() > 128
                || r.text.is_empty()
                || r.text.contains('\0')
                || !(1..=3).contains(&r.kind)
                || rows[..i].iter().any(|prev| prev.id == r.id)
        })
    {
        return Err(TranslationError::InvalidRequest("items"));
    }
    Ok(rows)
}

pub fn narrative(input: &str) -> Result<Vec<TranslationSegment>, TranslationError> {
    Ok(lines(input)?
        .into_iter()
        .filter(|r| r.kind == 1)
        .map(|r| TranslationSegment {
            text: r.text,
            speaker: r.speaker,
            ruby: None,
        })
        .collect())
}

fn markers(s: &str) -> Vec<&str> {
    s.split('⟦')
        .skip(1)
        .filter_map(|part| part.split_once('⟧').map(|pair| pair.0))
        .collect()
}

pub fn decode_batch(input: &str, answer: &str) -> Result<Value, TranslationError> {
    let rows = lines(input)?;
    let fail = || TranslationError::Protocol("invalid translated item set");
    let output: Answer = serde_json::from_str(answer).map_err(|_| fail())?;
    let mut result = BTreeMap::new();
    if rows.len() != output.translations.len() {
        return Err(fail());
    }
    for t in output.translations {
        let source = rows.iter().find(|v| v.id == t.id).ok_or_else(fail)?;
        if t.text.trim().is_empty()
            || t.text.contains('\0')
            || markers(&t.text) != markers(&source.text)
            || result.insert(t.id, t.text).is_some()
        {
            return Err(fail());
        }
    }
    Ok(json!(result))
}

pub(crate) fn schema() -> Value {
    json!({"type":"object","additionalProperties":false,"required":["translations"],
    "properties":{"translations":{"type":"array","items":{
      "type":"object","additionalProperties":false,"required":["id","text"],
      "properties":{"id":{"type":"string"},"text":{"type":"string"}}
    }}}})
}
#[test]
fn ordered_by_id_and_only_dialogue_advances() {
    let input = r#"[{"id":"a","kind":1,"text":"⟦0⟧ Hi"},{"id":"b","kind":3,"text":"Next"}]"#;
    let answer = r#"{"translations":[{"id":"b","text":"继续"},{"id":"a","text":"⟦0⟧ 你好"}]}"#;
    assert_eq!(narrative(input).unwrap().len(), 1);
    assert_eq!(decode_batch(input, answer).unwrap()["a"], "⟦0⟧ 你好");
    for bad in [
        answer.replace('b', "a"),
        answer.replace('b', "c"),
        answer.replace("⟦0⟧", ""),
        "{}".into(),
    ] {
        assert!(decode_batch(input, &bad).is_err());
    }
}
