//! Scrittura dei CSV per CardTrader, dei report e del riepilogo.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use thiserror::Error;

use crate::convert::Conversion;

pub const REJECTED_FILE: &str = "scartate.csv";
pub const EXCLUDED_FILE: &str = "escluse.csv";
pub const WARNINGS_FILE: &str = "avvisi.csv";
pub const SUMMARY_FILE: &str = "riepilogo.txt";

#[derive(Debug, Error)]
pub enum OutputError {
    #[error("questi file esistono già (usa --force per sovrascriverli): {0}")]
    AlreadyExists(String),
    #[error("il file di output {0} coincide con il file di input: rifiutato")]
    WouldOverwriteInput(String),
    #[error("nome di file di output non valido in config.toml: {0:?}")]
    BadFileName(String),
    #[error("errore di scrittura su {path}: {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("errore CSV su {path}: {source}")]
    Csv {
        path: String,
        #[source]
        source: csv::Error,
    },
}

#[derive(Debug, Clone, Copy, Default)]
pub struct WriteOptions {
    pub force: bool,
    /// Scrive una riga di intestazione nei CSV per CardTrader.
    pub header: bool,
}

/// Formatta centesimi come `12.34`.
pub fn format_cents(cents: i128) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    let abs = cents.unsigned_abs();
    format!("{sign}{}.{:02}", abs / 100, abs % 100)
}

fn safe_file_name(name: &str) -> Result<&str, OutputError> {
    let p = Path::new(name);
    let ok = !name.is_empty()
        && p.components().count() == 1
        && p.file_name().is_some_and(|f| f == p.as_os_str());
    if ok {
        Ok(name)
    } else {
        Err(OutputError::BadFileName(name.to_string()))
    }
}

/// Elenco dei file che `write_all` creerebbe.
pub fn planned_files(conv: &Conversion, out_dir: &Path) -> Result<Vec<PathBuf>, OutputError> {
    let mut files = Vec::new();
    for g in &conv.games {
        files.push(out_dir.join(safe_file_name(&g.file_name)?));
    }
    for f in [REJECTED_FILE, EXCLUDED_FILE, WARNINGS_FILE, SUMMARY_FILE] {
        files.push(out_dir.join(f));
    }
    Ok(files)
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(x), Ok(y)) => x == y,
        _ => false,
    }
}

fn open(path: &Path, force: bool) -> Result<File, OutputError> {
    let mut o = OpenOptions::new();
    o.write(true);
    if force {
        o.create(true).truncate(true);
    } else {
        o.create_new(true);
    }
    o.open(path).map_err(|source| OutputError::Io {
        path: path.display().to_string(),
        source,
    })
}

fn csv_writer(path: &Path, force: bool) -> Result<csv::Writer<File>, OutputError> {
    Ok(csv::WriterBuilder::new()
        .terminator(csv::Terminator::CRLF)
        .from_writer(open(path, force)?))
}

fn csv_err(path: &Path) -> impl Fn(csv::Error) -> OutputError + '_ {
    move |source| OutputError::Csv {
        path: path.display().to_string(),
        source,
    }
}

fn io_err(path: &Path) -> impl Fn(std::io::Error) -> OutputError + '_ {
    move |source| OutputError::Io {
        path: path.display().to_string(),
        source,
    }
}

/// Scrive tutti i file. Non sovrascrive nulla senza `force` e non tocca mai
/// il file di input.
pub fn write_all(
    conv: &Conversion,
    input: &Path,
    out_dir: &Path,
    opts: WriteOptions,
) -> Result<Vec<PathBuf>, OutputError> {
    let files = planned_files(conv, out_dir)?;
    for f in &files {
        if same_file(f, input) {
            return Err(OutputError::WouldOverwriteInput(f.display().to_string()));
        }
    }
    if !opts.force {
        let existing: Vec<String> = files
            .iter()
            .filter(|f| f.exists())
            .map(|f| f.display().to_string())
            .collect();
        if !existing.is_empty() {
            return Err(OutputError::AlreadyExists(existing.join(", ")));
        }
    }
    std::fs::create_dir_all(out_dir).map_err(io_err(out_dir))?;

    for g in &conv.games {
        let path = out_dir.join(safe_file_name(&g.file_name)?);
        let mut w = csv_writer(&path, opts.force)?;
        if opts.header {
            w.write_record(g.columns.iter().map(|c| c.as_str()))
                .map_err(csv_err(&path))?;
        }
        for row in &g.rows {
            w.write_record(g.columns.iter().map(|&c| row.field(c)))
                .map_err(csv_err(&path))?;
        }
        w.flush().map_err(io_err(&path))?;
    }

    let path = out_dir.join(REJECTED_FILE);
    let mut w = csv_writer(&path, opts.force)?;
    w.write_record([
        "riga",
        "motivo",
        "dettaglio",
        "quantita",
        "gioco",
        "carta",
        "set",
    ])
    .map_err(csv_err(&path))?;
    for r in &conv.rejected {
        w.write_record([
            r.line.to_string(),
            r.reason.category().to_string(),
            r.reason.to_string(),
            r.quantity.to_string(),
            r.game.clone(),
            r.card_name.clone(),
            r.set_code.clone(),
        ])
        .map_err(csv_err(&path))?;
    }
    w.flush().map_err(io_err(&path))?;

    let path = out_dir.join(EXCLUDED_FILE);
    let mut w = csv_writer(&path, opts.force)?;
    w.write_record(["riga", "motivo", "quantita", "tipo_lista", "lista", "carta"])
        .map_err(csv_err(&path))?;
    for r in &conv.excluded {
        w.write_record([
            r.line.to_string(),
            r.reason.to_string(),
            r.quantity.to_string(),
            r.list_type.clone(),
            r.list_name.clone(),
            r.card_name.clone(),
        ])
        .map_err(csv_err(&path))?;
    }
    w.flush().map_err(io_err(&path))?;

    let path = out_dir.join(WARNINGS_FILE);
    let mut w = csv_writer(&path, opts.force)?;
    w.write_record(["tipo", "gioco", "righe", "messaggio"])
        .map_err(csv_err(&path))?;
    for wn in &conv.warnings {
        let lines: Vec<String> = wn.lines.iter().map(u64::to_string).collect();
        w.write_record([
            wn.kind.to_string(),
            wn.game.clone(),
            lines.join(" "),
            wn.message.clone(),
        ])
        .map_err(csv_err(&path))?;
    }
    w.flush().map_err(io_err(&path))?;

    let path = out_dir.join(SUMMARY_FILE);
    let mut f = open(&path, opts.force)?;
    f.write_all(summary(conv).as_bytes())
        .map_err(io_err(&path))?;

    Ok(files)
}

/// Riepilogo testuale della conversione.
pub fn summary(conv: &Conversion) -> String {
    let mut s = String::new();
    let mut line = |t: String| {
        s.push_str(&t);
        s.push('\n');
    };
    line(format!(
        "Prezzi da: {} (valuta {})",
        conv.price_column, conv.currency
    ));
    line(String::new());
    line(format!(
        "Righe lette:     {:>6}   quantità {:>6}",
        conv.rows_read, conv.quantity_read
    ));
    line(format!(
        "Righe esportate: {:>6}   quantità {:>6}",
        conv.rows_exported(),
        conv.quantity_exported()
    ));
    line(format!(
        "Righe scartate:  {:>6}   quantità {:>6}",
        conv.rejected.len(),
        conv.quantity_rejected()
    ));
    line(format!(
        "Righe escluse:   {:>6}   quantità {:>6}",
        conv.excluded.len(),
        conv.quantity_excluded()
    ));
    line(format!(
        "Quadratura (lette = esportate + scartate + escluse): {}",
        if conv.is_balanced() { "OK" } else { "ERRORE" }
    ));

    let by_reason = conv.rejected_by_reason();
    if !by_reason.is_empty() {
        line(String::new());
        line("Scartate per motivo:".to_string());
        for (reason, (rows, qty)) in by_reason {
            line(format!(
                "  {reason:<24} righe {rows:>4}   quantità {qty:>4}"
            ));
        }
    }

    for g in &conv.games {
        line(String::new());
        line(format!("Gioco {} -> {}", g.game, g.file_name));
        line(format!(
            "  righe Sorted {}, righe CSV {} (dopo l'unione), quantità {}, valore {} EUR",
            g.source_rows,
            g.rows.len(),
            g.total_quantity(),
            format_cents(g.total_value_cents())
        ));
        line(format!("  column_names: {}", g.column_names()));
    }

    if !conv.warnings.is_empty() {
        line(String::new());
        line(format!(
            "Avvisi ({}), dettagli in {WARNINGS_FILE}:",
            conv.warnings.len()
        ));
        let mut counts: std::collections::BTreeMap<String, usize> = Default::default();
        for w in &conv.warnings {
            *counts.entry(w.kind.to_string()).or_default() += 1;
        }
        for (k, n) in counts {
            line(format!("  {k}: {n}"));
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cents_format() {
        assert_eq!(format_cents(0), "0.00");
        assert_eq!(format_cents(5), "0.05");
        assert_eq!(format_cents(1234), "12.34");
    }

    #[test]
    fn file_names_must_be_plain() {
        assert!(safe_file_name("ygo.csv").is_ok());
        assert!(safe_file_name("../x.csv").is_err());
        assert!(safe_file_name("a/b.csv").is_err());
        assert!(safe_file_name("").is_err());
    }
}
