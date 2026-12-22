//! sorted2cardtrader: converte il CSV di Sorted: TCG Collection Manager in CSV
//! importabili su CardTrader. La CLI è in `main.rs`; qui c'è tutta la logica.

#![forbid(unsafe_code)]

pub mod cardtrader;
pub mod check_sets;
pub mod config;
pub mod convert;
pub mod model;
pub mod output;
pub mod setmap;
pub mod sorted;
