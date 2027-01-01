use super::*;
use bohca_core::t;
impl Database {
    pub fn store_accounts(&self) -> Result<Vec<StoreAccount>> {
        let mut q = self.conn.prepare("SELECT source,account_key,label,state,last_sync,connection_mode,identity_kind,verified_at,complete,error FROM store_accounts")?;
        let rows = q.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get::<_, String>(3)?,
                r.get(4)?,
                r.get::<_, String>(5)?,
                r.get(6)?,
                r.get(7)?,
                r.get(8)?,
                r.get(9)?,
            ))
        })?;
        let mut result = Vec::new();
        for row in rows {
            let (
                source,
                account_key,
                label,
                state,
                last_sync,
                mode,
                identity_kind,
                verified_at,
                complete,
                error,
            ) = row?;
            let mode: ConnectionMode = serde_json::from_value(serde_json::Value::String(mode))?;
            let mut state: AccountState = serde_json::from_value(serde_json::Value::String(state))?;
            if mode == ConnectionMode::Manual && state != AccountState::NotConnected {
                state = AccountState::Unsupported;
            }
            result.push(StoreAccount {
                source: Source::parse(&source)?,
                account_key,
                label,
                state,
                last_sync,
                mode,
                identity_kind,
                verified_at,
                complete,
                error,
            });
        }
        Ok(result)
    }
    pub fn invalidate_account_sessions(&self) -> Result<()> {
        self.conn.execute("UPDATE store_accounts SET state='NeedsUserAction' WHERE connection_mode IN('legendary','gog_web','epic_native','amazon_native','xbox_store','itch_api') AND state IN('Connected','Connecting','Refreshing')",[])?;
        Ok(())
    }
    pub fn account_failure(
        &self,
        source: Source,
        state: AccountState,
        message: &str,
    ) -> Result<()> {
        ensure!(
            matches!(
                state,
                AccountState::Expired
                    | AccountState::NeedsUserAction
                    | AccountState::TemporarilyUnavailable
                    | AccountState::AuthenticatedLimited
            ),
            t!("database.invalid_failure_state")
        );
        self.conn.execute("UPDATE store_accounts SET state=?2,error=?3 WHERE source=?1 AND connection_mode IN('legendary','gog_web','epic_native','amazon_native','xbox_store','itch_api')",params![source.key(),format!("{state:?}"),message])?;
        Ok(())
    }
    pub fn disconnect_snapshot(&self, source: Source) -> Result<()> {
        ensure!(
            matches!(
                source,
                Source::Epic
                    | Source::Gog
                    | Source::Steam
                    | Source::Amazon
                    | Source::Xbox
                    | Source::Ubisoft
                    | Source::BattleNet
                    | Source::Itch
                    | Source::Ea
                    | Source::Rockstar
                    | Source::Others
            ),
            t!("database.no_snapshot_account_for_this_source")
        );
        self.conn.execute(
            "UPDATE store_accounts SET state='NotConnected',error=NULL WHERE source=?1",
            [source.key()],
        )?;
        Ok(())
    }
}
