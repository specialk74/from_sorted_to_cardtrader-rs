//! Tipi di dominio: condizioni, lingue, finiture ed edizioni come enum.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// Condizione di una carta secondo CardTrader.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Condition {
    #[serde(rename = "Mint")]
    Mint,
    #[serde(rename = "Near Mint")]
    NearMint,
    #[serde(rename = "Slightly Played")]
    SlightlyPlayed,
    #[serde(rename = "Moderately Played")]
    ModeratelyPlayed,
    #[serde(rename = "Played")]
    Played,
    #[serde(rename = "Heavily Played")]
    HeavilyPlayed,
    #[serde(rename = "Poor")]
    Poor,
}

impl Condition {
    pub const ALL: [Condition; 7] = [
        Condition::Mint,
        Condition::NearMint,
        Condition::SlightlyPlayed,
        Condition::ModeratelyPlayed,
        Condition::Played,
        Condition::HeavilyPlayed,
        Condition::Poor,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Condition::Mint => "Mint",
            Condition::NearMint => "Near Mint",
            Condition::SlightlyPlayed => "Slightly Played",
            Condition::ModeratelyPlayed => "Moderately Played",
            Condition::Played => "Played",
            Condition::HeavilyPlayed => "Heavily Played",
            Condition::Poor => "Poor",
        }
    }
}

impl fmt::Display for Condition {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Lingua di una carta secondo CardTrader.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Language {
    #[serde(rename = "en")]
    En,
    #[serde(rename = "it")]
    It,
    #[serde(rename = "fr")]
    Fr,
    #[serde(rename = "de")]
    De,
    #[serde(rename = "es")]
    Es,
    #[serde(rename = "pt")]
    Pt,
    #[serde(rename = "jp")]
    Jp,
    #[serde(rename = "kr")]
    Kr,
    #[serde(rename = "zh-CN")]
    ZhCn,
    #[serde(rename = "zh-TW")]
    ZhTw,
    #[serde(rename = "ru")]
    Ru,
}

impl Language {
    pub const ALL: [Language; 11] = [
        Language::En,
        Language::It,
        Language::Fr,
        Language::De,
        Language::Es,
        Language::Pt,
        Language::Jp,
        Language::Kr,
        Language::ZhCn,
        Language::ZhTw,
        Language::Ru,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Language::En => "en",
            Language::It => "it",
            Language::Fr => "fr",
            Language::De => "de",
            Language::Es => "es",
            Language::Pt => "pt",
            Language::Jp => "jp",
            Language::Kr => "kr",
            Language::ZhCn => "zh-CN",
            Language::ZhTw => "zh-TW",
            Language::Ru => "ru",
        }
    }
}

impl fmt::Display for Language {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Language {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Language::ALL
            .into_iter()
            .find(|l| l.as_str() == s)
            .ok_or_else(|| format!("lingua sconosciuta: {s:?}"))
    }
}

/// Finitura della carta.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Finish {
    NonFoil,
    Foil,
}

impl Finish {
    pub fn from_foil(foil: bool) -> Self {
        if foil { Finish::Foil } else { Finish::NonFoil }
    }

    pub fn is_foil(self) -> bool {
        matches!(self, Finish::Foil)
    }
}

/// Edizione (rilevante per Yu-Gi-Oh!).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Edition {
    First,
    NotFirst,
}

impl Edition {
    pub fn from_first(first: bool) -> Self {
        if first {
            Edition::First
        } else {
            Edition::NotFirst
        }
    }

    pub fn is_first(self) -> bool {
        matches!(self, Edition::First)
    }
}

/// Valuta del prezzo di partenza.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Currency {
    #[serde(rename = "EUR")]
    Eur,
    #[serde(rename = "USD")]
    Usd,
}

impl fmt::Display for Currency {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Currency::Eur => "EUR",
            Currency::Usd => "USD",
        })
    }
}

impl FromStr for Currency {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_ascii_uppercase().as_str() {
            "EUR" => Ok(Currency::Eur),
            "USD" => Ok(Currency::Usd),
            _ => Err(format!("valuta sconosciuta: {s:?} (ammesse: EUR, USD)")),
        }
    }
}

/// Tipo di lista in Sorted.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ListType {
    Folder,
    Deck,
    Other(String),
}

impl ListType {
    pub fn parse(s: &str) -> Self {
        match s.trim() {
            "Folder" => ListType::Folder,
            "Deck" => ListType::Deck,
            other => ListType::Other(other.to_string()),
        }
    }
}

impl fmt::Display for ListType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ListType::Folder => f.write_str("Folder"),
            ListType::Deck => f.write_str("Deck"),
            ListType::Other(s) => f.write_str(s),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_roundtrip() {
        for l in Language::ALL {
            assert_eq!(l.as_str().parse::<Language>(), Ok(l));
        }
        assert!("xx".parse::<Language>().is_err());
    }

    #[test]
    fn currency_parse() {
        assert_eq!("eur".parse::<Currency>(), Ok(Currency::Eur));
        assert!("GBP".parse::<Currency>().is_err());
    }
}
