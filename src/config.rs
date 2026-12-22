//! Configurazione delle conversioni (config.toml).

use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;
use thiserror::Error;

use crate::model::{Condition, Currency, Edition, Finish, Language};

/// Configurazione predefinita, incorporata nel binario.
pub const DEFAULT_CONFIG: &str = include_str!("../config.toml");

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("impossibile leggere {path}: {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("config.toml non valido: {0}")]
    Parse(#[from] toml::de::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CodeCase {
    Lower,
    Upper,
    Keep,
}

impl CodeCase {
    pub fn apply(self, code: &str) -> String {
        match self {
            CodeCase::Lower => code.to_lowercase(),
            CodeCase::Upper => code.to_uppercase(),
            CodeCase::Keep => code.to_string(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OtherPrintings {
    /// Printing sconosciuto: riga scartata.
    Reject,
    /// Printing sconosciuto: foil = true e avviso nel report.
    FoilReview,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrintingRule {
    #[serde(default)]
    pub foil: bool,
    #[serde(default)]
    pub first_edition: bool,
    #[serde(default)]
    pub review: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GameConfig {
    pub cardtrader_name: String,
    pub output_file: String,
    #[serde(default = "default_case")]
    pub expansion_code_case: CodeCase,
    #[serde(default)]
    pub foil_column: bool,
    #[serde(default)]
    pub first_edition_column: bool,
    #[serde(default = "default_other")]
    pub other_printings: OtherPrintings,
    #[serde(default)]
    pub printings: BTreeMap<String, PrintingRule>,
}

fn default_case() -> CodeCase {
    CodeCase::Lower
}

fn default_other() -> OtherPrintings {
    OtherPrintings::Reject
}

/// Esito della conversione di un valore di Printing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PrintingOutcome {
    pub finish: Finish,
    pub edition: Edition,
    /// Da elencare nel report: potrebbe essere una stampa distinta.
    pub review: bool,
}

impl GameConfig {
    /// `None` se il valore non è noto e il gioco li scarta.
    pub fn printing(&self, printing: &str) -> Option<PrintingOutcome> {
        let key = printing.trim();
        match self.printings.get(key) {
            Some(rule) => Some(PrintingOutcome {
                finish: Finish::from_foil(rule.foil),
                edition: Edition::from_first(rule.first_edition),
                review: rule.review,
            }),
            None => match self.other_printings {
                OtherPrintings::Reject => None,
                OtherPrintings::FoilReview if key.is_empty() => None,
                OtherPrintings::FoilReview => Some(PrintingOutcome {
                    finish: Finish::Foil,
                    edition: Edition::NotFirst,
                    review: true,
                }),
            },
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    #[serde(default)]
    pub price_sources: BTreeMap<String, Currency>,
    pub conditions: BTreeMap<String, Condition>,
    #[serde(default)]
    pub languages: BTreeMap<String, Language>,
    pub games: BTreeMap<String, GameConfig>,
}

impl Config {
    pub fn from_toml(text: &str) -> Result<Self, ConfigError> {
        Ok(toml::from_str(text)?)
    }

    pub fn default_embedded() -> Result<Self, ConfigError> {
        Self::from_toml(DEFAULT_CONFIG)
    }

    pub fn load(path: Option<&Path>) -> Result<Self, ConfigError> {
        match path {
            None => Self::default_embedded(),
            Some(p) => {
                let text = std::fs::read_to_string(p).map_err(|source| ConfigError::Io {
                    path: p.display().to_string(),
                    source,
                })?;
                Self::from_toml(&text)
            }
        }
    }

    pub fn condition(&self, sorted: &str) -> Option<Condition> {
        self.conditions.get(sorted.trim()).copied()
    }

    /// Lingua di Sorted -> lingua CardTrader. Le lingue non mappate restano
    /// invariate se sono valide.
    pub fn language(&self, sorted: &str) -> Option<Language> {
        let key = sorted.trim();
        self.languages
            .get(key)
            .copied()
            .or_else(|| key.parse().ok())
    }

    pub fn price_currency(&self, source: &str) -> Option<Currency> {
        self.price_sources
            .get(&source.to_ascii_lowercase())
            .copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_config_parses() {
        let c = Config::default_embedded().unwrap();
        assert_eq!(c.condition("Excellent"), Some(Condition::SlightlyPlayed));
        assert_eq!(c.condition("Mint"), Some(Condition::NearMint));
        assert_eq!(c.condition("Played"), Some(Condition::HeavilyPlayed));
        assert_eq!(c.condition("Boh"), None);
        assert_eq!(c.language("ko"), Some(Language::Kr));
        assert_eq!(c.language("cn"), Some(Language::ZhCn));
        assert_eq!(c.language("tw"), Some(Language::ZhTw));
        assert_eq!(c.language("it"), Some(Language::It));
        assert_eq!(c.language("xx"), None);
        assert_eq!(c.price_currency("cardmarket"), Some(Currency::Eur));
        assert_eq!(c.price_currency("tcgplayer"), Some(Currency::Usd));
    }

    #[test]
    fn printings() {
        let c = Config::default_embedded().unwrap();
        let mtg = &c.games["mtg"];
        assert_eq!(mtg.printing("Normal").unwrap().finish, Finish::NonFoil);
        let rainbow = mtg.printing("Rainbow Foil").unwrap();
        assert_eq!(rainbow.finish, Finish::Foil);
        assert!(rainbow.review);
        let ygo = &c.games["ygo"];
        assert_eq!(ygo.printing("1st Edition").unwrap().edition, Edition::First);
        assert_eq!(
            ygo.printing("Unlimited").unwrap().edition,
            Edition::NotFirst
        );
        assert!(ygo.printing("Limited Edition").unwrap().review);
        assert!(ygo.printing("Foil").is_none());
    }
}
