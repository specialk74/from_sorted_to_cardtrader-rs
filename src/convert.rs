//! Conversione delle righe di Sorted in righe CardTrader, un insieme per gioco.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;
use std::str::FromStr;

use rust_decimal::prelude::ToPrimitive;
use rust_decimal::{Decimal, RoundingStrategy};
use thiserror::Error;

use crate::config::Config;
use crate::model::{Condition, Currency, Edition, Finish, Language, ListType};
use crate::setmap::SetMap;
use crate::sorted::{SortedFile, SortedRow};

/// Errori che impediscono l'intera conversione (non le singole righe).
#[derive(Debug, Error, PartialEq, Eq)]
pub enum ConvertError {
    #[error(
        "i prezzi del file sono in USD (colonna \"{column}\"): indica il cambio con --usd-eur, lo strumento non ne inventa uno"
    )]
    MissingUsdEur { column: String },
    #[error(
        "valuta della colonna \"{column}\" sconosciuta: aggiungi la fonte a [price_sources] in config.toml oppure usa --price-currency EUR|USD"
    )]
    UnknownPriceCurrency { column: String },
    #[error("{0} deve essere maggiore di zero")]
    NonPositive(&'static str),
    #[error("{0} non può essere negativo")]
    Negative(&'static str),
}

#[derive(Debug, Clone)]
pub struct ConvertOptions {
    pub include_decks: bool,
    pub lists: Vec<String>,
    pub default_language: Option<Language>,
    pub usd_eur: Option<Decimal>,
    pub multiplier: Decimal,
    pub min_price: Decimal,
    pub collector_number: bool,
    pub first_edition: bool,
    pub price_currency: Option<Currency>,
}

impl Default for ConvertOptions {
    fn default() -> Self {
        Self {
            include_decks: false,
            lists: Vec::new(),
            default_language: None,
            usd_eur: None,
            multiplier: Decimal::ONE,
            min_price: Decimal::new(1, 2),
            collector_number: true,
            first_edition: true,
            price_currency: None,
        }
    }
}

/// Motivo per cui una riga è stata scartata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RejectReason {
    Unreadable(String),
    InvalidQuantity(String),
    UnknownGame(String),
    MissingName,
    MissingSetCode,
    UnknownCondition(String),
    MissingLanguage,
    UnknownLanguage(String),
    UnknownPrinting(String),
    MissingPrice,
    ZeroPrice,
    InvalidPrice(String),
    PriceOverflow,
}

impl RejectReason {
    /// Categoria breve, per raggruppare il riepilogo.
    pub fn category(&self) -> &'static str {
        match self {
            RejectReason::Unreadable(_) => "riga non leggibile",
            RejectReason::InvalidQuantity(_) => "quantità non valida",
            RejectReason::UnknownGame(_) => "gioco sconosciuto",
            RejectReason::MissingName => "nome mancante",
            RejectReason::MissingSetCode => "codice set mancante",
            RejectReason::UnknownCondition(_) => "condizione sconosciuta",
            RejectReason::MissingLanguage => "lingua mancante",
            RejectReason::UnknownLanguage(_) => "lingua sconosciuta",
            RejectReason::UnknownPrinting(_) => "printing sconosciuto",
            RejectReason::MissingPrice => "prezzo mancante",
            RejectReason::ZeroPrice => "prezzo zero",
            RejectReason::InvalidPrice(_) => "prezzo non valido",
            RejectReason::PriceOverflow => "prezzo fuori scala",
        }
    }
}

impl fmt::Display for RejectReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RejectReason::Unreadable(d) => write!(f, "{d}"),
            RejectReason::InvalidQuantity(v) => write!(f, "quantità non valida: {v:?}"),
            RejectReason::UnknownGame(v) => {
                write!(f, "gioco (Collection) {v:?} non configurato in config.toml")
            }
            RejectReason::MissingName => write!(f, "Card Name vuoto"),
            RejectReason::MissingSetCode => write!(f, "Set Code vuoto"),
            RejectReason::UnknownCondition(v) => write!(f, "condizione {v:?} non in config.toml"),
            RejectReason::MissingLanguage => {
                write!(f, "Language vuota e --default-language non indicato")
            }
            RejectReason::UnknownLanguage(v) => write!(f, "lingua {v:?} non riconosciuta"),
            RejectReason::UnknownPrinting(v) => {
                write!(f, "Printing {v:?} non configurato per questo gioco")
            }
            RejectReason::MissingPrice => write!(f, "Current Price vuoto"),
            RejectReason::ZeroPrice => write!(f, "Current Price pari a zero"),
            RejectReason::InvalidPrice(v) => write!(f, "Current Price non valido: {v:?}"),
            RejectReason::PriceOverflow => write!(f, "prezzo calcolato fuori scala"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rejected {
    pub line: u64,
    /// 0 se la quantità non era leggibile.
    pub quantity: u64,
    pub game: String,
    pub card_name: String,
    pub set_code: String,
    pub reason: RejectReason,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExcludeReason {
    ListTypeNotSelected(String),
    ListNotSelected(String),
}

impl fmt::Display for ExcludeReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ExcludeReason::ListTypeNotSelected(t) => write!(
                f,
                "lista di tipo {t:?} non esportata (vedi --include-decks / --list)"
            ),
            ExcludeReason::ListNotSelected(n) => {
                write!(f, "lista {n:?} non selezionata con --list")
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Excluded {
    pub line: u64,
    pub quantity: u64,
    pub list_type: String,
    pub list_name: String,
    pub card_name: String,
    pub reason: ExcludeReason,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum WarningKind {
    /// Trattamento/edizione esportato ma forse stampa distinta su CardTrader.
    PrintingReview,
    /// Senza collector_number la carta è ambigua.
    Ambiguous,
    /// Codice set non verificato con check-sets.
    UnverifiedSet,
}

impl fmt::Display for WarningKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            WarningKind::PrintingReview => "printing da verificare",
            WarningKind::Ambiguous => "carta ambigua senza collector_number",
            WarningKind::UnverifiedSet => "set non verificato",
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Warning {
    pub kind: WarningKind,
    pub game: String,
    pub lines: Vec<u64>,
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Column {
    Name,
    ExpansionCode,
    CollectorNumber,
    Quantity,
    Condition,
    Language,
    Foil,
    FirstEdition,
    PriceCents,
    UserDataField,
}

impl Column {
    pub fn as_str(self) -> &'static str {
        match self {
            Column::Name => "name",
            Column::ExpansionCode => "expansion_code",
            Column::CollectorNumber => "collector_number",
            Column::Quantity => "quantity",
            Column::Condition => "condition",
            Column::Language => "language",
            Column::Foil => "foil",
            Column::FirstEdition => "first_edition",
            Column::PriceCents => "price_cents",
            Column::UserDataField => "user_data_field",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutputRow {
    pub name: String,
    pub expansion_code: String,
    pub collector_number: String,
    pub quantity: u64,
    pub condition: Condition,
    pub language: Language,
    pub finish: Finish,
    pub edition: Edition,
    pub price_cents: i64,
    pub user_data_field: String,
    pub source_lines: Vec<u64>,
}

impl OutputRow {
    pub fn field(&self, column: Column) -> String {
        match column {
            Column::Name => self.name.clone(),
            Column::ExpansionCode => self.expansion_code.clone(),
            Column::CollectorNumber => self.collector_number.clone(),
            Column::Quantity => self.quantity.to_string(),
            Column::Condition => self.condition.to_string(),
            Column::Language => self.language.to_string(),
            Column::Foil => self.finish.is_foil().to_string(),
            Column::FirstEdition => self.edition.is_first().to_string(),
            Column::PriceCents => self.price_cents.to_string(),
            Column::UserDataField => self.user_data_field.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameOutput {
    pub game: String,
    pub file_name: String,
    pub columns: Vec<Column>,
    pub rows: Vec<OutputRow>,
    /// Righe di Sorted confluite in questo file.
    pub source_rows: usize,
}

impl GameOutput {
    pub fn column_names(&self) -> String {
        self.columns
            .iter()
            .map(|c| c.as_str())
            .collect::<Vec<_>>()
            .join("|")
    }

    pub fn total_quantity(&self) -> u64 {
        self.rows.iter().map(|r| r.quantity).sum()
    }

    /// Valore totale in centesimi di euro.
    pub fn total_value_cents(&self) -> i128 {
        self.rows
            .iter()
            .map(|r| i128::from(r.price_cents) * i128::from(r.quantity))
            .sum()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conversion {
    pub games: Vec<GameOutput>,
    pub rejected: Vec<Rejected>,
    pub excluded: Vec<Excluded>,
    pub warnings: Vec<Warning>,
    pub rows_read: usize,
    pub quantity_read: u64,
    pub currency: Currency,
    pub price_column: String,
}

impl Conversion {
    pub fn quantity_exported(&self) -> u64 {
        self.games.iter().map(GameOutput::total_quantity).sum()
    }

    pub fn quantity_rejected(&self) -> u64 {
        self.rejected.iter().map(|r| r.quantity).sum()
    }

    pub fn quantity_excluded(&self) -> u64 {
        self.excluded.iter().map(|r| r.quantity).sum()
    }

    pub fn rows_exported(&self) -> usize {
        self.games.iter().map(|g| g.source_rows).sum()
    }

    /// lette = esportate + scartate + escluse (righe e quantità).
    pub fn is_balanced(&self) -> bool {
        self.quantity_read
            == self.quantity_exported() + self.quantity_rejected() + self.quantity_excluded()
            && self.rows_read == self.rows_exported() + self.rejected.len() + self.excluded.len()
    }

    /// Righe e quantità scartate per categoria, in ordine alfabetico.
    pub fn rejected_by_reason(&self) -> BTreeMap<&'static str, (usize, u64)> {
        let mut m: BTreeMap<&'static str, (usize, u64)> = BTreeMap::new();
        for r in &self.rejected {
            let e = m.entry(r.reason.category()).or_default();
            e.0 += 1;
            e.1 += r.quantity;
        }
        m
    }
}

/// Prezzo finale in centesimi: prezzo x cambio x moltiplicatore, minimo
/// `min_price`, arrotondato al centesimo (metà per eccesso) solo alla fine.
pub fn compute_price_cents(
    price: Decimal,
    rate: Decimal,
    multiplier: Decimal,
    min_price: Decimal,
) -> Option<i64> {
    let raw = price.checked_mul(rate)?.checked_mul(multiplier)?;
    let floored = if raw < min_price { min_price } else { raw };
    floored
        .checked_mul(Decimal::ONE_HUNDRED)?
        .round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero)
        .to_i64()
}

fn parse_price(raw: &str) -> Result<Decimal, RejectReason> {
    let s = raw.trim();
    if s.is_empty() {
        return Err(RejectReason::MissingPrice);
    }
    let d = Decimal::from_str(s).map_err(|_| RejectReason::InvalidPrice(s.to_string()))?;
    if d.is_sign_negative() && !d.is_zero() {
        return Err(RejectReason::InvalidPrice(s.to_string()));
    }
    if d.is_zero() {
        return Err(RejectReason::ZeroPrice);
    }
    Ok(d)
}

fn parse_quantity(raw: &str) -> Option<u64> {
    raw.trim().parse::<u64>().ok().filter(|&q| q > 0)
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct MergeKey {
    name: String,
    expansion_code: String,
    collector_number: String,
    condition: Condition,
    language: Language,
    finish: Finish,
    edition: Edition,
    price_cents: i64,
}

#[derive(Default)]
struct GameAccumulator {
    rows: Vec<OutputRow>,
    lists: Vec<BTreeSet<String>>,
    index: HashMap<MergeKey, usize>,
    source_rows: usize,
    /// (nome, set) -> numeri di collezione distinti e righe, per le ambiguità.
    numbers: BTreeMap<(String, String), (BTreeSet<String>, Vec<u64>)>,
}

/// Esito della validazione di una singola riga.
struct Valid {
    game: String,
    row: OutputRow,
    list_name: String,
    review: Option<String>,
    set_key: String,
    set_mapped: bool,
}

fn rate_for(currency: Currency, opts: &ConvertOptions) -> Decimal {
    match currency {
        Currency::Eur => Decimal::ONE,
        Currency::Usd => opts.usd_eur.unwrap_or(Decimal::ZERO),
    }
}

fn validate(
    r: &SortedRow,
    quantity: u64,
    config: &Config,
    set_map: Option<&SetMap>,
    opts: &ConvertOptions,
    rate: Decimal,
) -> Result<Valid, RejectReason> {
    let game = r.collection.trim().to_lowercase();
    let gcfg = config
        .games
        .get(&game)
        .ok_or_else(|| RejectReason::UnknownGame(r.collection.clone()))?;
    if r.card_name.trim().is_empty() {
        return Err(RejectReason::MissingName);
    }
    if r.set_code.trim().is_empty() {
        return Err(RejectReason::MissingSetCode);
    }
    let condition = config
        .condition(&r.condition)
        .ok_or_else(|| RejectReason::UnknownCondition(r.condition.clone()))?;
    let language = if r.language.trim().is_empty() {
        opts.default_language.ok_or(RejectReason::MissingLanguage)?
    } else {
        config
            .language(&r.language)
            .ok_or_else(|| RejectReason::UnknownLanguage(r.language.clone()))?
    };
    let printing = gcfg
        .printing(&r.printing)
        .ok_or_else(|| RejectReason::UnknownPrinting(r.printing.clone()))?;
    let price = parse_price(&r.current_price)?;
    let price_cents = compute_price_cents(price, rate, opts.multiplier, opts.min_price)
        .ok_or(RejectReason::PriceOverflow)?;
    if price_cents <= 0 {
        return Err(RejectReason::ZeroPrice);
    }

    let mapped = set_map.and_then(|m| m.usable_code(&game, &r.set_code));
    let expansion_code = match mapped {
        Some(code) => code.to_string(),
        None => gcfg.expansion_code_case.apply(r.set_code.trim()),
    };

    let review = printing
        .review
        .then(|| format!("Printing {:?}", r.printing.trim()));

    Ok(Valid {
        game,
        list_name: r.list_name.trim().to_string(),
        review,
        set_key: r.set_code.trim().to_uppercase(),
        set_mapped: mapped.is_some(),
        row: OutputRow {
            name: r.card_name.trim().to_string(),
            expansion_code,
            collector_number: r.card_number.trim().to_string(),
            quantity,
            condition,
            language,
            finish: printing.finish,
            edition: printing.edition,
            price_cents,
            user_data_field: String::new(),
            source_lines: vec![r.line],
        },
    })
}

fn exclusion(r: &SortedRow, opts: &ConvertOptions) -> Option<ExcludeReason> {
    let lt = ListType::parse(&r.list_type);
    if let ListType::Other(t) = &lt {
        return Some(ExcludeReason::ListTypeNotSelected(t.clone()));
    }
    if !opts.lists.is_empty() {
        let name = r.list_name.trim();
        let selected = opts.lists.iter().any(|l| l.trim() == name);
        return (!selected).then(|| ExcludeReason::ListNotSelected(name.to_string()));
    }
    match lt {
        ListType::Folder => None,
        ListType::Deck if opts.include_decks => None,
        other => Some(ExcludeReason::ListTypeNotSelected(other.to_string())),
    }
}

/// Converte un file Sorted già letto.
pub fn convert(
    file: &SortedFile,
    config: &Config,
    set_map: Option<&SetMap>,
    opts: &ConvertOptions,
) -> Result<Conversion, ConvertError> {
    if opts.multiplier <= Decimal::ZERO {
        return Err(ConvertError::NonPositive("--multiplier"));
    }
    if opts.min_price.is_sign_negative() && !opts.min_price.is_zero() {
        return Err(ConvertError::Negative("--min-price"));
    }
    if opts.usd_eur.is_some_and(|r| r <= Decimal::ZERO) {
        return Err(ConvertError::NonPositive("--usd-eur"));
    }

    let currency = match opts.price_currency {
        Some(c) => c,
        None => file
            .price_source
            .as_deref()
            .and_then(|s| config.price_currency(s))
            .ok_or_else(|| ConvertError::UnknownPriceCurrency {
                column: file.price_column.clone(),
            })?,
    };
    if currency == Currency::Usd && opts.usd_eur.is_none() {
        return Err(ConvertError::MissingUsdEur {
            column: file.price_column.clone(),
        });
    }
    let rate = rate_for(currency, opts);

    let mut rejected: Vec<Rejected> = file
        .unreadable
        .iter()
        .map(|u| Rejected {
            line: u.line,
            quantity: 0,
            game: String::new(),
            card_name: String::new(),
            set_code: String::new(),
            reason: RejectReason::Unreadable(u.reason.clone()),
        })
        .collect();
    let mut excluded = Vec::new();
    let mut warnings = Vec::new();
    let mut quantity_read: u64 = 0;
    let mut games: BTreeMap<String, GameAccumulator> = BTreeMap::new();
    // (gioco, trattamento) -> righe
    let mut reviews: BTreeMap<(String, String), Vec<u64>> = BTreeMap::new();
    // (gioco, set) -> righe
    let mut unverified: BTreeMap<(String, String), Vec<u64>> = BTreeMap::new();

    for r in &file.rows {
        let reject = |quantity, reason| Rejected {
            line: r.line,
            quantity,
            game: r.collection.clone(),
            card_name: r.card_name.clone(),
            set_code: r.set_code.clone(),
            reason,
        };
        let Some(quantity) = parse_quantity(&r.quantity) else {
            rejected.push(reject(0, RejectReason::InvalidQuantity(r.quantity.clone())));
            continue;
        };
        quantity_read += quantity;

        if let Some(reason) = exclusion(r, opts) {
            excluded.push(Excluded {
                line: r.line,
                quantity,
                list_type: r.list_type.clone(),
                list_name: r.list_name.clone(),
                card_name: r.card_name.clone(),
                reason,
            });
            continue;
        }

        let v = match validate(r, quantity, config, set_map, opts, rate) {
            Ok(v) => v,
            Err(reason) => {
                rejected.push(reject(quantity, reason));
                continue;
            }
        };

        if let Some(t) = v.review {
            reviews.entry((v.game.clone(), t)).or_default().push(r.line);
        }
        if !v.set_mapped {
            unverified
                .entry((v.game.clone(), v.set_key.clone()))
                .or_default()
                .push(r.line);
        }

        let acc = games.entry(v.game.clone()).or_default();
        acc.source_rows += 1;
        let amb = acc
            .numbers
            .entry((v.row.name.to_lowercase(), v.row.expansion_code.clone()))
            .or_default();
        amb.0.insert(v.row.collector_number.clone());
        amb.1.push(r.line);

        let key = MergeKey {
            name: v.row.name.clone(),
            expansion_code: v.row.expansion_code.clone(),
            collector_number: if opts.collector_number {
                v.row.collector_number.clone()
            } else {
                String::new()
            },
            condition: v.row.condition,
            language: v.row.language,
            finish: v.row.finish,
            edition: if opts.first_edition {
                v.row.edition
            } else {
                Edition::NotFirst
            },
            price_cents: v.row.price_cents,
        };
        match acc.index.get(&key) {
            Some(&i) => {
                if let (Some(row), Some(lists)) = (acc.rows.get_mut(i), acc.lists.get_mut(i)) {
                    row.quantity += quantity;
                    row.source_lines.push(r.line);
                    lists.insert(v.list_name);
                }
            }
            None => {
                acc.index.insert(key, acc.rows.len());
                acc.rows.push(v.row);
                acc.lists.push(BTreeSet::from([v.list_name]));
            }
        }
    }

    for ((game, what), lines) in reviews {
        warnings.push(Warning {
            kind: WarningKind::PrintingReview,
            message: format!(
                "{what}: esportato, ma su CardTrader potrebbe essere una stampa distinta"
            ),
            game,
            lines,
        });
    }

    let mut outputs = Vec::new();
    for (game, mut acc) in games {
        let Some(gcfg) = config.games.get(&game) else {
            continue;
        };
        if !opts.collector_number {
            for ((name, set), (numbers, lines)) in &acc.numbers {
                if numbers.len() > 1 {
                    let list: Vec<&str> = numbers.iter().map(String::as_str).collect();
                    warnings.push(Warning {
                        kind: WarningKind::Ambiguous,
                        game: game.clone(),
                        lines: lines.clone(),
                        message: format!(
                            "{name} [{set}]: numeri di collezione diversi ({}) uniti in un'unica carta",
                            list.join(", ")
                        ),
                    });
                }
            }
        }
        for (row, lists) in acc.rows.iter_mut().zip(&acc.lists) {
            let names: Vec<&str> = lists
                .iter()
                .map(String::as_str)
                .filter(|s| !s.is_empty())
                .collect();
            row.user_data_field = if names.is_empty() {
                String::new()
            } else {
                format!("Sorted: {}", names.join("; "))
            };
        }

        let mut columns = vec![Column::Name, Column::ExpansionCode];
        if opts.collector_number {
            columns.push(Column::CollectorNumber);
        }
        columns.extend([Column::Quantity, Column::Condition, Column::Language]);
        if gcfg.foil_column {
            columns.push(Column::Foil);
        }
        if gcfg.first_edition_column && opts.first_edition {
            columns.push(Column::FirstEdition);
        }
        columns.extend([Column::PriceCents, Column::UserDataField]);

        outputs.push(GameOutput {
            file_name: gcfg.output_file.clone(),
            game,
            columns,
            rows: acc.rows,
            source_rows: acc.source_rows,
        });
    }

    for ((game, set), lines) in unverified {
        warnings.push(Warning {
            kind: WarningKind::UnverifiedSet,
            game,
            lines,
            message: format!("codice set {set} non verificato in set_map.json (usa check-sets)"),
        });
    }

    rejected.sort_by_key(|r| r.line);

    Ok(Conversion {
        games: outputs,
        rejected,
        excluded,
        warnings,
        rows_read: file.rows.len() + file.unreadable.len(),
        quantity_read,
        currency,
        price_column: file.price_column.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> Decimal {
        Decimal::from_str(s).unwrap()
    }

    #[test]
    fn price_rounding_only_at_the_end() {
        // 0.333 * 1.5 = 0.4995 -> 49.95 cent -> 50
        assert_eq!(
            compute_price_cents(d("0.333"), d("1.5"), d("1"), d("0")),
            Some(50)
        );
        // 0.125 -> 12.5 cent -> 13 (metà per eccesso)
        assert_eq!(
            compute_price_cents(d("0.125"), d("1"), d("1"), d("0")),
            Some(13)
        );
        // 0.124 -> 12
        assert_eq!(
            compute_price_cents(d("0.124"), d("1"), d("1"), d("0")),
            Some(12)
        );
        // con cambio e moltiplicatore: 1.10 * 0.92 * 1.1 = 1.1132 -> 111
        assert_eq!(
            compute_price_cents(d("1.10"), d("0.92"), d("1.1"), d("0")),
            Some(111)
        );
    }

    #[test]
    fn price_minimum() {
        assert_eq!(
            compute_price_cents(d("0.02"), d("1"), d("1"), d("0.10")),
            Some(10)
        );
        assert_eq!(
            compute_price_cents(d("0.50"), d("1"), d("1"), d("0.10")),
            Some(50)
        );
    }

    #[test]
    fn price_overflow_is_none() {
        assert_eq!(
            compute_price_cents(Decimal::MAX, d("2"), d("1"), d("0")),
            None
        );
    }

    #[test]
    fn parse_price_values() {
        assert_eq!(parse_price(""), Err(RejectReason::MissingPrice));
        assert_eq!(parse_price("0.00"), Err(RejectReason::ZeroPrice));
        assert!(matches!(
            parse_price("abc"),
            Err(RejectReason::InvalidPrice(_))
        ));
        assert!(matches!(
            parse_price("-1"),
            Err(RejectReason::InvalidPrice(_))
        ));
        assert_eq!(parse_price("1.10"), Ok(d("1.10")));
    }

    #[test]
    fn quantity_values() {
        assert_eq!(parse_quantity("3"), Some(3));
        assert_eq!(parse_quantity("0"), None);
        assert_eq!(parse_quantity("x"), None);
        assert_eq!(parse_quantity("-1"), None);
    }
}
