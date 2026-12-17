//! Saved crafting plans in the player's order, each with its demands, its state and a
//! history of switches. Demands, state and changes are JSON that gw2-core writes and
//! reads; this crate only keeps them.

use rusqlite::params;

use crate::{Database, DbError};

/// A saved plan as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanRow {
    pub id: i64,
    pub demands: String,
    pub position: i64,
    pub state: String,
    pub created_at: i64,
}

/// One switch in a saved plan's history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangeRow {
    pub plan_id: i64,
    pub at: i64,
    pub change: String,
}

/// Save a new plan after the others; returns its id.
pub fn add(db: &Database, demands: &str, now: i64) -> Result<i64, DbError> {
    db.conn().execute(
        "INSERT INTO saved_plans (demands, position, created_at)
         VALUES (?1, (SELECT COALESCE(MAX(position), 0) + 1 FROM saved_plans), ?2)",
        params![demands, now],
    )?;
    Ok(db.conn().last_insert_rowid())
}

/// Every saved plan, in the player's order.
pub fn list(db: &Database) -> Result<Vec<PlanRow>, DbError> {
    let mut statement = db.conn().prepare(
        "SELECT id, demands, position, state, created_at FROM saved_plans
         ORDER BY position, id",
    )?;
    let rows = statement.query_map([], |row| {
        Ok(PlanRow {
            id: row.get(0)?,
            demands: row.get(1)?,
            position: row.get(2)?,
            state: row.get(3)?,
            created_at: row.get(4)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn set_state(db: &Database, id: i64, state: &str) -> Result<(), DbError> {
    db.conn().execute(
        "UPDATE saved_plans SET state = ?2 WHERE id = ?1",
        params![id, state],
    )?;
    Ok(())
}

pub fn set_demands(db: &Database, id: i64, demands: &str) -> Result<(), DbError> {
    db.conn().execute(
        "UPDATE saved_plans SET demands = ?2 WHERE id = ?1",
        params![id, demands],
    )?;
    Ok(())
}

/// Remove a saved plan and its history.
pub fn remove(db: &Database, id: i64) -> Result<(), DbError> {
    db.conn()
        .execute("DELETE FROM saved_plans WHERE id = ?1", [id])?;
    Ok(())
}

/// Put the saved plans in this order; plans not named keep their place after them.
pub fn reorder(db: &mut Database, ids: &[i64]) -> Result<(), DbError> {
    let tx = db.conn_mut().transaction()?;
    tx.execute(
        "UPDATE saved_plans SET position = position + ?1",
        [ids.len() as i64],
    )?;
    for (position, id) in ids.iter().enumerate() {
        tx.execute(
            "UPDATE saved_plans SET position = ?2 WHERE id = ?1",
            params![id, position as i64],
        )?;
    }
    tx.commit()?;
    Ok(())
}

pub fn add_change(db: &Database, plan_id: i64, at: i64, change: &str) -> Result<(), DbError> {
    db.conn().execute(
        "INSERT INTO saved_plan_changes (plan_id, at, change) VALUES (?1, ?2, ?3)",
        params![plan_id, at, change],
    )?;
    Ok(())
}

/// A saved plan's switches, the latest first.
pub fn changes(db: &Database, plan_id: i64) -> Result<Vec<ChangeRow>, DbError> {
    let mut statement = db.conn().prepare(
        "SELECT plan_id, at, change FROM saved_plan_changes WHERE plan_id = ?1
         ORDER BY at DESC, id DESC",
    )?;
    let rows = statement.query_map([plan_id], |row| {
        Ok(ChangeRow {
            plan_id: row.get(0)?,
            at: row.get(1)?,
            change: row.get(2)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_plans_keep_their_order_state_and_history() {
        let mut db = Database::in_memory().unwrap();
        let a = add(&db, "[[30704,1]]", 10).unwrap();
        let b = add(&db, "[[30684,2]]", 20).unwrap();
        let ids = |db: &Database| list(db).unwrap().iter().map(|g| g.id).collect::<Vec<_>>();
        assert_eq!(ids(&db), [a, b]);
        assert_eq!(list(&db).unwrap()[0].state, "{}");

        reorder(&mut db, &[b, a]).unwrap();
        assert_eq!(ids(&db), [b, a]);
        let c = add(&db, "[]", 30).unwrap();
        assert_eq!(ids(&db), [b, a, c]);

        set_state(&db, a, r#"{"switched":5}"#).unwrap();
        set_demands(&db, a, "[[30704,3]]").unwrap();
        let saved = list(&db).unwrap().into_iter().find(|g| g.id == a).unwrap();
        assert_eq!(
            (saved.demands.as_str(), saved.state.as_str()),
            ("[[30704,3]]", r#"{"switched":5}"#)
        );

        add_change(&db, a, 100, "first").unwrap();
        add_change(&db, a, 200, "second").unwrap();
        let history: Vec<String> = changes(&db, a)
            .unwrap()
            .into_iter()
            .map(|c| c.change)
            .collect();
        assert_eq!(history, ["second", "first"]);

        remove(&db, a).unwrap();
        assert_eq!(ids(&db), [b, c]);
        assert!(changes(&db, a).unwrap().is_empty());
    }
}
