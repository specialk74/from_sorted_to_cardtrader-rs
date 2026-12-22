//! Test di integrazione della libreria (nessun accesso alla rete).

use std::str::FromStr;

use rust_decimal::Decimal;
use sorted2cardtrader::config::Config;
use sorted2cardtrader::convert::{
    Column, ConvertError, ConvertOptions, RejectReason, WarningKind, convert,
};
use sorted2cardtrader::model::{Condition, Edition, Finish, Language};
use sorted2cardtrader::setmap::{MatchStatus, SetMap, SetMapping};
use sorted2cardtrader::sorted::parse_bytes;

const HEADER_USD: &str = "List Type,List Name,Collection,Format,Board,Quantity,Card Name,Set Code,Set Name,Card Number,Condition,Printing,Rarity,Language,Price Bought,Date Bought,Parent List Type,Parent List Name,Current Price (tcgplayer_marketsellprice),List Cover Image,Parent List Cover Image";
const HEADER_EUR: &str = "List Type,List Name,Collection,Format,Board,Quantity,Card Name,Set Code,Set Name,Card Number,Condition,Printing,Rarity,Language,Price Bought,Date Bought,Parent List Type,Parent List Name,Current Price (cardmarket_trendsellprice),List Cover Image,Parent List Cover Image";

#[derive(Clone)]
struct R {
    list_type: &'static str,
    list: &'static str,
    game: &'static str,
    qty: &'static str,
    name: &'static str,
    set: &'static str,
    number: &'static str,
    cond: &'static str,
    printing: &'static str,
    lang: &'static str,
    bought: &'static str,
    price: &'static str,
}

impl Default for R {
    fn default() -> Self {
        R {
            list_type: "Folder",
            list: "Raccoglitore",
            game: "mtg",
            qty: "1",
            name: "Lightning Bolt",
            set: "M10",
            number: "146",
            cond: "NearMint",
            printing: "Normal",
            lang: "en",
            bought: "0.50",
            price: "1.00",
        }
    }
}

fn quote(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

impl R {
    fn line(&self) -> String {
        format!(
            "{},{},{},,,{},{},{},Set Name,{},{},{},Common,{},{},2024-01-01,,,{},,",
            self.list_type,
            quote(self.list),
            self.game,
            self.qty,
            quote(self.name),
            self.set,
            quote(self.number),
            self.cond,
            quote(self.printing),
            self.lang,
            self.bought,
            self.price
        )
    }
}

fn csv_text(header: &str, rows: &[R]) -> String {
    let mut s = format!("\"sep=,\"\n{header}\n");
    for r in rows {
        s.push_str(&r.line());
        s.push('\n');
    }
    s
}

fn d(s: &str) -> Decimal {
    Decimal::from_str(s).unwrap()
}

fn usd_opts() -> ConvertOptions {
    ConvertOptions {
        usd_eur: Some(d("1")),
        ..Default::default()
    }
}

fn run(text: &str, opts: &ConvertOptions) -> sorted2cardtrader::convert::Conversion {
    let file = parse_bytes(text.as_bytes()).unwrap();
    let config = Config::default_embedded().unwrap();
    let conv = convert(&file, &config, None, opts).unwrap();
    assert!(conv.is_balanced(), "quantità non quadrano");
    conv
}

#[test]
fn sep_line_and_bom_line_numbers() {
    let text = format!(
        "\u{feff}{}",
        csv_text(
            HEADER_USD,
            &[
                R::default(),
                R {
                    cond: "Boh",
                    ..R::default()
                }
            ]
        )
    );
    let conv = run(&text, &usd_opts());
    assert_eq!(conv.rows_read, 2);
    assert_eq!(conv.rejected.len(), 1);
    // riga 1 = sep=, riga 2 = intestazione, righe 3 e 4 = dati
    assert_eq!(conv.rejected[0].line, 4);
}

#[test]
fn commas_and_split_cards() {
    let rows = [
        R {
            name: "Ahrima, the Wicked Warden",
            ..R::default()
        },
        R {
            name: "Fire // Ice",
            set: "MH2",
            number: "290",
            ..R::default()
        },
    ];
    let conv = run(&csv_text(HEADER_USD, &rows), &usd_opts());
    let names: Vec<&str> = conv.games[0].rows.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["Ahrima, the Wicked Warden", "Fire // Ice"]);
}

#[test]
fn multiline_quoted_field_keeps_line_numbers() {
    let rows = [
        R {
            name: "Strana\ncarta",
            ..R::default()
        },
        R {
            cond: "Boh",
            ..R::default()
        },
    ];
    let conv = run(&csv_text(HEADER_USD, &rows), &usd_opts());
    assert_eq!(conv.rejected[0].line, 5);
}

#[test]
fn empty_language() {
    let rows = [R {
        lang: "",
        ..R::default()
    }];
    let conv = run(&csv_text(HEADER_USD, &rows), &usd_opts());
    assert_eq!(conv.rejected[0].reason, RejectReason::MissingLanguage);
    assert!(conv.games.is_empty());

    let opts = ConvertOptions {
        default_language: Some(Language::It),
        ..usd_opts()
    };
    let conv = run(&csv_text(HEADER_USD, &rows), &opts);
    assert!(conv.rejected.is_empty());
    assert_eq!(conv.games[0].rows[0].language, Language::It);
}

#[test]
fn language_mapping() {
    let rows = [
        R {
            lang: "ko",
            ..R::default()
        },
        R {
            lang: "cn",
            name: "B",
            ..R::default()
        },
        R {
            lang: "xx",
            name: "C",
            ..R::default()
        },
    ];
    let conv = run(&csv_text(HEADER_USD, &rows), &usd_opts());
    assert_eq!(conv.games[0].rows[0].language, Language::Kr);
    assert_eq!(conv.games[0].rows[1].language, Language::ZhCn);
    assert_eq!(
        conv.rejected[0].reason,
        RejectReason::UnknownLanguage("xx".into())
    );
}

#[test]
fn unknown_condition_is_rejected_not_guessed() {
    let rows = [
        R {
            cond: "Excellent",
            ..R::default()
        },
        R {
            cond: "Damaged",
            qty: "3",
            ..R::default()
        },
    ];
    let conv = run(&csv_text(HEADER_USD, &rows), &usd_opts());
    assert_eq!(conv.games[0].rows[0].condition, Condition::SlightlyPlayed);
    assert_eq!(
        conv.rejected[0].reason,
        RejectReason::UnknownCondition("Damaged".into())
    );
    assert_eq!(conv.quantity_rejected(), 3);
}

#[test]
fn multiple_games_produce_separate_outputs() {
    let rows = [
        R::default(),
        R {
            game: "ygo",
            name: "Dark Magician",
            set: "LOB",
            number: "LOB-EN005",
            printing: "1st Edition",
            ..R::default()
        },
        R {
            game: "pokemon",
            name: "Pikachu",
            ..R::default()
        },
    ];
    let conv = run(&csv_text(HEADER_USD, &rows), &usd_opts());
    let games: Vec<&str> = conv.games.iter().map(|g| g.game.as_str()).collect();
    assert_eq!(games, ["mtg", "ygo"]);
    let mtg = &conv.games[0];
    let ygo = &conv.games[1];
    assert_eq!(mtg.file_name, "mtg.csv");
    assert!(mtg.columns.contains(&Column::Foil));
    assert!(!mtg.columns.contains(&Column::FirstEdition));
    assert_eq!(
        ygo.column_names(),
        "name|expansion_code|collector_number|quantity|condition|language|first_edition|price_cents|user_data_field"
    );
    assert_eq!(ygo.rows[0].edition, Edition::First);
    assert_eq!(
        conv.rejected[0].reason,
        RejectReason::UnknownGame("pokemon".into())
    );
}

#[test]
fn deck_rows_are_excluded_by_default() {
    let rows = [
        R::default(),
        R {
            list_type: "Deck",
            list: "Burn",
            set: "m10",
            lang: "",
            qty: "4",
            ..R::default()
        },
        R {
            list_type: "Wishlist",
            list: "Desideri",
            qty: "2",
            ..R::default()
        },
    ];
    let text = csv_text(HEADER_USD, &rows);
    let conv = run(&text, &usd_opts());
    assert_eq!(conv.quantity_exported(), 1);
    assert_eq!(conv.quantity_excluded(), 6);
    assert_eq!(conv.excluded.len(), 2);

    // Con --include-decks e lingua predefinita la riga Deck viene unita alla
    // Folder (set code minuscolo normalizzato).
    let opts = ConvertOptions {
        include_decks: true,
        default_language: Some(Language::En),
        ..usd_opts()
    };
    let conv = run(&text, &opts);
    assert_eq!(conv.games[0].rows.len(), 1);
    assert_eq!(conv.games[0].rows[0].quantity, 5);
    assert_eq!(conv.games[0].rows[0].expansion_code, "m10");
    assert_eq!(
        conv.games[0].rows[0].user_data_field,
        "Sorted: Burn; Raccoglitore"
    );
    assert_eq!(conv.quantity_excluded(), 2);

    // --list sceglie le liste per nome.
    let opts = ConvertOptions {
        lists: vec!["Burn".into()],
        default_language: Some(Language::En),
        ..usd_opts()
    };
    let conv = run(&text, &opts);
    assert_eq!(conv.quantity_exported(), 4);
    assert_eq!(conv.quantity_excluded(), 3);
}

#[test]
fn duplicates_are_merged_in_stable_order() {
    let rows = [
        R {
            name: "Zeta",
            ..R::default()
        },
        R {
            name: "Alpha",
            ..R::default()
        },
        R {
            name: "Zeta",
            qty: "2",
            ..R::default()
        },
        R {
            name: "Zeta",
            cond: "Good",
            ..R::default()
        },
        R {
            name: "Zeta",
            printing: "Foil",
            ..R::default()
        },
    ];
    let conv = run(&csv_text(HEADER_USD, &rows), &usd_opts());
    let g = &conv.games[0];
    let summary: Vec<(&str, u64, Condition, Finish)> = g
        .rows
        .iter()
        .map(|r| (r.name.as_str(), r.quantity, r.condition, r.finish))
        .collect();
    assert_eq!(
        summary,
        [
            ("Zeta", 3, Condition::NearMint, Finish::NonFoil),
            ("Alpha", 1, Condition::NearMint, Finish::NonFoil),
            ("Zeta", 1, Condition::ModeratelyPlayed, Finish::NonFoil),
            ("Zeta", 1, Condition::NearMint, Finish::Foil),
        ]
    );
    assert_eq!(g.rows[0].source_lines, [3, 5]);
    assert_eq!(g.source_rows, 5);
}

#[test]
fn treatments_are_foil_but_reported() {
    let rows = [R {
        printing: "Rainbow Foil",
        ..R::default()
    }];
    let conv = run(&csv_text(HEADER_USD, &rows), &usd_opts());
    assert_eq!(conv.games[0].rows[0].finish, Finish::Foil);
    assert!(
        conv.warnings
            .iter()
            .any(|w| w.kind == WarningKind::PrintingReview && w.message.contains("Rainbow Foil"))
    );
}

#[test]
fn ygo_unknown_printing_rejected_and_limited_reported() {
    let base = R {
        game: "ygo",
        set: "LOB",
        number: "LOB-EN005",
        ..R::default()
    };
    let rows = [
        R {
            printing: "Foil",
            ..base.clone()
        },
        R {
            printing: "Limited Edition",
            ..base.clone()
        },
    ];
    let conv = run(&csv_text(HEADER_EUR, &rows), &ConvertOptions::default());
    assert_eq!(
        conv.rejected[0].reason,
        RejectReason::UnknownPrinting("Foil".into())
    );
    assert_eq!(conv.games[0].rows[0].edition, Edition::NotFirst);
    assert!(
        conv.warnings
            .iter()
            .any(|w| w.kind == WarningKind::PrintingReview)
    );
}

#[test]
fn price_rounding_and_minimum() {
    let rows = [
        R {
            name: "A",
            price: "0.125",
            ..R::default()
        },
        R {
            name: "B",
            price: "1.10",
            ..R::default()
        },
        R {
            name: "C",
            price: "0.01",
            ..R::default()
        },
        R {
            name: "D",
            price: "0",
            ..R::default()
        },
        R {
            name: "E",
            price: "",
            bought: "9.99",
            ..R::default()
        },
    ];
    let opts = ConvertOptions {
        usd_eur: Some(d("0.92")),
        multiplier: d("1.1"),
        min_price: d("0.05"),
        ..Default::default()
    };
    let conv = run(&csv_text(HEADER_USD, &rows), &opts);
    let cents: Vec<i64> = conv.games[0].rows.iter().map(|r| r.price_cents).collect();
    // A: 0.125*0.92*1.1 = 0.1265 -> 13; B: 1.1132 -> 111; C: minimo 0.05 -> 5
    assert_eq!(cents, [13, 111, 5]);
    let reasons: Vec<&RejectReason> = conv.rejected.iter().map(|r| &r.reason).collect();
    // Price Bought non viene mai usato come prezzo di vendita.
    assert_eq!(
        reasons,
        [&RejectReason::ZeroPrice, &RejectReason::MissingPrice]
    );
    assert_eq!(conv.games[0].total_value_cents(), 13 + 111 + 5);
}

#[test]
fn usd_requires_rate_eur_does_not() {
    let text = csv_text(HEADER_USD, &[R::default()]);
    let file = parse_bytes(text.as_bytes()).unwrap();
    let config = Config::default_embedded().unwrap();
    let err = convert(&file, &config, None, &ConvertOptions::default()).unwrap_err();
    assert!(matches!(err, ConvertError::MissingUsdEur { .. }));

    let text = csv_text(HEADER_EUR, &[R::default()]);
    let conv = run(&text, &ConvertOptions::default());
    assert_eq!(conv.games[0].rows[0].price_cents, 100);
}

#[test]
fn invalid_quantity_counts_as_rejected_row() {
    let rows = [
        R {
            qty: "abc",
            ..R::default()
        },
        R::default(),
    ];
    let conv = run(&csv_text(HEADER_USD, &rows), &usd_opts());
    assert_eq!(conv.rows_read, 2);
    assert_eq!(conv.rejected.len(), 1);
    assert_eq!(conv.quantity_read, 1);
}

#[test]
fn no_collector_number_reports_ambiguous_cards() {
    let rows = [
        R {
            number: "146",
            ..R::default()
        },
        R {
            number: "146★",
            ..R::default()
        },
    ];
    let opts = ConvertOptions {
        collector_number: false,
        ..usd_opts()
    };
    let conv = run(&csv_text(HEADER_USD, &rows), &opts);
    assert!(!conv.games[0].columns.contains(&Column::CollectorNumber));
    assert_eq!(conv.games[0].rows.len(), 1);
    assert!(
        conv.warnings
            .iter()
            .any(|w| w.kind == WarningKind::Ambiguous && w.lines == [3, 4])
    );
}

#[test]
fn set_map_is_used() {
    let text = csv_text(
        HEADER_EUR,
        &[R {
            game: "ygo",
            set: "SRL_25",
            printing: "Unlimited",
            ..R::default()
        }],
    );
    let file = parse_bytes(text.as_bytes()).unwrap();
    let config = Config::default_embedded().unwrap();
    let mut map = SetMap::default();
    map.insert(
        "ygo",
        "SRL_25",
        SetMapping {
            sorted_name: "Spell Ruler (25th)".into(),
            cardtrader_id: Some(1),
            cardtrader_code: Some("srl25".into()),
            cardtrader_name: Some("Spell Ruler 25th".into()),
            status: MatchStatus::Auto,
            note: String::new(),
        },
    );
    let conv = convert(&file, &config, Some(&map), &ConvertOptions::default()).unwrap();
    assert_eq!(conv.games[0].rows[0].expansion_code, "srl25");
    assert!(
        !conv
            .warnings
            .iter()
            .any(|w| w.kind == WarningKind::UnverifiedSet)
    );
}
