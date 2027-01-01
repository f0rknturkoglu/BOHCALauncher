use crate::Database;
use anyhow::Result;
use bohca_core::frames::{GameRate, Measured};
use rusqlite::params;

impl Database {
    pub fn save_frame_rate(&self, session: &str, rate: GameRate) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO frame_rates SELECT id,?2,?3,?4 FROM play_sessions WHERE id=?1",
            params![session, rate.average, rate.low, rate.seconds],
        )?;
        Ok(())
    }

    /// How the last sessions of a game ran, the newest first.
    pub fn frame_rates(&self, game: &str) -> Result<Vec<Measured>> {
        let mut query = self.conn.prepare_cached(
            "SELECT s.started_at,f.average,f.low,f.seconds FROM frame_rates f JOIN play_sessions s ON s.id=f.session_id WHERE s.game_id=?1 ORDER BY s.started_at DESC,s.id LIMIT 12",
        )?;
        let rates = query
            .query_map([game], |r| {
                Ok(Measured {
                    started_at: r.get(0)?,
                    rate: GameRate {
                        average: r.get(1)?,
                        low: r.get(2)?,
                        seconds: r.get(3)?,
                    },
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rates)
    }
}
