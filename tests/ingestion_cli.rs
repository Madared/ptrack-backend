//! Dataset/Source vocabulary and CLI option parsing (FR-31, NFR-9, NFR-12):
//! the served dataset names, the file families each one reads, and the exact
//! argument surface `src/bin/ingest.rs` exposes.

use ptrack_backend::ingestion::{Dataset, IngestError, LegislatureSelector, Source, ALL_DATASETS};
use ptrack_backend::ingestion::dataset_current::Options;

fn args(values: &[&str]) -> Vec<String> {
    values.iter().map(|s| s.to_string()).collect()
}

#[test]
fn dataset_names_are_the_contract_values() {
    assert_eq!(Dataset::Iniciativas.as_str(), "iniciativas");
    assert_eq!(Dataset::Legislaturas.as_str(), "legislaturas");
    assert_eq!(Dataset::from_arg("partidos"), Some(Dataset::Partidos));
    assert_eq!(Dataset::from_arg("votos"), None);
}

#[test]
fn every_dataset_declares_the_families_it_reads() {
    assert_eq!(Dataset::Legislaturas.sources(), &[Source::InformacaoBase]);
    assert_eq!(
        Dataset::Deputados.sources(),
        &[Source::InformacaoBase, Source::RegistoBiografico]
    );
    assert_eq!(Source::Iniciativas.file_prefix(), "Iniciativas");
    assert_eq!(Source::RegistoBiografico.page(), "DARegistoBiografico.aspx");
}

#[test]
fn dataset_order_is_dependency_safe() {
    assert_eq!(ALL_DATASETS[0], Dataset::Legislaturas);
    assert_eq!(ALL_DATASETS[3], Dataset::Iniciativas);
}

#[test]
fn defaults_are_every_dataset_of_the_current_legislature() {
    let options = Options::from_args(&[]).unwrap();
    assert_eq!(options.datasets, ALL_DATASETS.to_vec());
    assert_eq!(options.legislature, LegislatureSelector::Current);
    assert!(!options.dry_run && !options.force);
}

#[test]
fn flags_parse_in_any_order_and_accept_roman_legislatures() {
    let options = Options::from_args(&args(&[
        "--legislatura", "17", "--dataset", "iniciativas", "--dry-run", "--force",
    ]))
    .unwrap();
    assert_eq!(options.datasets, vec![Dataset::Iniciativas]);
    assert_eq!(options.legislature, LegislatureSelector::Number(17));
    assert!(options.dry_run && options.force);

    let roman = Options::from_args(&args(&["--dataset", "all", "--legislatura", "XVI"])).unwrap();
    assert_eq!(roman.legislature, LegislatureSelector::Number(16));
    assert_eq!(roman.datasets.len(), 4);
}

#[test]
fn unknown_arguments_refuse_before_any_io() {
    assert!(matches!(
        Options::from_args(&args(&["--dataset", "votos"])),
        Err(IngestError::Config(_))
    ));
    assert!(matches!(
        Options::from_args(&args(&["--legislatura", "next"])),
        Err(IngestError::Config(_))
    ));
}
