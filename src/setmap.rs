//! Corrispondenze tra set di Sorted e espansioni di CardTrader (`set_map.json`).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum SetMapError {
    #[error("impossibile leggere {path}: {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("{path} non è un set_map.json valido: {source}")]
    Parse {
        path: String,
        #[source]
        source: serde_json::Error,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MatchStatus {
    /// Corrispondenza sicura trovata automaticamente.
    Auto,
    /// Corrispondenza dubbia confermata dall'utente.
    Confirmed,
    /// Corrispondenza dubbia non ancora confermata: `convert` la ignora.
    Pending,
    /// Corrispondenza rifiutata dall'utente: `convert` la ignora.
    Rejected,
    /// Nessuna espansione candidata.
    NotFound,
}

impl MatchStatus {
    pub fn usable(self) -> bool {
        matches!(self, MatchStatus::Auto | MatchStatus::Confirmed)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetMapping {
    pub sorted_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cardtrader_id: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cardtrader_code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cardtrader_name: Option<String>,
    pub status: MatchStatus,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
}

/// Contenuto di `set_map.json`: gioco (Collection di Sorted) -> codice set
/// Sorted (maiuscolo) -> corrispondenza.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetMap {
    pub games: BTreeMap<String, BTreeMap<String, SetMapping>>,
}

pub fn key(code: &str) -> String {
    code.trim().to_uppercase()
}

impl SetMap {
    pub fn load(path: &Path) -> Result<Self, SetMapError> {
        let text = std::fs::read_to_string(path).map_err(|source| SetMapError::Io {
            path: path.display().to_string(),
            source,
        })?;
        serde_json::from_str(&text).map_err(|source| SetMapError::Parse {
            path: path.display().to_string(),
            source,
        })
    }

    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }

    pub fn get(&self, game: &str, sorted_code: &str) -> Option<&SetMapping> {
        self.games.get(game)?.get(&key(sorted_code))
    }

    /// Codice CardTrader da usare, solo se la corrispondenza è utilizzabile.
    pub fn usable_code(&self, game: &str, sorted_code: &str) -> Option<&str> {
        self.get(game, sorted_code)
            .filter(|m| m.status.usable())
            .and_then(|m| m.cardtrader_code.as_deref())
    }

    pub fn insert(&mut self, game: &str, sorted_code: &str, mapping: SetMapping) {
        self.games
            .entry(game.to_string())
            .or_default()
            .insert(key(sorted_code), mapping);
    }
}

/// Espansione come restituita da GET /expansions.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Expansion {
    pub id: u64,
    pub game_id: u64,
    pub code: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MatchKind {
    /// Stesso nome (e magari stesso codice): sicura.
    Sure,
    /// Candidata plausibile ma da confermare.
    Doubtful(String),
    NotFound,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchResult<'a> {
    pub kind: MatchKind,
    pub candidate: Option<&'a Expansion>,
}

/// Normalizza un nome di set per il confronto.
pub fn normalize_name(name: &str) -> String {
    let lower = name.to_lowercase().replace('&', " and ");
    lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn tokens(name: &str) -> BTreeSet<String> {
    normalize_name(name)
        .split(' ')
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

fn similarity(a: &str, b: &str) -> f64 {
    let ta = tokens(a);
    let tb = tokens(b);
    if ta.is_empty() || tb.is_empty() {
        return 0.0;
    }
    let inter = ta.intersection(&tb).count() as f64;
    let union = ta.union(&tb).count() as f64;
    inter / union
}

const FUZZY_THRESHOLD: f64 = 0.5;

/// Cerca l'espansione CardTrader corrispondente a un set di Sorted.
pub fn match_set<'a>(
    sorted_code: &str,
    sorted_name: &str,
    expansions: &'a [Expansion],
) -> MatchResult<'a> {
    let code = sorted_code.trim();
    let norm = normalize_name(sorted_name);

    let by_code: Vec<&Expansion> = expansions
        .iter()
        .filter(|e| e.code.eq_ignore_ascii_case(code))
        .collect();
    let by_name: Vec<&Expansion> = expansions
        .iter()
        .filter(|e| !norm.is_empty() && normalize_name(&e.name) == norm)
        .collect();

    // Stesso codice e stesso nome.
    if let Some(e) = by_code
        .iter()
        .find(|e| normalize_name(&e.name) == norm)
        .copied()
    {
        return MatchResult {
            kind: MatchKind::Sure,
            candidate: Some(e),
        };
    }
    // Stesso nome, unico.
    if by_name.len() == 1 {
        return MatchResult {
            kind: MatchKind::Sure,
            candidate: by_name.first().copied(),
        };
    }
    if by_name.len() > 1 {
        return MatchResult {
            kind: MatchKind::Doubtful(format!("{} espansioni con lo stesso nome", by_name.len())),
            candidate: by_name.first().copied(),
        };
    }
    // Stesso codice, nome diverso.
    if let Some(e) = by_code.first().copied() {
        return MatchResult {
            kind: MatchKind::Doubtful("stesso codice, nome diverso".to_string()),
            candidate: Some(e),
        };
    }
    // Nome simile.
    let best = expansions
        .iter()
        .map(|e| (similarity(sorted_name, &e.name), e))
        .filter(|(s, _)| *s >= FUZZY_THRESHOLD)
        .max_by(|a, b| a.0.total_cmp(&b.0));
    if let Some((score, e)) = best {
        return MatchResult {
            kind: MatchKind::Doubtful(format!("nome simile ({:.0}%)", score * 100.0)),
            candidate: Some(e),
        };
    }
    // Codice base (es. SRL_25 -> SRL).
    if let Some(base) = code.split(['_', '-']).next().filter(|b| *b != code)
        && let Some(e) = expansions
            .iter()
            .find(|e| e.code.eq_ignore_ascii_case(base))
    {
        return MatchResult {
            kind: MatchKind::Doubtful(format!("stesso codice base {base}")),
            candidate: Some(e),
        };
    }
    MatchResult {
        kind: MatchKind::NotFound,
        candidate: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exp(id: u64, code: &str, name: &str) -> Expansion {
        Expansion {
            id,
            game_id: 4,
            code: code.to_string(),
            name: name.to_string(),
        }
    }

    #[test]
    fn exact_match_is_sure() {
        let e = vec![exp(1, "egs1", "Egyptian God Deck: Slifer the Sky Dragon")];
        let r = match_set("EGS1", "Egyptian God Deck: Slifer The Sky Dragon", &e);
        assert_eq!(r.kind, MatchKind::Sure);
        assert_eq!(r.candidate.unwrap().id, 1);
    }

    #[test]
    fn same_name_different_code_is_sure() {
        let e = vec![exp(1, "srl25", "Spell Ruler (25th Anniversary Edition)")];
        let r = match_set("SRL_25", "Spell Ruler (25Th Anniversary Edition)", &e);
        assert_eq!(r.kind, MatchKind::Sure);
    }

    #[test]
    fn same_code_different_name_is_doubtful() {
        let e = vec![exp(1, "srl", "Something Else")];
        let r = match_set("SRL", "Spell Ruler", &e);
        assert!(matches!(r.kind, MatchKind::Doubtful(_)));
    }

    #[test]
    fn similar_name_is_doubtful() {
        let e = vec![exp(1, "ys15", "2-Player Starter Deck: Yuya & Declan")];
        let r = match_set("YS15Y", "2-Player Starter Deck Yuya & Declan (UK)", &e);
        assert!(matches!(r.kind, MatchKind::Doubtful(_)));
        assert_eq!(r.candidate.unwrap().code, "ys15");
    }

    #[test]
    fn nothing_found() {
        let e = vec![exp(1, "abc", "Alpha")];
        assert_eq!(match_set("XYZ", "Omega", &e).kind, MatchKind::NotFound);
    }

    #[test]
    fn setmap_usable_only_when_confirmed() {
        let mut m = SetMap::default();
        let mk = |status| SetMapping {
            sorted_name: "x".into(),
            cardtrader_id: Some(1),
            cardtrader_code: Some("abc".into()),
            cardtrader_name: Some("X".into()),
            status,
            note: String::new(),
        };
        m.insert("ygo", "aaa", mk(MatchStatus::Auto));
        m.insert("ygo", "BBB", mk(MatchStatus::Pending));
        assert_eq!(m.usable_code("ygo", "AAA"), Some("abc"));
        assert_eq!(m.usable_code("ygo", "bbb"), None);
        let json = m.to_json().unwrap();
        let back: SetMap = serde_json::from_str(&json).unwrap();
        assert_eq!(back, m);
    }
}
