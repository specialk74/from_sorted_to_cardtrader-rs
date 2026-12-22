//! Lettura del CSV esportato da Sorted: TCG Collection Manager.
//!
//! Gestisce il BOM UTF-8 e la riga iniziale `"sep=,"` (che indica anche il
//! separatore), legge le colonne per nome e conserva i numeri di riga del file
//! originale.

use std::collections::HashMap;
use std::path::Path;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum InputError {
    #[error("impossibile leggere {path}: {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("intestazione CSV non leggibile: {0}")]
    Header(#[source] csv::Error),
    #[error("colonne obbligatorie mancanti nell'intestazione: {0}")]
    MissingColumns(String),
    #[error("nessuna colonna \"Current Price (...)\" nell'intestazione")]
    MissingPriceColumn,
    #[error("il file è vuoto")]
    Empty,
}

/// Una riga di Sorted, con i campi rilevanti come testo grezzo.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SortedRow {
    /// Numero di riga nel file originale (1 = prima riga del file).
    pub line: u64,
    pub list_type: String,
    pub list_name: String,
    pub collection: String,
    pub quantity: String,
    pub card_name: String,
    pub set_code: String,
    pub set_name: String,
    pub card_number: String,
    pub condition: String,
    pub printing: String,
    pub language: String,
    pub current_price: String,
}

/// Una riga che non è stato possibile leggere come record CSV.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnreadableRow {
    pub line: u64,
    pub reason: String,
}

#[derive(Debug, Clone)]
pub struct SortedFile {
    pub rows: Vec<SortedRow>,
    pub unreadable: Vec<UnreadableRow>,
    /// Nome completo della colonna prezzo, es. `Current Price (tcgplayer_marketsellprice)`.
    pub price_column: String,
    /// Fonte del prezzo, es. `tcgplayer` o `cardmarket`.
    pub price_source: Option<String>,
}

const REQUIRED: [&str; 11] = [
    "List Type",
    "List Name",
    "Collection",
    "Quantity",
    "Card Name",
    "Set Code",
    "Set Name",
    "Card Number",
    "Condition",
    "Printing",
    "Language",
];

const PRICE_PREFIX: &str = "Current Price";

pub fn read_path(path: &Path) -> Result<SortedFile, InputError> {
    let bytes = std::fs::read(path).map_err(|source| InputError::Io {
        path: path.display().to_string(),
        source,
    })?;
    parse_bytes(&bytes)
}

/// Rimuove BOM e riga `sep=`; restituisce contenuto, righe saltate e separatore.
fn preprocess(bytes: &[u8]) -> (&[u8], u64, u8) {
    let mut content = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let mut skipped = 0;
    let mut delimiter = b',';

    let first_line_end = content.iter().position(|&b| b == b'\n');
    let first_line = match first_line_end {
        Some(i) => &content[..i],
        None => content,
    };
    let trimmed = trim_ascii(first_line);
    let unquoted = trimmed
        .strip_prefix(b"\"")
        .and_then(|s| s.strip_suffix(b"\""))
        .unwrap_or(trimmed);
    if let Some(rest) = unquoted.strip_prefix(b"sep=") {
        if let Some(&d) = rest.first() {
            delimiter = d;
        }
        content = match first_line_end {
            Some(i) => &content[i + 1..],
            None => &[],
        };
        skipped = 1;
    }
    (content, skipped, delimiter)
}

fn trim_ascii(s: &[u8]) -> &[u8] {
    let start = s
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .unwrap_or(s.len());
    let end = s
        .iter()
        .rposition(|b| !b.is_ascii_whitespace())
        .map_or(start, |i| i + 1);
    &s[start..end]
}

/// Estrae la fonte da `Current Price (tcgplayer_marketsellprice)` -> `tcgplayer`.
pub fn price_source_of(column: &str) -> Option<String> {
    let open = column.find('(')?;
    let close = column[open..].find(')')? + open;
    let inner = column[open + 1..close].trim();
    let source = inner.split('_').next().unwrap_or(inner).trim();
    if source.is_empty() {
        None
    } else {
        Some(source.to_ascii_lowercase())
    }
}

pub fn parse_bytes(bytes: &[u8]) -> Result<SortedFile, InputError> {
    let (content, offset, delimiter) = preprocess(bytes);
    if trim_ascii(content).is_empty() {
        return Err(InputError::Empty);
    }

    let mut reader = csv::ReaderBuilder::new()
        .delimiter(delimiter)
        .flexible(true)
        .from_reader(content);

    let headers = reader.headers().map_err(InputError::Header)?.clone();
    let index: HashMap<String, usize> = headers
        .iter()
        .enumerate()
        .map(|(i, h)| (h.trim().to_string(), i))
        .collect();

    let missing: Vec<&str> = REQUIRED
        .iter()
        .copied()
        .filter(|c| !index.contains_key(*c))
        .collect();
    if !missing.is_empty() {
        return Err(InputError::MissingColumns(missing.join(", ")));
    }

    let (price_idx, price_column) = headers
        .iter()
        .enumerate()
        .find(|(_, h)| h.trim().starts_with(PRICE_PREFIX))
        .map(|(i, h)| (i, h.trim().to_string()))
        .ok_or(InputError::MissingPriceColumn)?;
    let price_source = price_source_of(&price_column);

    let col = |name: &str| index.get(name).copied();
    let idx = Indices {
        list_type: col("List Type"),
        list_name: col("List Name"),
        collection: col("Collection"),
        quantity: col("Quantity"),
        card_name: col("Card Name"),
        set_code: col("Set Code"),
        set_name: col("Set Name"),
        card_number: col("Card Number"),
        condition: col("Condition"),
        printing: col("Printing"),
        language: col("Language"),
        price: Some(price_idx),
    };

    let n_headers = headers.len();
    let lines = LineIndex::new(content);
    let mut rows = Vec::new();
    let mut unreadable = Vec::new();

    for result in reader.records() {
        match result {
            Ok(record) => {
                let line = lines.line_of(record.position()) + offset;
                if record.iter().all(|f| f.trim().is_empty()) {
                    // Riga vuota: il lettore csv di norma le salta già.
                    continue;
                }
                if record.len() != n_headers {
                    unreadable.push(UnreadableRow {
                        line,
                        reason: format!(
                            "numero di colonne errato: {} invece di {}",
                            record.len(),
                            n_headers
                        ),
                    });
                    continue;
                }
                let get = |i: Option<usize>| {
                    i.and_then(|i| record.get(i))
                        .map(|s| s.trim().to_string())
                        .unwrap_or_default()
                };
                rows.push(SortedRow {
                    line,
                    list_type: get(idx.list_type),
                    list_name: get(idx.list_name),
                    collection: get(idx.collection),
                    quantity: get(idx.quantity),
                    card_name: get(idx.card_name),
                    set_code: get(idx.set_code),
                    set_name: get(idx.set_name),
                    card_number: get(idx.card_number),
                    condition: get(idx.condition),
                    printing: get(idx.printing),
                    language: get(idx.language),
                    current_price: get(idx.price),
                });
            }
            Err(e) => {
                let line = lines.line_of(e.position()) + offset;
                unreadable.push(UnreadableRow {
                    line,
                    reason: format!("riga CSV non leggibile: {e}"),
                });
            }
        }
    }

    Ok(SortedFile {
        rows,
        unreadable,
        price_column,
        price_source,
    })
}

/// Calcola i numeri di riga dagli offset in byte: il contatore di righe del
/// crate `csv` è in ritardo di una riga con i fine riga CRLF.
struct LineIndex<'a> {
    content: &'a [u8],
    newlines: Vec<usize>,
}

impl<'a> LineIndex<'a> {
    fn new(content: &'a [u8]) -> Self {
        let newlines = content
            .iter()
            .enumerate()
            .filter(|(_, b)| **b == b'\n')
            .map(|(i, _)| i)
            .collect();
        Self { content, newlines }
    }

    /// Riga (da 1) in cui inizia il record, nel contenuto passato al lettore.
    fn line_of(&self, pos: Option<&csv::Position>) -> u64 {
        let Some(pos) = pos else { return 0 };
        let mut byte = usize::try_from(pos.byte()).unwrap_or(usize::MAX);
        while self
            .content
            .get(byte)
            .is_some_and(|b| *b == b'\r' || *b == b'\n')
        {
            byte += 1;
        }
        let before = self.newlines.partition_point(|&i| i < byte);
        u64::try_from(before).unwrap_or(u64::MAX).saturating_add(1)
    }
}

struct Indices {
    list_type: Option<usize>,
    list_name: Option<usize>,
    collection: Option<usize>,
    quantity: Option<usize>,
    card_name: Option<usize>,
    set_code: Option<usize>,
    set_name: Option<usize>,
    card_number: Option<usize>,
    condition: Option<usize>,
    printing: Option<usize>,
    language: Option<usize>,
    price: Option<usize>,
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADER: &str = "List Type,List Name,Collection,Format,Board,Quantity,Card Name,Set Code,Set Name,Card Number,Condition,Printing,Rarity,Language,Price Bought,Date Bought,Parent List Type,Parent List Name,Current Price (tcgplayer_marketsellprice),List Cover Image,Parent List Cover Image";

    fn row(name: &str) -> String {
        format!(
            "Folder,Bulk,mtg,,,1,{name},ABC,Set,12,NearMint,Normal,Common,en,0.10,2024-01-01,,,1.00,,"
        )
    }

    #[test]
    fn sep_line_is_skipped_and_lines_match_original() {
        let text = format!("\"sep=,\"\n{HEADER}\n{}\n{}\n", row("A"), row("B"));
        let f = parse_bytes(text.as_bytes()).unwrap();
        assert_eq!(f.rows.len(), 2);
        assert_eq!(f.rows[0].line, 3);
        assert_eq!(f.rows[1].line, 4);
        assert_eq!(f.rows[0].card_name, "A");
        assert_eq!(f.price_source.as_deref(), Some("tcgplayer"));
    }

    #[test]
    fn without_sep_line() {
        let text = format!("{HEADER}\n{}\n", row("A"));
        let f = parse_bytes(text.as_bytes()).unwrap();
        assert_eq!(f.rows[0].line, 2);
    }

    #[test]
    fn bom_and_crlf() {
        let text = format!("\u{feff}\"sep=,\"\r\n{HEADER}\r\n{}\r\n", row("A"));
        let f = parse_bytes(text.as_bytes()).unwrap();
        assert_eq!(f.rows.len(), 1);
        assert_eq!(f.rows[0].line, 3);
        assert_eq!(f.rows[0].list_type, "Folder");
    }

    #[test]
    fn bom_without_sep() {
        let text = format!("\u{feff}{HEADER}\n{}\n", row("A"));
        let f = parse_bytes(text.as_bytes()).unwrap();
        assert_eq!(f.rows[0].list_type, "Folder");
    }

    #[test]
    fn semicolon_separator_from_sep_line() {
        let text = format!(
            "sep=;\n{}\n{}\n",
            HEADER.replace(',', ";"),
            row("A").replace(',', ";")
        );
        let f = parse_bytes(text.as_bytes()).unwrap();
        assert_eq!(f.rows[0].card_name, "A");
    }

    #[test]
    fn commas_and_quotes_in_names() {
        let text = format!("{HEADER}\n{}\n", row("\"Ahrima, the Wicked Warden\""));
        let f = parse_bytes(text.as_bytes()).unwrap();
        assert_eq!(f.rows[0].card_name, "Ahrima, the Wicked Warden");
    }

    #[test]
    fn wrong_column_count_is_reported_with_line() {
        let text = format!("\"sep=,\"\n{HEADER}\n{}\nFolder,Bulk,mtg\n", row("A"));
        let f = parse_bytes(text.as_bytes()).unwrap();
        assert_eq!(f.rows.len(), 1);
        assert_eq!(f.unreadable.len(), 1);
        assert_eq!(f.unreadable[0].line, 4);
    }

    #[test]
    fn missing_columns_is_an_error() {
        let err = parse_bytes(b"Card Name,Quantity\nA,1\n").unwrap_err();
        assert!(matches!(err, InputError::MissingColumns(_)));
    }

    #[test]
    fn price_source() {
        assert_eq!(
            price_source_of("Current Price (cardmarket_trendsellprice)").as_deref(),
            Some("cardmarket")
        );
        assert_eq!(price_source_of("Current Price"), None);
    }
}
