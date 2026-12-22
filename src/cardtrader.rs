//! Accesso in sola lettura all'API di CardTrader (solo richieste GET).
//!
//! Il token non viene mai scritto in file, log o messaggi di errore.

use serde::Deserialize;
use serde::de::DeserializeOwned;
use thiserror::Error;

use crate::setmap::Expansion;

pub const BASE_URL: &str = "https://api.cardtrader.com/api/v2";
pub const TOKEN_ENV: &str = "CARDTRADER_TOKEN";

#[derive(Debug, Error)]
pub enum ApiError {
    #[error("variabile d'ambiente {TOKEN_ENV} mancante o vuota")]
    MissingToken,
    #[error("richiesta GET {endpoint} fallita: {detail}")]
    Http { endpoint: String, detail: String },
    #[error("risposta di GET {endpoint} non riconosciuta: {detail}")]
    Decode { endpoint: String, detail: String },
}

/// Token letto dall'ambiente. `Debug` non ne mostra il valore.
pub struct Token(String);

impl std::fmt::Debug for Token {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Token(***)")
    }
}

impl Token {
    pub fn from_env() -> Result<Self, ApiError> {
        match std::env::var(TOKEN_ENV) {
            Ok(t) if !t.trim().is_empty() => Ok(Token(t.trim().to_string())),
            _ => Err(ApiError::MissingToken),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Game {
    pub id: u64,
    pub name: String,
    #[serde(default)]
    pub display_name: String,
}

/// Accetta sia un array JSON sia un oggetto `{"array": [...]}`.
pub fn decode_list<T: DeserializeOwned>(value: serde_json::Value) -> Result<Vec<T>, String> {
    let list = match value {
        serde_json::Value::Object(mut m) => m
            .remove("array")
            .ok_or_else(|| "oggetto senza campo \"array\"".to_string())?,
        v => v,
    };
    serde_json::from_value(list).map_err(|e| e.to_string())
}

fn get_list<T: DeserializeOwned>(token: &Token, endpoint: &str) -> Result<Vec<T>, ApiError> {
    let url = format!("{BASE_URL}{endpoint}");
    let mut resp = ureq::get(&url)
        .header("Authorization", &format!("Bearer {}", token.0))
        .header("Accept", "application/json")
        .call()
        .map_err(|e| ApiError::Http {
            endpoint: endpoint.to_string(),
            detail: describe(&e),
        })?;
    let value: serde_json::Value = resp.body_mut().read_json().map_err(|e| ApiError::Decode {
        endpoint: endpoint.to_string(),
        detail: describe(&e),
    })?;
    decode_list(value).map_err(|detail| ApiError::Decode {
        endpoint: endpoint.to_string(),
        detail,
    })
}

fn describe(e: &ureq::Error) -> String {
    match e {
        ureq::Error::StatusCode(401) => "HTTP 401: token non valido".to_string(),
        ureq::Error::StatusCode(code) => format!("HTTP {code}"),
        other => other.to_string(),
    }
}

pub fn fetch_games(token: &Token) -> Result<Vec<Game>, ApiError> {
    get_list(token, "/games")
}

pub fn fetch_expansions(token: &Token) -> Result<Vec<Expansion>, ApiError> {
    get_list(token, "/expansions")
}

/// Trova il gioco CardTrader per nome (o nome visualizzato), ignorando maiuscole.
pub fn find_game<'a>(games: &'a [Game], name: &str) -> Option<&'a Game> {
    let n = name.trim();
    games
        .iter()
        .find(|g| g.name.eq_ignore_ascii_case(n) || g.display_name.eq_ignore_ascii_case(n))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_both_shapes() {
        let a: Vec<Game> = decode_list(
            serde_json::json!([{"id": 1, "name": "Magic", "display_name": "Magic: the Gathering"}]),
        )
        .unwrap();
        let b: Vec<Game> =
            decode_list(serde_json::json!({"array": [{"id": 4, "name": "Yu-Gi-Oh!"}]})).unwrap();
        assert_eq!(a[0].id, 1);
        assert_eq!(b[0].name, "Yu-Gi-Oh!");
        assert_eq!(find_game(&a, "magic").map(|g| g.id), Some(1));
        assert_eq!(find_game(&a, "Magic: the Gathering").map(|g| g.id), Some(1));
    }

    #[test]
    fn token_debug_is_hidden() {
        let t = Token("segreto".to_string());
        assert_eq!(format!("{t:?}"), "Token(***)");
    }
}
