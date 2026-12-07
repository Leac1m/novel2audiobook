//! The `Store`: one SQLite connection behind a mutex, with embedded migrations.

use std::path::Path;
use std::sync::{LazyLock, Mutex, MutexGuard};

use rusqlite::{Connection, Transaction};
use rusqlite_migration::{M, Migrations};

use crate::error::{Result, StoreError};
use crate::paths::AppDirs;

/// Ordered, embedded migrations. Never edit a released migration; append a new one.
static MIGRATIONS: LazyLock<Migrations<'static>> =
    LazyLock::new(|| Migrations::new(vec![M::up(include_str!("../migrations/0001_init.sql"))]));

pub struct Store {
    conn: Mutex<Connection>,
    dirs: AppDirs,
}

fn configure(conn: &Connection) -> Result<()> {
    // `journal_mode` returns the resulting mode as a row, so it cannot go through `execute`.
    let _mode: String = conn.query_row("PRAGMA journal_mode = WAL", [], |r| r.get(0))?;
    conn.pragma_update(None, "foreign_keys", true)?;
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    conn.busy_timeout(std::time::Duration::from_secs(5))?;
    Ok(())
}

impl Store {
    /// Create the data directories, open `library.db` and migrate it to the latest schema.
    pub fn open(dirs: AppDirs) -> Result<Store> {
        dirs.ensure_created()?;
        let mut conn = Connection::open(dirs.library_db())?;
        configure(&conn)?;
        MIGRATIONS.to_latest(&mut conn)?;
        Ok(Store {
            conn: Mutex::new(conn),
            dirs,
        })
    }

    /// An in-memory database, for tests that do not need files. Directories are not created.
    pub fn open_in_memory(dirs: AppDirs) -> Result<Store> {
        let mut conn = Connection::open_in_memory()?;
        conn.pragma_update(None, "foreign_keys", true)?;
        MIGRATIONS.to_latest(&mut conn)?;
        Ok(Store {
            conn: Mutex::new(conn),
            dirs,
        })
    }

    pub fn dirs(&self) -> &AppDirs {
        &self.dirs
    }

    fn lock(&self) -> Result<MutexGuard<'_, Connection>> {
        self.conn.lock().map_err(|_| StoreError::Poisoned)
    }

    /// Run `f` with the connection.
    pub fn with_conn<T>(&self, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        f(&*self.lock()?)
    }

    /// Run `f` in one transaction: committed if it returns `Ok`, rolled back otherwise.
    pub fn with_tx<T>(&self, f: impl FnOnce(&Transaction<'_>) -> Result<T>) -> Result<T> {
        let mut guard = self.lock()?;
        let tx = guard.transaction()?;
        let out = f(&tx)?;
        tx.commit()?;
        Ok(out)
    }

    /// The schema version recorded in `PRAGMA user_version`.
    pub fn schema_version(&self) -> Result<u32> {
        self.with_conn(|c| Ok(c.query_row("PRAGMA user_version", [], |r| r.get(0))?))
    }
}

/// UTF-8 text for a path to store, or an error if the path cannot be represented.
pub(crate) fn path_text(p: &Path) -> Result<String> {
    p.to_str()
        .map(str::to_string)
        .ok_or_else(|| StoreError::InvalidData(format!("path is not valid UTF-8: {p:?}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrations_are_valid_and_run_from_empty() {
        MIGRATIONS.validate().expect("migrations validate");
        let s = Store::open_in_memory(AppDirs::at("/unused")).expect("open");
        assert_eq!(s.schema_version().expect("version"), 1);
        let tables: Vec<String> = s
            .with_conn(|c| {
                let mut st = c.prepare("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%' ORDER BY name")?;
                let rows = st.query_map([], |r| r.get(0))?.collect::<std::result::Result<Vec<String>, _>>()?;
                Ok(rows)
            })
            .expect("tables");
        assert_eq!(
            tables,
            vec![
                "books",
                "chapter_maps",
                "job_items",
                "jobs",
                "m4b_builds",
                "sections",
                "settings"
            ]
        );
    }

    #[test]
    fn open_creates_the_database_in_wal_mode_with_foreign_keys() {
        let t = tempfile::tempdir().expect("tempdir");
        let s = Store::open(AppDirs::at(t.path().join("data"))).expect("open");
        assert!(s.dirs().library_db().is_file());
        let (mode, fk): (String, i64) = s
            .with_conn(|c| {
                Ok((
                    c.query_row("PRAGMA journal_mode", [], |r| r.get(0))?,
                    c.query_row("PRAGMA foreign_keys", [], |r| r.get(0))?,
                ))
            })
            .expect("pragmas");
        assert_eq!((mode.as_str(), fk), ("wal", 1));
    }

    #[test]
    fn reopening_keeps_data_and_does_not_remigrate_destructively() {
        let t = tempfile::tempdir().expect("tempdir");
        let dirs = AppDirs::at(t.path().join("data"));
        {
            let s = Store::open(dirs.clone()).expect("open");
            s.with_conn(|c| Ok(c.execute("INSERT INTO settings VALUES ('k','1')", [])?))
                .expect("insert");
        }
        let s = Store::open(dirs).expect("reopen");
        let n: i64 = s
            .with_conn(|c| Ok(c.query_row("SELECT count(*) FROM settings", [], |r| r.get(0))?))
            .expect("count");
        assert_eq!(n, 1);
        assert_eq!(s.schema_version().expect("version"), 1);
    }

    #[test]
    fn a_failing_transaction_rolls_back() {
        let s = Store::open_in_memory(AppDirs::at("/unused")).expect("open");
        let r: Result<()> = s.with_tx(|tx| {
            tx.execute("INSERT INTO settings VALUES ('a','1')", [])?;
            Err(StoreError::InvalidData("boom".into()))
        });
        assert!(r.is_err());
        let n: i64 = s
            .with_conn(|c| Ok(c.query_row("SELECT count(*) FROM settings", [], |r| r.get(0))?))
            .expect("count");
        assert_eq!(n, 0);
    }
}
