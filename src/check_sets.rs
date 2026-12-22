//! Confronto tra i set del file Sorted e le espansioni di CardTrader.
//!
//! La logica è pura (nessuna rete): `main.rs` scarica giochi ed espansioni e
//! chiede conferma per le corrispondenze dubbie.

use std::collections::BTreeMap;

use crate::cardtrader::{Game, find_game};
use crate::config::Config;
use crate::setmap::{Expansion, MatchKind, MatchStatus, SetMap, SetMapping, key, match_set};
use crate::sorted::SortedFile;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SortedSet {
    pub game: String,
    pub code: String,
    pub name: String,
    pub rows: usize,
}

/// Set distinti del file, per i soli giochi configurati.
pub fn distinct_sets(file: &SortedFile, config: &Config) -> Vec<SortedSet> {
    let mut m: BTreeMap<(String, String), SortedSet> = BTreeMap::new();
    for r in &file.rows {
        let game = r.collection.trim().to_lowercase();
        if !config.games.contains_key(&game) || r.set_code.trim().is_empty() {
            continue;
        }
        let code = key(&r.set_code);
        m.entry((game.clone(), code.clone()))
            .or_insert_with(|| SortedSet {
                game,
                code,
                name: r.set_name.trim().to_string(),
                rows: 0,
            })
            .rows += 1;
    }
    m.into_values().collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    /// Già confermata o rifiutata in un set_map.json precedente.
    Keep(SetMapping),
    Auto,
    Ask(String),
    NotFound,
    /// Il gioco non esiste in GET /games.
    GameMissing(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proposal {
    pub set: SortedSet,
    pub candidate: Option<Expansion>,
    pub decision: Decision,
}

pub fn plan(
    sets: &[SortedSet],
    config: &Config,
    games: &[Game],
    expansions: &[Expansion],
    existing: &SetMap,
) -> Vec<Proposal> {
    let mut out = Vec::new();
    for s in sets {
        if let Some(prev) = existing.get(&s.game, &s.code)
            && matches!(prev.status, MatchStatus::Confirmed | MatchStatus::Rejected)
        {
            out.push(Proposal {
                set: s.clone(),
                candidate: None,
                decision: Decision::Keep(prev.clone()),
            });
            continue;
        }
        let ct_name = config
            .games
            .get(&s.game)
            .map(|g| g.cardtrader_name.as_str())
            .unwrap_or_default();
        let Some(game) = find_game(games, ct_name) else {
            out.push(Proposal {
                set: s.clone(),
                candidate: None,
                decision: Decision::GameMissing(ct_name.to_string()),
            });
            continue;
        };
        let pool: Vec<Expansion> = expansions
            .iter()
            .filter(|e| e.game_id == game.id)
            .cloned()
            .collect();
        let m = match_set(&s.code, &s.name, &pool);
        let decision = match m.kind {
            MatchKind::Sure => Decision::Auto,
            MatchKind::Doubtful(why) => Decision::Ask(why),
            MatchKind::NotFound => Decision::NotFound,
        };
        out.push(Proposal {
            set: s.clone(),
            candidate: m.candidate.cloned(),
            decision,
        });
    }
    out
}

/// Costruisce il nuovo set_map. `confirm` riceve le proposte dubbie e
/// restituisce `Some(true)` (conferma), `Some(false)` (rifiuta) o `None`
/// (lascia in sospeso).
pub fn apply(
    existing: &SetMap,
    proposals: &[Proposal],
    mut confirm: impl FnMut(&Proposal) -> Option<bool>,
) -> SetMap {
    let mut map = existing.clone();
    for p in proposals {
        let base = |status, note: String| SetMapping {
            sorted_name: p.set.name.clone(),
            cardtrader_id: p.candidate.as_ref().map(|e| e.id),
            cardtrader_code: p.candidate.as_ref().map(|e| e.code.clone()),
            cardtrader_name: p.candidate.as_ref().map(|e| e.name.clone()),
            status,
            note,
        };
        let mapping = match &p.decision {
            Decision::Keep(prev) => prev.clone(),
            Decision::Auto => base(MatchStatus::Auto, String::new()),
            Decision::NotFound => base(MatchStatus::NotFound, String::new()),
            Decision::GameMissing(g) => base(
                MatchStatus::NotFound,
                format!("gioco {g:?} non trovato in GET /games"),
            ),
            Decision::Ask(why) => {
                let status = match confirm(p) {
                    Some(true) => MatchStatus::Confirmed,
                    Some(false) => MatchStatus::Rejected,
                    None => MatchStatus::Pending,
                };
                base(status, why.clone())
            }
        };
        map.insert(&p.set.game, &p.set.code, mapping);
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sorted::SortedRow;

    fn file() -> SortedFile {
        let row = |code: &str, name: &str| SortedRow {
            collection: "ygo".into(),
            set_code: code.into(),
            set_name: name.into(),
            ..Default::default()
        };
        SortedFile {
            rows: vec![
                row("EGS1", "Egyptian God Deck: Slifer The Sky Dragon"),
                row("egs1", "Egyptian God Deck: Slifer The Sky Dragon"),
                row("YS15Y", "2-Player Starter Deck Yuya & Declan (UK)"),
                row("ZZZ", "Unknown Set"),
            ],
            unreadable: vec![],
            price_column: String::new(),
            price_source: None,
        }
    }

    fn exp(id: u64, game_id: u64, code: &str, name: &str) -> Expansion {
        Expansion {
            id,
            game_id,
            code: code.into(),
            name: name.into(),
        }
    }

    #[test]
    fn plan_and_apply() {
        let config = Config::default_embedded().unwrap();
        let sets = distinct_sets(&file(), &config);
        assert_eq!(sets.len(), 3);
        let games = vec![Game {
            id: 4,
            name: "Yu-Gi-Oh!".into(),
            display_name: "Yu-Gi-Oh!".into(),
        }];
        let exps = vec![
            exp(10, 4, "egs1", "Egyptian God Deck: Slifer the Sky Dragon"),
            exp(11, 4, "ys15", "2-Player Starter Deck: Yuya & Declan"),
            exp(12, 1, "zzz", "Unknown Set"), // altro gioco: ignorata
        ];
        let props = plan(&sets, &config, &games, &exps, &SetMap::default());
        let map = apply(&SetMap::default(), &props, |_| Some(true));
        assert_eq!(map.usable_code("ygo", "EGS1"), Some("egs1"));
        assert_eq!(
            map.get("ygo", "YS15Y").unwrap().status,
            MatchStatus::Confirmed
        );
        assert_eq!(map.get("ygo", "ZZZ").unwrap().status, MatchStatus::NotFound);

        // Una seconda esecuzione non richiede di nuovo le conferme.
        let props2 = plan(&sets, &config, &games, &exps, &map);
        let map2 = apply(&map, &props2, |_| None);
        assert_eq!(
            map2.get("ygo", "YS15Y").unwrap().status,
            MatchStatus::Confirmed
        );
    }

    #[test]
    fn pending_when_not_confirmed() {
        let config = Config::default_embedded().unwrap();
        let sets = distinct_sets(&file(), &config);
        let games = vec![Game {
            id: 4,
            name: "Yu-Gi-Oh!".into(),
            display_name: String::new(),
        }];
        let exps = vec![exp(11, 4, "ys15", "2-Player Starter Deck: Yuya & Declan")];
        let props = plan(&sets, &config, &games, &exps, &SetMap::default());
        let map = apply(&SetMap::default(), &props, |_| None);
        assert_eq!(
            map.get("ygo", "YS15Y").unwrap().status,
            MatchStatus::Pending
        );
        assert_eq!(map.usable_code("ygo", "YS15Y"), None);
    }
}
