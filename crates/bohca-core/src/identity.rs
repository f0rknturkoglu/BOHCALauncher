//! Bounded, deterministic suggestions. Only a human can confirm a relationship.
use crate::t;
use crate::*;
use std::collections::{BTreeMap, BTreeSet, HashSet};

#[derive(Clone, Debug)]
pub struct IdentityRecord {
    pub catalog_id: String,
    pub game_id: String,
    pub source: Source,
    pub source_id: String,
    pub title: String,
    pub installed: bool,
    pub owned: bool,
    pub subscription: bool,
    pub confirmed_ids: BTreeMap<String, String>,
    pub content_type: Option<String>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Confidence {
    Verified,
    Strong,
    Review,
    Insufficient,
}
impl Confidence {
    pub fn label(self) -> &'static str {
        match self {
            Self::Verified => t!("core.verified_exact_identity"),
            Self::Strong => t!("core.strong_candidate"),
            Self::Review => t!("core.needs_review"),
            Self::Insufficient => t!("core.insufficient_evidence"),
        }
    }
}
#[derive(Clone, Debug)]
pub struct IdentityCandidate {
    pub left: IdentityRecord,
    pub right: IdentityRecord,
    pub confidence: Confidence,
    pub evidence: Vec<String>,
    pub conflicts: Vec<String>,
    pub decision: Option<String>,
}
#[derive(Clone, Debug, Default)]
pub struct CandidateReport {
    pub candidates: Vec<IdentityCandidate>,
    pub comparisons: usize,
    pub truncated: bool,
}
fn words(title: &str) -> Vec<String> {
    title
        .chars()
        .filter(|c| !matches!(c, '™' | '®' | '©'))
        .flat_map(char::to_lowercase)
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .map(str::to_owned)
        .collect()
}
fn qualified(word: &str) -> bool {
    matches!(
        word,
        "edition"
            | "definitive"
            | "remaster"
            | "remastered"
            | "deluxe"
            | "ultimate"
            | "complete"
            | "director"
            | "directors"
            | "cut"
            | "enhanced"
            | "goty"
            | "soundtrack"
            | "demo"
            | "dlc"
            | "collection"
            | "bundle"
            | "season"
            | "pass"
            | "regional"
            | "japan"
            | "japanese"
            | "german"
            | "uncut"
            | "censored"
    ) || (word.len() == 4
        && word
            .parse::<u32>()
            .is_ok_and(|n| (1970..=2100).contains(&n)))
}
fn base(tokens: &[String]) -> String {
    tokens
        .iter()
        .filter(|v| !qualified(v) && !matches!(v.as_str(), "of" | "the" | "year"))
        .cloned()
        .collect::<Vec<_>>()
        .join(" ")
}
pub fn candidates(records: &[IdentityRecord]) -> CandidateReport {
    let mut report = CandidateReport::default();
    let mut order: Vec<_> = records.iter().take(100_000).collect();
    order.sort_by(|a, b| a.catalog_id.cmp(&b.catalog_id));
    if records.len() > 100_000 {
        report.truncated = true;
    }
    let tokens: Vec<_> = order.iter().map(|r| words(&r.title)).collect();
    let mut buckets: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (i, r) in order.iter().enumerate() {
        let key = base(&tokens[i]);
        if key.len() >= 3 {
            buckets.entry(format!("title:{key}")).or_default().push(i);
            let mut sorted: Vec<_> = key.split_whitespace().collect();
            sorted.sort_unstable();
            buckets
                .entry(format!("tokens:{}", sorted.join(" ")))
                .or_default()
                .push(i);
        }
        for (provider, id) in &r.confirmed_ids {
            buckets
                .entry(format!("id:{provider}:{id}"))
                .or_default()
                .push(i);
        }
    }
    let mut seen = HashSet::new();
    let mut games = HashSet::new();
    'outer: for block in buckets.values() {
        if block.len() > 128 {
            report.truncated = true;
        }
        let block = &block[..block.len().min(128)];
        for (offset, &a) in block.iter().enumerate() {
            for &b in &block[offset + 1..] {
                let (left, right) = (order[a], order[b]);
                if left.game_id == right.game_id
                    || left.source == right.source
                    // A console game is not another copy of the one for Windows.
                    || [left.source, right.source].contains(&Source::Emulated)
                    || !seen.insert((a, b))
                {
                    continue;
                }
                if report.comparisons >= 50_000 || report.candidates.len() >= 5_000 {
                    report.truncated = true;
                    break 'outer;
                }
                report.comparisons += 1;
                let game_pair = if left.game_id < right.game_id {
                    (&left.game_id, &right.game_id)
                } else {
                    (&right.game_id, &left.game_id)
                };
                if games.contains(&game_pair) {
                    continue;
                }
                let mut evidence = vec![];
                let mut conflicts = vec![];
                if left
                    .content_type
                    .as_ref()
                    .into_iter()
                    .chain(right.content_type.as_ref())
                    .any(|v| !matches!(v.as_str(), "game" | "unknown"))
                    || matches!((&left.content_type,&right.content_type),(Some(a),Some(b)) if a!=b)
                {
                    conflicts.push(t!("core.source_content_types_differ_or").into());
                }
                let shared = left
                    .confirmed_ids
                    .iter()
                    .any(|(provider, id)| right.confirmed_ids.get(provider) == Some(id));
                if shared {
                    evidence.push(t!("core.both_records_share_a_user_confirmed").into());
                }
                for (provider, id) in &left.confirmed_ids {
                    if right
                        .confirmed_ids
                        .get(provider)
                        .is_some_and(|other| other != id)
                    {
                        conflicts.push(t!("core.different_confirmed_ids", provider = provider));
                    }
                }
                let exact = tokens[a] == tokens[b];
                if exact {
                    evidence.push(t!("core.normalized_source_titles_are_identical").into());
                } else {
                    evidence.push(t!("core.edition_aware_base_title_tokens_match").into());
                }
                let flags_a: BTreeSet<_> = tokens[a].iter().filter(|v| qualified(v)).collect();
                let flags_b: BTreeSet<_> = tokens[b].iter().filter(|v| qualified(v)).collect();
                if flags_a != flags_b {
                    conflicts.push(t!("core.edition_content_type_region_or_release").into());
                }
                if !flags_a.is_empty() || !flags_b.is_empty() {
                    conflicts.push(t!("core.special_edition_content_year_markers").into());
                }
                let confidence = if !conflicts.is_empty() {
                    Confidence::Review
                } else if shared {
                    Confidence::Verified
                } else if exact {
                    Confidence::Strong
                } else {
                    Confidence::Review
                };
                games.insert(game_pair);
                report.candidates.push(IdentityCandidate {
                    left: left.clone(),
                    right: right.clone(),
                    confidence,
                    evidence,
                    conflicts,
                    decision: None,
                });
            }
        }
    }
    report.candidates.sort_by(|a, b| {
        a.confidence
            .cmp(&b.confidence)
            .then(a.left.catalog_id.cmp(&b.left.catalog_id))
            .then(a.right.catalog_id.cmp(&b.right.catalog_id))
    });
    report
}
