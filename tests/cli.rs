//! Test del binario: file su disco, nessun accesso alla rete.

use std::path::Path;
use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_sorted2cardtrader");

const SAMPLE: &str = "\u{feff}\"sep=,\"\r\n\
List Type,List Name,Collection,Format,Board,Quantity,Card Name,Set Code,Set Name,Card Number,Condition,Printing,Rarity,Language,Price Bought,Date Bought,Parent List Type,Parent List Name,Current Price (tcgplayer_marketsellprice),List Cover Image,Parent List Cover Image\r\n\
Folder,Bulk,mtg,,,2,\"Fire // Ice\",MH2,Modern Horizons 2,290,NearMint,Normal,Uncommon,en,0.10,2024-01-01,,,0.50,,\r\n\
Folder,Bulk,mtg,,,1,\"Fire // Ice\",MH2,Modern Horizons 2,290,NearMint,Normal,Uncommon,en,0.10,2024-01-01,,,0.50,,\r\n\
Folder,Bulk,mtg,,,1,\"Ahrima, the Wicked Warden\",LOB,Legend of Blue Eyes,LOB-001,Boh,Normal,Common,en,0.10,2024-01-01,,,0.50,,\r\n\
Deck,Burn,mtg,,,4,Lightning Bolt,m10,Magic 2010,146,NearMint,Normal,Common,,0.10,2024-01-01,,,1.00,,\r\n\
Folder,Yugi,ygo,,,1,Dark Magician,LOB,Legend of Blue Eyes,LOB-EN005,Excellent,1st Edition,Ultra Rare,it,0.10,2024-01-01,,,3.00,,\r\n";

fn write_sample(dir: &Path) -> std::path::PathBuf {
    let p = dir.join("sorted.csv");
    std::fs::write(&p, SAMPLE).unwrap();
    p
}

#[test]
fn convert_end_to_end() {
    let tmp = tempfile::tempdir().unwrap();
    let input = write_sample(tmp.path());
    let out = tmp.path().join("out");

    let o = Command::new(BIN)
        .current_dir(tmp.path())
        .args(["convert"])
        .arg(&input)
        .arg("--out")
        .arg(&out)
        .args(["--usd-eur", "0.9"])
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&o.stdout);
    assert!(
        o.status.success(),
        "{stdout}\n{}",
        String::from_utf8_lossy(&o.stderr)
    );

    let mtg = std::fs::read_to_string(out.join("mtg.csv")).unwrap();
    assert_eq!(
        mtg,
        "Fire // Ice,mh2,290,3,Near Mint,en,false,45,Sorted: Bulk\r\n"
    );
    let ygo = std::fs::read_to_string(out.join("ygo.csv")).unwrap();
    assert_eq!(
        ygo,
        "Dark Magician,lob,LOB-EN005,1,Slightly Played,it,true,270,Sorted: Yugi\r\n"
    );
    let rejected = std::fs::read_to_string(out.join("scartate.csv")).unwrap();
    assert!(rejected.contains("5,condizione sconosciuta"));
    let excluded = std::fs::read_to_string(out.join("escluse.csv")).unwrap();
    assert!(excluded.starts_with("riga,motivo"));
    assert!(excluded.contains("\r\n6,"));

    assert!(stdout.contains("column_names: name|expansion_code|collector_number|quantity|condition|language|foil|price_cents|user_data_field"));
    assert!(stdout.contains("Quadratura (lette = esportate + scartate + escluse): OK"));

    // L'input non è stato toccato.
    assert_eq!(std::fs::read_to_string(&input).unwrap(), SAMPLE);

    // Senza --force non si sovrascrive.
    let again = Command::new(BIN)
        .current_dir(tmp.path())
        .arg("convert")
        .arg(&input)
        .arg("--out")
        .arg(&out)
        .args(["--usd-eur", "0.9"])
        .output()
        .unwrap();
    assert!(!again.status.success());
    assert!(String::from_utf8_lossy(&again.stderr).contains("--force"));

    let forced = Command::new(BIN)
        .current_dir(tmp.path())
        .arg("convert")
        .arg(&input)
        .arg("--out")
        .arg(&out)
        .args(["--usd-eur", "0.9", "--force", "--header"])
        .output()
        .unwrap();
    assert!(forced.status.success());
    let mtg = std::fs::read_to_string(out.join("mtg.csv")).unwrap();
    assert!(mtg.starts_with("name,expansion_code,collector_number,"));
}

#[test]
fn convert_without_rate_fails_for_usd() {
    let tmp = tempfile::tempdir().unwrap();
    let input = write_sample(tmp.path());
    let o = Command::new(BIN)
        .current_dir(tmp.path())
        .arg("convert")
        .arg(&input)
        .arg("--out")
        .arg(tmp.path().join("out"))
        .output()
        .unwrap();
    assert!(!o.status.success());
    assert!(String::from_utf8_lossy(&o.stderr).contains("--usd-eur"));
    assert!(!tmp.path().join("out").exists());
}

#[test]
fn check_sets_without_token_fails_before_network() {
    let tmp = tempfile::tempdir().unwrap();
    let input = write_sample(tmp.path());
    let o = Command::new(BIN)
        .current_dir(tmp.path())
        .env_remove("CARDTRADER_TOKEN")
        .arg("check-sets")
        .arg(&input)
        .output()
        .unwrap();
    assert!(!o.status.success());
    assert!(String::from_utf8_lossy(&o.stderr).contains("CARDTRADER_TOKEN"));
    assert!(!tmp.path().join("set_map.json").exists());
}
