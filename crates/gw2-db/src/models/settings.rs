//! Key-value settings the app keeps in its database (the API key, for one).

use rusqlite::OptionalExtension as _;

use crate::{Database, DbError};

/// The value stored under `key`, if any.
pub fn get(db: &Database, key: &str) -> Result<Option<String>, DbError> {
    Ok(db
        .conn()
        .query_row("SELECT value FROM settings WHERE key = ?1", [key], |row| {
            row.get(0)
        })
        .optional()?)
}

/// Store `value` under `key`, replacing what was there.
pub fn set(db: &Database, key: &str, value: &str) -> Result<(), DbError> {
    db.conn().execute(
        "INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)",
        [key, value],
    )?;
    Ok(())
}

/// Remove `key`; removing a missing key is fine.
pub fn remove(db: &Database, key: &str) -> Result<(), DbError> {
    db.conn()
        .execute("DELETE FROM settings WHERE key = ?1", [key])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_get_replace_remove() {
        let db = Database::in_memory().unwrap();
        assert_eq!(get(&db, "k").unwrap(), None);
        set(&db, "k", "one").unwrap();
        set(&db, "k", "two").unwrap();
        assert_eq!(get(&db, "k").unwrap().as_deref(), Some("two"));
        remove(&db, "k").unwrap();
        remove(&db, "k").unwrap();
        assert_eq!(get(&db, "k").unwrap(), None);
    }
}
