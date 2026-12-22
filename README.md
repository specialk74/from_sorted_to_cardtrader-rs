# sorted2cardtrader

Strumento da riga di comando che converte il CSV esportato dall'app
**Sorted: TCG Collection Manager** in CSV importabili su **CardTrader**
(un file per gioco).

> **Lo strumento non carica nulla su CardTrader.** Produce solo file locali;
> `check-sets` fa esclusivamente richieste `GET` in lettura.

## ⚠️ Prima di importare su CardTrader

- Nell'import CSV di CardTrader scegli **`add_to_stock`**.
  **`replace_stock` sostituisce TUTTO l'inventario di quel gioco** con il
  contenuto del file: le carte non presenti nel CSV spariscono dal tuo stock.
- Fai prima una **prova con 3-5 carte**: copia le prime righe del CSV in un file
  a parte, importalo, controlla su CardTrader espansione, condizione, lingua,
  edizione/foil e prezzo, e solo dopo importa il resto.
- Al momento dell'import CardTrader chiede la stringa `column_names`: usa quella
  stampata da `convert` per ogni file (es.
  `name|expansion_code|collector_number|quantity|condition|language|first_edition|price_cents|user_data_field`).
- I CSV di default **non hanno riga di intestazione**, perché le colonne sono
  descritte da `column_names`. Se ti serve, aggiungila con `--header`.

## Compilazione

Serve Rust stable (edition 2024, Rust ≥ 1.85). Funziona su Windows, macOS e Linux.

```sh
cargo build --release
```

Il binario si trova in `target/release/sorted2cardtrader`
(`target\release\sorted2cardtrader.exe` su Windows).

Verifiche:

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

### Come lanciare il programma

Gli esempi di questo README scrivono `sorted2cardtrader ...`. Puoi lanciarlo in
tre modi; i primi due vanno eseguiti dalla cartella del progetto:

```sh
# 1. Con cargo run: compila se serve e poi esegue.
#    Tutto ciò che segue "--" va al programma, non a cargo.
cargo run --release -- convert data/l10.csv --out output

# 2. Con il binario già compilato (cargo build --release)
./target/release/sorted2cardtrader convert data/l10.csv --out output
#    su Windows:
#    .\target\release\sorted2cardtrader.exe convert data\l10.csv --out output

# 3. Installandolo nel PATH (in ~/.cargo/bin), poi da qualsiasi cartella
cargo install --path .
sorted2cardtrader convert data/l10.csv --out output
```

L'aiuto in linea elenca comandi e opzioni:

```sh
cargo run --release -- --help
cargo run --release -- convert --help
cargo run --release -- check-sets --help
```

## Procedura completa

Dal file esportato da Sorted fino allo stock su CardTrader.

1. **Esporta il CSV da Sorted** e copialo, ad esempio, in `data/collezione.csv`.
   Il programma non lo modifica mai.

2. **Compila** (una sola volta, o dopo aver aggiornato il codice):

   ```sh
   cargo build --release
   ```

3. **Verifica i codici set** (consigliato, richiede il token API che ottieni
   dal tuo account CardTrader):

   ```sh
   # macOS / Linux
   export CARDTRADER_TOKEN="il-tuo-token"
   cargo run --release -- check-sets data/collezione.csv
   ```

   ```powershell
   # Windows (PowerShell)
   $env:CARDTRADER_TOKEN = "il-tuo-token"
   cargo run --release -- check-sets data\collezione.csv
   ```

   Rispondi `s`/`n` alle corrispondenze dubbie (invio = decidi dopo). Il
   risultato va in `set_map.json` nella cartella corrente. Puoi rilanciare il
   comando quando vuoi: le risposte già date vengono mantenute.

4. **Converti**, dalla stessa cartella in cui si trova `set_map.json`:

   ```sh
   # Prezzi Cardmarket (EUR)
   cargo run --release -- convert data/collezione.csv --out output

   # Prezzi TCGplayer (USD): il cambio è obbligatorio
   cargo run --release -- convert data/collezione.csv --out output --usd-eur 0.92
   ```

   Aggiungi se servono `--multiplier`, `--min-price`, `--include-decks`,
   `--default-language`, `--list` (vedi la tabella delle opzioni più sotto).

5. **Controlla il riepilogo e i report** in `output/`:
   - la riga `Quadratura` deve dire `OK`;
   - `scartate.csv`: righe non esportate e motivo. Correggi la configurazione
     (`--config`) o i dati in Sorted e riconverti con `--force`;
   - `avvisi.csv`: set non verificati, printing da controllare, carte ambigue;
   - annota la stringa `column_names` stampata per ogni gioco.

6. **Prova con 3-5 carte.** Crea un file con le prime righe del CSV del gioco:

   ```sh
   head -n 5 output/ygo.csv > output/prova_ygo.csv
   ```

   ```powershell
   # Windows (PowerShell)
   Get-Content output\ygo.csv -Encoding utf8 -TotalCount 5 | Set-Content output\prova_ygo.csv -Encoding utf8
   ```

7. **Importa la prova su CardTrader**, dalla funzione di import CSV del tuo
   inventario:
   - scegli il gioco corretto (un file per gioco);
   - incolla la stringa `column_names` del file;
   - scegli **`add_to_stock`**, mai `replace_stock`.

   Controlla le carte importate su CardTrader: espansione, numero, condizione,
   lingua, foil o 1st Edition e prezzo. Guarda anche le righe saltate
   dall'import, se CardTrader ne segnala.
   - Se CardTrader rifiuta la colonna `collector_number`, riconverti con
     `--no-collector-number --force`.
   - Se rifiuta `first_edition`, riconverti con `--no-first-edition --force`.
   - Se un'espansione non viene riconosciuta, sistemala con `check-sets` o
     modificando `set_map.json`.

8. **Importa il file completo**, togliendo prima le carte della prova (sono già
   in stock), di nuovo con **`add_to_stock`**:

   ```sh
   tail -n +6 output/ygo.csv > output/resto_ygo.csv
   ```

   ```powershell
   # Windows (PowerShell)
   Get-Content output\ygo.csv -Encoding utf8 | Select-Object -Skip 5 | Set-Content output\resto_ygo.csv -Encoding utf8
   ```

   Se hai usato `--header`, la prima riga del file è l'intestazione: tienine
   conto nel separare le righe della prova.

   I comandi PowerShell indicano `-Encoding utf8` perché i nomi delle carte
   possono contenere caratteri accentati: senza, Windows PowerShell 5.1 li
   rovinerebbe.

## Uso

### `convert`: conversione (nessun accesso alla rete)

```sh
# File con prezzi Cardmarket (EUR): nessun cambio necessario
sorted2cardtrader convert data/l10.csv --out output

# File con prezzi TCGplayer (USD): il cambio è obbligatorio
sorted2cardtrader convert collezione.csv --out output --usd-eur 0.92

# Prezzo -10%, minimo 0,10 €, anche i mazzi, lingua predefinita per le righe Deck
sorted2cardtrader convert collezione.csv --out output --usd-eur 0.92 \
    --multiplier 0.9 --min-price 0.10 --include-decks --default-language en

# Solo alcune liste (ripetibile)
sorted2cardtrader convert collezione.csv --out output --list "Raccoglitore 1" --list "Burn"

# Senza collector_number (vedi sotto) e sovrascrivendo un output esistente
sorted2cardtrader convert collezione.csv --out output --no-collector-number --force
```

Opzioni:

| Opzione | Significato |
|---|---|
| `--out <cartella>` | cartella di destinazione (creata se manca) |
| `--usd-eur <cambio>` | cambio USD→EUR; obbligatorio se i prezzi sono in USD |
| `--multiplier <x>` | moltiplicatore del prezzo (default 1) |
| `--min-price <eur>` | prezzo minimo in EUR (default 0.01) |
| `--price-currency EUR\|USD` | forza la valuta della colonna prezzo |
| `--default-language <l>` | lingua per le righe con Language vuota |
| `--include-decks` | esporta anche le liste di tipo Deck |
| `--list "<nome>"` | esporta solo le liste indicate (anche se Deck) |
| `--no-collector-number` | non scrive la colonna `collector_number` |
| `--no-first-edition` | non scrive la colonna `first_edition` |
| `--header` | aggiunge la riga di intestazione ai CSV |
| `--config <file>` | `config.toml` personalizzato |
| `--set-map <file>` | `set_map.json` da usare (default `./set_map.json` se esiste) |
| `--force` | sovrascrive i file di output esistenti |

File prodotti nella cartella di output:

- `<gioco>.csv` (es. `mtg.csv`, `ygo.csv`): uno per gioco, CardTrader non
  accetta giochi misti;
- `scartate.csv`: righe non esportate, con numero di riga del file originale e motivo;
- `escluse.csv`: righe escluse dalla selezione (Deck, liste non scelte, wishlist…);
- `avvisi.csv`: printing da verificare, set non verificati, carte ambigue;
- `riepilogo.txt`: lo stesso riepilogo stampato a video.

Il file originale non viene mai modificato e nessun file esistente viene
sovrascritto senza `--force`.

### `check-sets`: verifica dei codici set

I codici set di Sorted (es. `SRL_25`, `YS15Y`) possono differire da quelli di
CardTrader. `check-sets` scarica `GET /games` e `GET /expansions` da
`https://api.cardtrader.com/api/v2` e confronta codici e nomi.

```sh
# macOS / Linux
export CARDTRADER_TOKEN="il-tuo-token"
sorted2cardtrader check-sets data/l10.csv

# Windows (PowerShell)
$env:CARDTRADER_TOKEN = "il-tuo-token"
sorted2cardtrader check-sets data\l10.csv
```

- Le corrispondenze **sicure** (stesso nome) vengono salvate come `auto`.
- Per quelle **dubbie** (stesso codice ma nome diverso, nome simile, codice
  base simile) lo strumento chiede conferma: `s` conferma, `n` rifiuta, invio
  lascia `pending`. Con `--no-confirm` o input non interattivo restano `pending`.
- Il risultato va in `set_map.json` (o `--set-map <file>`). Se il file esiste,
  viene aggiornato e le conferme già date sono mantenute.
- `convert` usa solo le voci `auto` e `confirmed`; per le altre usa il codice di
  Sorted e lo segnala in `avvisi.csv`. Puoi anche modificare `set_map.json` a mano.

Il token si legge solo dalla variabile d'ambiente `CARDTRADER_TOKEN` e non
viene mai scritto in file, log o output.

## Conversioni (`config.toml`)

Le regole sono in [`config.toml`](config.toml), incorporato nel binario come
configurazione predefinita. Per cambiarle copialo, modificalo e usa
`--config mio.toml`. I valori non previsti **non vengono indovinati**: la riga
finisce in `scartate.csv`.

**Condizioni**

| Sorted | CardTrader |
|---|---|
| Mint, NearMint | Near Mint |
| Excellent | Slightly Played |
| Good | Moderately Played |
| LightPlayed | Played |
| Played | Heavily Played |
| Poor | Poor |

**Lingue**: `jp`→`jp`, `ko`→`kr`, `cn`→`zh-CN`, `tw`→`zh-TW`; le altre restano
invariate se valide (`en, it, fr, de, es, pt, jp, kr, zh-CN, zh-TW, ru`).
Lingua vuota (tipica delle righe Deck): si usa `--default-language`, altrimenti
la riga è scartata.

**Printing**, per gioco:

- Magic (`mtg`): `Normal` → `foil=false`, `Foil` → `foil=true`; gli altri
  trattamenti (es. "Rainbow Foil") → `foil=true`, ma elencati in `avvisi.csv`
  perché su CardTrader potrebbero essere stampe distinte.
- Yu-Gi-Oh! (`ygo`): `1st Edition` → `first_edition=true`, `Unlimited` →
  `first_edition=false`; `Limited Edition` → `first_edition=false` con avviso;
  altri valori scartati.

Per aggiungere un gioco, aggiungi un blocco `[games.<valore di Collection>]`.

**Prezzi**: `Current Price` × cambio × `--multiplier`, con minimo `--min-price`,
arrotondato al centesimo (metà per eccesso) solo alla fine. Tutti i calcoli
usano `Decimal`, mai numeri in virgola mobile. La valuta si ricava dalla fonte
nel nome della colonna: `cardmarket` = EUR, `tcgplayer` = USD (sezione
`[price_sources]`). Prezzo mancante o zero: riga scartata. **`Price Bought` non
viene mai usato come prezzo di vendita.**

**Selezione e unione**: di default solo le righe `Folder`. Le righe identiche
(stesso nome, set, numero, condizione, lingua, foil/edizione, prezzo) vengono
unite sommando le quantità, mantenendo l'ordine della prima comparsa.
`user_data_field` riporta le liste Sorted di origine (es. `Sorted: L10`).

**Quadratura**: il riepilogo verifica che quantità lette = esportate + scartate
+ escluse; se non torna, il comando termina con errore.

## Limiti noti e punti da verificare

- La documentazione ufficiale dell'API CardTrader non era leggibile in modo
  automatico durante lo sviluppo. Colonne e valori seguono le fonti disponibili;
  **verifica con un import di prova**.
- `collector_number` compare tra le combinazioni identificative ma non è certo
  che sia accettato come colonna: se l'import lo rifiuta usa
  `--no-collector-number`. Le carte che senza numero diventano ambigue (stesso
  nome e set, numeri diversi) sono elencate in `avvisi.csv`.
- La colonna `first_edition` per Yu-Gi-Oh! non è confermata dalla
  documentazione: se CardTrader la rifiuta usa `--no-first-edition` (ma allora
  1st Edition e Unlimited non si distinguono).
- Per Yu-Gi-Oh! Sorted riporta il numero inglese (es. `EGS1-EN016`) anche per le
  carte italiane.

## Dipendenze

`clap`, `csv`, `serde`, `serde_json`, `toml`, `rust_decimal`, `anyhow`,
`thiserror`, `ureq` (solo per `check-sets`). Per i test si usa anche `tempfile`,
per creare cartelle temporanee isolate.
