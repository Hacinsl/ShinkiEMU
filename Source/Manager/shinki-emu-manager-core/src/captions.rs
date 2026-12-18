//! Stable utterance identities survive scrolling. Presentation order is independent
//! from the order in which translations arrive.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Line {
    pub id: String,
    #[serde(default)]
    pub revision: u32,
    pub text: String,
    #[serde(default)]
    pub speaker: Option<String>,
}
#[derive(Deserialize)]
struct View {
    #[serde(default)]
    history: bool,
    #[serde(default)]
    screen: bool,
    lines: Vec<Line>,
}
#[derive(Default)]
pub struct Captions {
    position: Option<(u64, u64, bool)>,
    current: Vec<Line>,
    pending: Vec<Line>,
    ready: VecDeque<(Line, String)>,
    history: bool,
}

impl Captions {
    pub fn present(&mut self, epoch: u64, seq: u64, stable: bool, json: &str) -> bool {
        if json.len() > 65536 {
            return false;
        }
        let Ok(view) = serde_json::from_str::<View>(json) else {
            return false;
        };
        if view.lines.len() > 128 {
            return false;
        }
        let mut ids = BTreeMap::new();
        for line in &view.lines {
            if line.id.is_empty()
                || line.id.len() > 128
                || ids.insert(&line.id, ()).is_some()
                || line.text.contains('\0')
                || line.text.is_empty()
                || line
                    .speaker
                    .as_ref()
                    .is_some_and(|s| s.len() > 4096 || s.contains('\0'))
            {
                return false;
            }
        }
        if self.position.is_some_and(|pos| (epoch, seq, stable) <= pos) {
            return false;
        }
        if self.position.is_some_and(|pos| pos.0 != epoch) {
            self.ready.clear();
            self.pending.clear();
        }
        self.position = Some((epoch, seq, stable));
        self.current = view.lines;
        self.history = view.history || view.screen;
        self.pending.retain(|line| self.current.contains(line));
        true
    }
    pub fn take_work(&mut self) -> Vec<(u64, bool, Line)> {
        let Some((epoch, _, true)) = self.position else {
            return vec![];
        };
        let mut work = vec![];
        for line in &self.current {
            if !self.pending.contains(line) && !self.ready.iter().any(|(l, _)| l == line) {
                self.pending.push(line.clone());
                work.push((epoch, self.history, line.clone()))
            }
        }
        work
    }
    pub fn complete(&mut self, epoch: u64, line: &Line, translation: Option<String>) -> bool {
        if self.position.is_none_or(|p| p.0 != epoch) {
            return false;
        }
        let Some(i) = self.pending.iter().position(|l| l == line) else {
            return false;
        };
        let original = self.pending.swap_remove(i);
        let Some(value) = translation.filter(|s| s.len() <= 65536 && !s.contains('\0')) else {
            return false;
        };
        while self.ready.len() >= 256 {
            self.ready.pop_front();
        }
        self.ready.push_back((original, value));
        self.current.contains(line)
    }
    pub fn render(&self) -> String {
        let mut output = String::new();
        for line in &self.current {
            if !output.is_empty() {
                output.push('\n')
            }
            if let Some(s) = &line.speaker {
                output.push_str(s);
                output.push_str("　")
            }
            output.push_str(&line.text);
            if let Some((_, text)) = self.ready.iter().find(|(l, _)| l == line)
                && !text.is_empty()
                && text != &line.text
            {
                output.push('\n');
                output.push_str(text);
            }
        }
        output
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reorder_and_replay_do_not_retranslate() {
        let mut c = Captions::default();
        let ab = r#"{"lines":[{"id":"a","text":"a"},{"id":"b","text":"b"}]}"#;
        assert!(c.present(1, 1, false, ab));
        assert!(c.take_work().is_empty());
        assert!(c.present(1, 1, true, ab));
        let work = c.take_work();
        assert_eq!(work.len(), 2);
        assert!(c.complete(1, &work[1].2, Some("B".into())));
        assert!(c.present(
            1,
            2,
            true,
            r#"{"history":true,"lines":[{"id":"b","text":"b"},{"id":"a","text":"a"}]}"#
        ));
        assert!(c.take_work().is_empty());
        assert!(c.complete(1, &work[0].2, Some("A".into())));
        assert_eq!(c.render(), "b\nB\na\nA");
        assert!(!c.present(1, 1, true, ab));
        assert!(c.present(2, 1, true, ab));
        assert_eq!(c.take_work().len(), 2);
        assert!(!c.complete(1, &work[0].2, Some("old".into())));
    }
}
