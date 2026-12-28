use super::*;
use bohca_core::identity::{self, CandidateReport, IdentityRecord};
use bohca_core::t;

impl Database {
    pub fn identity_candidates(&self, include_rejected: bool) -> Result<CandidateReport> {
        let games = self.library()?;
        self.identity_candidates_for(&games, include_rejected)
    }
    pub fn identity_candidates_for(
        &self,
        games: &[Game],
        include_rejected: bool,
    ) -> Result<CandidateReport> {
        let mut ids: HashMap<String, BTreeMap<String, String>> = HashMap::new();
        let mut q=self.conn.prepare("SELECT game_id,provider,external_id FROM external_ids WHERE user_approved=1 LIMIT 200000")?;
        for row in q.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })? {
            let (game, provider, id) = row?;
            ids.entry(game).or_default().insert(provider, id);
        }
        let records: Vec<_> = games
            .iter()
            .flat_map(|game| {
                game.records.iter().map(|r| IdentityRecord {
                    catalog_id: r.id.clone(),
                    game_id: game.id.clone(),
                    source: r.source,
                    source_id: r.source_id.clone(),
                    title: r.title.clone(),
                    installed: r.installed,
                    owned: r.owned,
                    subscription: r.subscription,
                    confirmed_ids: ids.get(&game.id).cloned().unwrap_or_default(),
                    content_type: r.identities.get("content_type").cloned(),
                })
            })
            .collect();
        let mut report = identity::candidates(&records);
        let mut decisions: HashMap<(String, String), String> = HashMap::new();
        let mut q = self.conn.prepare_cached(
            "SELECT left_catalog, right_catalog, decision FROM identity_decisions",
        )?;
        for row in q.query_map([], |r| Ok(((r.get(0)?, r.get(1)?), r.get(2)?)))? {
            let (key, dec) = row?;
            decisions.insert(key, dec);
        }
        for candidate in &mut report.candidates {
            candidate.decision = decisions
                .get(&(
                    candidate.left.catalog_id.clone(),
                    candidate.right.catalog_id.clone(),
                ))
                .cloned();
        }
        report
            .candidates
            .retain(|c| include_rejected || c.decision.as_deref() != Some("rejected"));
        Ok(report)
    }
    pub fn decide_identity(&self, left: &str, right: &str, decision: Option<&str>) -> Result<()> {
        ensure!(
            left != right,
            t!("database.choose_different_catalog_records")
        );
        ensure!(
            matches!(decision, None | Some("rejected" | "later")),
            t!("database.unknown_identity_decision")
        );
        let (left, right) = if left < right {
            (left, right)
        } else {
            (right, left)
        };
        if let Some(decision) = decision {
            self.conn.execute("INSERT INTO identity_decisions VALUES(?1,?2,?3,?4) ON CONFLICT(left_catalog,right_catalog) DO UPDATE SET decision=excluded.decision,decided_at=excluded.decided_at",params![left,right,decision,now()])?;
        } else {
            self.conn.execute(
                "DELETE FROM identity_decisions WHERE left_catalog=?1 AND right_catalog=?2",
                params![left, right],
            )?;
        }
        Ok(())
    }
}
