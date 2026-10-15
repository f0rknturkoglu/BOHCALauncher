use bohca_core::{identity::*, *};
use std::collections::BTreeMap;
fn record(index: usize, title: &str, source: Source) -> IdentityRecord {
    IdentityRecord {
        catalog_id: format!("catalog-{index:05}"),
        game_id: format!("canonical-{index:05}"),
        source,
        source_id: index.to_string(),
        title: title.into(),
        installed: true,
        owned: false,
        subscription: false,
        confirmed_ids: BTreeMap::new(),
        content_type: None,
    }
}
#[test]
fn editions_years_remasters_demos_and_dlc_never_gain_title_only_high_confidence() {
    let mut content = record(10, "Same title", Source::Epic);
    content.content_type = Some("dlc".into());
    let report = candidates(&[content, record(11, "Same title", Source::Steam)]);
    assert_eq!(report.candidates[0].confidence, Confidence::Review);
    for title in [
        "Fixture Remastered",
        "Fixture Definitive Edition",
        "Fixture Demo",
        "Fixture DLC",
        "Fixture Soundtrack",
        "Fixture Collection",
        "Fixture 1993",
        "Fixture Japanese",
    ] {
        let report = candidates(&[
            record(0, "Fixture", Source::Steam),
            record(1, title, Source::Gog),
        ]);
        assert_eq!(report.candidates.len(), 1, "{title}");
        assert_eq!(report.candidates[0].confidence, Confidence::Review);
        assert!(!report.candidates[0].conflicts.is_empty());
    }
    assert!(
        candidates(&[
            record(0, "Fixture 2", Source::Steam),
            record(1, "Fixture 3", Source::Gog)
        ])
        .candidates
        .is_empty()
    );
    assert!(
        candidates(&[
            record(0, "Fixture II", Source::Steam),
            record(1, "Fixture III", Source::Gog)
        ])
        .candidates
        .is_empty()
    );
    let report = candidates(&[
        record(0, "Fixture™: Game", Source::Steam),
        record(1, "fixture game", Source::Gog),
    ]);
    assert_eq!(report.candidates[0].confidence, Confidence::Strong);
    let mut a = record(0, "Unrelated title", Source::Steam);
    let mut b = record(1, "Different title", Source::Gog);
    a.confirmed_ids.insert("igdb".into(), "123".into());
    b.confirmed_ids = a.confirmed_ids.clone();
    assert_eq!(
        candidates(&[a, b]).candidates[0].confidence,
        Confidence::Verified
    );
}
#[test]
fn ten_thousand_records_use_indexed_pairs_and_pathological_buckets_are_bounded() {
    let mut records = vec![];
    for i in 0..5000 {
        let title = format!("Unique fixture product {i:05}");
        records.push(record(i, &title, Source::Steam));
        records.push(record(i + 5000, &title, Source::Gog));
    }
    let report = candidates(&records);
    assert_eq!(report.candidates.len(), 5000);
    assert_eq!(report.comparisons, 5000);
    let first: Vec<_> = report
        .candidates
        .iter()
        .map(|c| (&c.left.catalog_id, &c.right.catalog_id, c.confidence))
        .collect();
    records.reverse();
    let reversed = candidates(&records);
    let second: Vec<_> = reversed
        .candidates
        .iter()
        .map(|c| (&c.left.catalog_id, &c.right.catalog_id, c.confidence))
        .collect();
    assert_eq!(first, second);
    for r in &mut records {
        r.title = "Every title identical".into();
    }
    let bounded = candidates(&records);
    assert!(bounded.truncated);
    assert!(bounded.comparisons <= 50000);
    assert!(bounded.candidates.len() <= 5000);
}
