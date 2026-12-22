#![forbid(unsafe_code)]

use std::io::{BufRead, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result, anyhow, bail};
use clap::{Args, Parser, Subcommand};
use rust_decimal::Decimal;

use sorted2cardtrader::cardtrader::{self, Token};
use sorted2cardtrader::check_sets::{self, Decision, Proposal};
use sorted2cardtrader::config::Config;
use sorted2cardtrader::convert::{self, ConvertOptions};
use sorted2cardtrader::model::Currency;
use sorted2cardtrader::output::{self, WriteOptions};
use sorted2cardtrader::setmap::{MatchStatus, SetMap};
use sorted2cardtrader::sorted;

const DEFAULT_SET_MAP: &str = "set_map.json";

/// Converte il CSV di "Sorted: TCG Collection Manager" in CSV per CardTrader.
///
/// Lo strumento non carica nulla su CardTrader: produce solo file locali.
#[derive(Parser)]
#[command(name = "sorted2cardtrader", version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Converte il file Sorted in un CSV per gioco (nessun accesso alla rete).
    Convert(ConvertArgs),
    /// Confronta i set del file con quelli di CardTrader e aggiorna set_map.json
    /// (richiede la variabile d'ambiente CARDTRADER_TOKEN; solo richieste GET).
    CheckSets(CheckSetsArgs),
}

#[derive(Args)]
struct ConvertArgs {
    /// CSV esportato da Sorted (non viene mai modificato).
    file: PathBuf,
    /// Cartella in cui scrivere i file.
    #[arg(long)]
    out: PathBuf,
    /// Cambio USD -> EUR (obbligatorio se i prezzi del file sono in USD).
    #[arg(long, value_name = "CAMBIO")]
    usd_eur: Option<Decimal>,
    /// Moltiplicatore applicato al prezzo (es. 0.9 per -10%).
    #[arg(long, default_value = "1")]
    multiplier: Decimal,
    /// Prezzo minimo in EUR.
    #[arg(long, default_value = "0.01", value_name = "EUR")]
    min_price: Decimal,
    /// Valuta della colonna Current Price, se non ricavabile dal nome della colonna.
    #[arg(long, value_name = "EUR|USD")]
    price_currency: Option<Currency>,
    /// Lingua da usare quando la colonna Language è vuota (es. en).
    #[arg(long, value_name = "LINGUA")]
    default_language: Option<String>,
    /// Esporta anche le righe Deck.
    #[arg(long)]
    include_decks: bool,
    /// Esporta solo le liste con questo nome (ripetibile). Le liste scelte
    /// sono esportate anche se di tipo Deck.
    #[arg(long = "list", value_name = "NOME")]
    lists: Vec<String>,
    /// Non scrivere la colonna collector_number.
    #[arg(long)]
    no_collector_number: bool,
    /// Non scrivere la colonna first_edition (Yu-Gi-Oh!).
    #[arg(long)]
    no_first_edition: bool,
    /// Scrive una riga di intestazione nei CSV per CardTrader.
    #[arg(long)]
    header: bool,
    /// config.toml personalizzato (predefinito: quello incorporato).
    #[arg(long)]
    config: Option<PathBuf>,
    /// set_map.json da usare (predefinito: ./set_map.json se esiste).
    #[arg(long)]
    set_map: Option<PathBuf>,
    /// Sovrascrive i file di output esistenti.
    #[arg(long)]
    force: bool,
}

#[derive(Args)]
struct CheckSetsArgs {
    /// CSV esportato da Sorted.
    file: PathBuf,
    /// File delle corrispondenze da creare o aggiornare.
    #[arg(long, default_value = DEFAULT_SET_MAP)]
    set_map: PathBuf,
    /// Non chiedere conferma: le corrispondenze dubbie restano "pending".
    #[arg(long)]
    no_confirm: bool,
    /// config.toml personalizzato (predefinito: quello incorporato).
    #[arg(long)]
    config: Option<PathBuf>,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = match cli.command {
        Command::Convert(a) => run_convert(a),
        Command::CheckSets(a) => run_check_sets(a),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Errore: {e:#}");
            ExitCode::FAILURE
        }
    }
}

fn run_convert(a: ConvertArgs) -> Result<()> {
    let config = Config::load(a.config.as_deref())?;
    let file = sorted::read_path(&a.file)?;

    let set_map = match &a.set_map {
        Some(p) => Some(SetMap::load(p)?),
        None if Path::new(DEFAULT_SET_MAP).exists() => {
            Some(SetMap::load(Path::new(DEFAULT_SET_MAP))?)
        }
        None => None,
    };
    if set_map.is_none() {
        eprintln!(
            "Nota: nessun set_map.json, uso i codici set di Sorted (verificali con check-sets)."
        );
    }

    let default_language = match &a.default_language {
        Some(l) => Some(
            config
                .language(l)
                .ok_or_else(|| anyhow!("--default-language {l:?} non riconosciuta"))?,
        ),
        None => None,
    };

    let opts = ConvertOptions {
        include_decks: a.include_decks,
        lists: a.lists,
        default_language,
        usd_eur: a.usd_eur,
        multiplier: a.multiplier,
        min_price: a.min_price,
        collector_number: !a.no_collector_number,
        first_edition: !a.no_first_edition,
        price_currency: a.price_currency,
    };
    let conv = convert::convert(&file, &config, set_map.as_ref(), &opts)?;
    let files = output::write_all(
        &conv,
        &a.file,
        &a.out,
        WriteOptions {
            force: a.force,
            header: a.header,
        },
    )?;

    print!("{}", output::summary(&conv));
    println!();
    println!("File scritti:");
    for f in files {
        println!("  {}", f.display());
    }
    if !conv.is_balanced() {
        bail!("le quantità non quadrano: lette != esportate + scartate + escluse");
    }
    Ok(())
}

fn run_check_sets(a: CheckSetsArgs) -> Result<()> {
    let config = Config::load(a.config.as_deref())?;
    let file = sorted::read_path(&a.file)?;
    let sets = check_sets::distinct_sets(&file, &config);
    if sets.is_empty() {
        println!("Nessun set da verificare per i giochi configurati.");
        return Ok(());
    }

    let existing = if a.set_map.exists() {
        SetMap::load(&a.set_map)?
    } else {
        SetMap::default()
    };

    let token = Token::from_env()?;
    eprintln!(
        "Scarico GET /games e GET /expansions da {} ...",
        cardtrader::BASE_URL
    );
    let games = cardtrader::fetch_games(&token)?;
    let expansions = cardtrader::fetch_expansions(&token)?;
    drop(token);

    let proposals = check_sets::plan(&sets, &config, &games, &expansions, &existing);
    let interactive = !a.no_confirm && std::io::stdin().is_terminal();
    if !a.no_confirm && !interactive {
        eprintln!("Input non interattivo: le corrispondenze dubbie restano \"pending\".");
    }
    let map = check_sets::apply(&existing, &proposals, |p| {
        if interactive { ask(p) } else { None }
    });

    write_set_map(&map, &a.set_map)?;
    report_check(&proposals, &map, &a.set_map);
    Ok(())
}

fn ask(p: &Proposal) -> Option<bool> {
    let why = match &p.decision {
        Decision::Ask(w) => w.as_str(),
        _ => "",
    };
    let cand = p
        .candidate
        .as_ref()
        .map(|e| format!("{} \"{}\" (id {})", e.code, e.name, e.id))
        .unwrap_or_default();
    print!(
        "\n[{}] {} \"{}\" ({} righe)\n  -> CardTrader: {cand}\n  motivo: {why}\n  Confermi? [s]ì / [n]o / invio = decidi dopo: ",
        p.set.game, p.set.code, p.set.name, p.set.rows
    );
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    if std::io::stdin().lock().read_line(&mut line).is_err() {
        return None;
    }
    match line.trim().to_lowercase().as_str() {
        "s" | "si" | "sì" | "y" | "yes" => Some(true),
        "n" | "no" => Some(false),
        _ => None,
    }
}

fn write_set_map(map: &SetMap, path: &Path) -> Result<()> {
    let json = map.to_json()?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, json.as_bytes())
        .with_context(|| format!("scrittura di {}", tmp.display()))?;
    std::fs::rename(&tmp, path).with_context(|| format!("scrittura di {}", path.display()))?;
    Ok(())
}

fn report_check(proposals: &[Proposal], map: &SetMap, path: &Path) {
    let mut counts = std::collections::BTreeMap::<&str, usize>::new();
    for p in proposals {
        let status = map
            .get(&p.set.game, &p.set.code)
            .map(|m| m.status)
            .unwrap_or(MatchStatus::NotFound);
        let label = match status {
            MatchStatus::Auto => "sicure",
            MatchStatus::Confirmed => "confermate",
            MatchStatus::Pending => "da confermare",
            MatchStatus::Rejected => "rifiutate",
            MatchStatus::NotFound => "non trovate",
        };
        *counts.entry(label).or_default() += 1;
        if !status.usable() {
            println!(
                "  {:<14} [{}] {} \"{}\"",
                label, p.set.game, p.set.code, p.set.name
            );
        }
    }
    println!("\nSet verificati: {}", proposals.len());
    for (k, v) in counts {
        println!("  {k}: {v}");
    }
    println!("Corrispondenze salvate in {}", path.display());
}
