use super::*;
impl Database {
    pub fn store_accounts(&self) -> Result<Vec<StoreAccount>> {
        let mut q = self
            .conn
            .prepare("SELECT source,account_key,label,state,last_sync FROM store_accounts")?;
        let rows = q.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get::<_, String>(3)?,
                r.get(4)?,
            ))
        })?;
        let mut result = Vec::new();
        for row in rows {
            let (source, account_key, label, state, last_sync) = row?;
            // This build has no authorized Epic/GOG login. Persisted/exported state
            // cannot manufacture a verified connection.
            let state = if state == "NotConnected" {
                AccountState::NotConnected
            } else {
                AccountState::Unsupported
            };
            result.push(StoreAccount {
                source: Source::parse(&source)?,
                account_key,
                label,
                state,
                last_sync,
            });
        }
        Ok(result)
    }
    pub fn disconnect_snapshot(&self, source: Source) -> Result<()> {
        ensure!(
            matches!(source, Source::Epic | Source::Gog | Source::Steam),
            "No snapshot account for this source"
        );
        self.conn.execute(
            "UPDATE store_accounts SET state='NotConnected',error=NULL WHERE source=?1",
            [source.key()],
        )?;
        Ok(())
    }
}
