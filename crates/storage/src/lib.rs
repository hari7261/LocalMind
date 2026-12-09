use rusqlite::{params, Connection};
use serde::Serialize;
use std::{path::Path, time::Duration};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum Error {
    #[error("Invalid input: {0}")]
    Invalid(&'static str),
    #[error("Conversation not found")]
    NotFound,
    #[error("Database schema is newer than this application")]
    FutureSchema,
    #[error("Database operation failed")]
    Sql(#[from] rusqlite::Error),
}

type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Serialize, PartialEq)]
pub struct Conversation {
    pub id: i64,
    pub title: String,
    pub updated_at: String,
}
#[derive(Debug, Serialize, PartialEq)]
pub struct Message {
    pub id: i64,
    pub role: String,
    pub content: String,
    pub created_at: String,
}

pub struct Store(Connection);
impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        Self::initialize(Connection::open(path)?)
    }
    fn initialize(mut conn: Connection) -> Result<Self> {
        conn.busy_timeout(Duration::from_secs(3))?;
        conn.pragma_update(None, "foreign_keys", true)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let version: i64 = tx.pragma_query_value(None, "user_version", |r| r.get(0))?;
        match version {
            0 => {
                tx.execute_batch(include_str!("../../../migrations/001_initial.sql"))?;
                
            }
            1..=7 => {}
            _ => return Err(Error::FutureSchema),
        }
        if version < 2 {
            tx.execute_batch(include_str!("../../../migrations/002_runtime.sql"))?;
            tx.pragma_update(None, "user_version", 2)?;
        }
        if version < 3 {
            tx.execute_batch(include_str!("../../../migrations/003_agents.sql"))?;
            tx.pragma_update(None,"user_version",3)?;
        }
        if version < 4 {
            tx.execute_batch(include_str!("../../../migrations/004_embeddings.sql"))?;
            tx.pragma_update(None,"user_version",4)?;
        }
        if version < 5 {
            tx.execute_batch(include_str!("../../../migrations/005_schedules.sql"))?;
            tx.pragma_update(None,"user_version",5)?;
        }
        if version < 6 {
            tx.execute_batch(include_str!("../../../migrations/006_graph.sql"))?;
            tx.pragma_update(None,"user_version",6)?;
        }
        if version < 7 {
            tx.execute_batch(include_str!("../../../migrations/007_long_replies.sql"))?;
            tx.pragma_update(None, "user_version", 7)?;
        }
        tx.commit()?;
        Ok(Self(conn))
    }
    pub fn list(&self) -> Result<Vec<Conversation>> {
        let mut stmt = self.0.prepare("SELECT id,title,updated_at FROM conversations ORDER BY updated_at DESC,id DESC LIMIT 500")?;
        let rows = stmt.query_map([], |r| Ok(Conversation { id:r.get(0)?, title:r.get(1)?, updated_at:r.get(2)? }))?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }
    pub fn create(&self, title: &str) -> Result<i64> {
        let title = validate(title, 120)?;
        self.0.execute("INSERT INTO conversations(title) VALUES (?1)", [title])?;
        Ok(self.0.last_insert_rowid())
    }
    pub fn rename(&self, id: i64, title: &str) -> Result<()> {
        let title = validate(title, 120)?;
        let n = self.0.execute("UPDATE conversations SET title=?1,updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id=?2", params![title,id])?;
        if n == 0 { return Err(Error::NotFound); }
        Ok(())
    }
    pub fn messages(&self, id: i64) -> Result<Vec<Message>> {
        self.ensure_exists(id)?;
        let mut stmt = self.0.prepare("SELECT id,role,content,created_at FROM (SELECT * FROM messages WHERE conversation_id=?1 ORDER BY id DESC LIMIT 500) ORDER BY id")?;
        let rows = stmt.query_map([id], |r| Ok(Message { id:r.get(0)?, role:r.get(1)?, content:r.get(2)?, created_at:r.get(3)? }))?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }
    pub fn append_user_message(&mut self, id: i64, content: &str) -> Result<()> {
        let content = validate(content, 16000)?;
        let tx = self.0.transaction()?;
        let n = tx.execute("UPDATE conversations SET updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id=?1", [id])?;
        if n == 0 { return Err(Error::NotFound); }
        tx.execute("INSERT INTO messages(conversation_id,role,content) VALUES (?1,'user',?2)", params![id,content])?;
        tx.commit()?;
        Ok(())
    }
    pub fn delete(&self, id: i64) -> Result<()> {
        if self.0.execute("DELETE FROM conversations WHERE id=?1", [id])? == 0 { return Err(Error::NotFound); }
        Ok(())
    }
    fn ensure_exists(&self, id: i64) -> Result<()> {
        let exists: bool = self.0.query_row("SELECT EXISTS(SELECT 1 FROM conversations WHERE id=?1)", [id], |r|r.get(0))?;
        if !exists { return Err(Error::NotFound); }
        Ok(())
    }
}
fn validate(value: &str, max: usize) -> Result<&str> {
    let value = value.trim();
    if value.is_empty() || value.chars().count() > max || value.contains('\0') {
        return Err(Error::Invalid("empty, too long or contains a null character"));
    }
    Ok(value)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn store() -> Store { Store::initialize(Connection::open_in_memory().unwrap()).unwrap() }
    #[test]
    fn create_rename_append_delete() {
        let mut db = store();
        let id = db.create("Research").unwrap();
        db.rename(id,"Offline research").unwrap();
        db.append_user_message(id,"My first prompt").unwrap();
        assert_eq!(db.list().unwrap()[0].title,"Offline research");
        assert_eq!(db.messages(id).unwrap()[0].content,"My first prompt");
        db.delete(id).unwrap();
        assert!(db.list().unwrap().is_empty());
        let count:i64=db.0.query_row("SELECT count(*) FROM messages",[],|r|r.get(0)).unwrap();
        assert_eq!(count,0);
    }
    #[test]
    fn rejects_invalid_data() {
        let mut db=store();
        assert!(matches!(db.create("  "),Err(Error::Invalid(_))));
        assert!(matches!(db.append_user_message(999,"hello"),Err(Error::NotFound)));
        assert!(matches!(db.create(&"x".repeat(121)),Err(Error::Invalid(_))));
    }
    #[test]
    fn rejects_future_schema() {
        let conn=Connection::open_in_memory().unwrap();
        conn.pragma_update(None,"user_version",99).unwrap();
        assert!(matches!(Store::initialize(conn),Err(Error::FutureSchema)));
    }
}

pub mod runtime;

pub mod agents;

pub mod backups;

pub mod embeddings;

pub mod schedules;

pub mod protected;

pub mod graph;
