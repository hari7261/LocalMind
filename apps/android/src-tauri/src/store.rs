use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::{path::Path, sync::Mutex};

pub struct Store(pub Mutex<Connection>);
type Result<T> = rusqlite::Result<T>;

#[derive(Serialize)]
pub struct Conversation {
    id: i64,
    title: String,
}

#[derive(Serialize)]
pub struct Message {
    pub(crate) role: String,
    pub(crate) body: String,
}

#[derive(Serialize)]
pub struct Document {
    id: i64,
    name: String,
}

#[derive(Deserialize, Serialize)]
pub struct Passage {
    name: String,
    section: i64,
    pub(crate) text: String,
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        let db = Connection::open(path)?;
        db.execute_batch("PRAGMA foreign_keys=ON; PRAGMA journal_mode=WAL;")?;
        let version: i64 = db.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if version == 0 {
            db.execute_batch(
                "BEGIN;
                 CREATE TABLE conversations(id INTEGER PRIMARY KEY, title TEXT NOT NULL);
                 CREATE TABLE messages(id INTEGER PRIMARY KEY, conversation INTEGER NOT NULL
                   REFERENCES conversations(id) ON DELETE CASCADE, role TEXT NOT NULL, body TEXT NOT NULL);
                 CREATE INDEX conversation_messages ON messages(conversation,id);
                 CREATE TABLE documents(id INTEGER PRIMARY KEY, name TEXT NOT NULL);
                 CREATE VIRTUAL TABLE passages USING fts5(document UNINDEXED, section UNINDEXED, text,
                   tokenize='unicode61');
                 PRAGMA user_version=1;
                 COMMIT;"
            )?;
        }
        if version > 3 {
            return Err(rusqlite::Error::InvalidQuery);
        }
        if version < 2 {
            db.execute_batch("BEGIN;
                ALTER TABLE conversations ADD COLUMN document INTEGER REFERENCES documents(id) ON DELETE SET NULL;
                CREATE TABLE draft_jobs(
                    conversation INTEGER PRIMARY KEY REFERENCES conversations(id) ON DELETE CASCADE,
                    message INTEGER NOT NULL REFERENCES messages(id) ON DELETE CASCADE,
                    request TEXT NOT NULL, citations TEXT NOT NULL, body TEXT NOT NULL DEFAULT '');
                PRAGMA user_version=2; COMMIT;")?;
        }
        if version < 3 {
            db.execute_batch("BEGIN;
                ALTER TABLE messages ADD COLUMN source_document INTEGER REFERENCES documents(id) ON DELETE SET NULL;
                PRAGMA user_version=3; COMMIT;")?;
        }
        Ok(Self(Mutex::new(db)))
    }
}

pub fn conversations(db: &Connection) -> Result<Vec<Conversation>> {
    let mut query = db.prepare("SELECT id,title FROM conversations ORDER BY id DESC")?;
    let rows = query.query_map([], |r| {
        Ok(Conversation {
            id: r.get(0)?,
            title: r.get(1)?,
        })
    })?;
    rows.collect()
}

pub fn messages(db: &Connection, id: i64) -> Result<Vec<Message>> {
    let mut query =
        db.prepare("SELECT role,body FROM messages WHERE conversation=? ORDER BY id")?;
    let rows = query.query_map([id], |r| {
        Ok(Message {
            role: r.get(0)?,
            body: r.get(1)?,
        })
    })?;
    rows.collect()
}

pub fn start_turn(
    db: &mut Connection,
    id: Option<i64>,
    question: &str,
    continue_draft: bool,
) -> Result<(i64, Vec<Message>)> {
    let tx = db.transaction()?;
    let result = start_turn_in(&tx, id, question, continue_draft)?;
    tx.commit()?;
    Ok(result)
}

pub fn start_turn_in(
    tx: &Connection,
    id: Option<i64>,
    question: &str,
    continue_draft: bool,
) -> Result<(i64, Vec<Message>)> {
    let id = match id {
        Some(id) => id,
        None => {
            let title: String = question.chars().take(55).collect();
            tx.execute("INSERT INTO conversations(title) VALUES(?)", [title])?;
            tx.last_insert_rowid()
        }
    };
    let mut query =
        tx.prepare("SELECT role,body FROM messages WHERE conversation=? ORDER BY id DESC LIMIT 6")?;
    let recent = query
        .query_map([id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?
        .collect::<Result<Vec<_>>>()?;
    drop(query);
    let history = recent
        .into_iter()
        .enumerate()
        .rev()
        .map(|(index, (role, body))| {
            let body = if continue_draft && index == 0 && role == "assistant" {
                let draft = body
                    .split("\n\nRetrieved excerpts\n")
                    .next()
                    .unwrap_or(&body);
                draft[draft.ceil_char_boundary(draft.len().saturating_sub(3000))..].to_owned()
            } else {
                body.chars().take(if index < 2 { 1600 } else { 240 }).collect()
            };
            Message { role, body }
        })
        .collect();
    tx.execute(
        "INSERT INTO messages(conversation,role,body) VALUES(?,'user',?)",
        params![id, question],
    )?;
    Ok((id, history))
}

pub fn save_answer(db: &Connection, id: i64, body: &str) -> Result<()> {
    db.execute(
        "INSERT INTO messages(conversation,role,body) VALUES(?,'assistant',?)",
        params![id, body],
    )?;
    Ok(())
}

pub fn documents(db: &Connection) -> Result<Vec<Document>> {
    let mut query = db.prepare("SELECT id,name FROM documents ORDER BY id DESC")?;
    let rows = query.query_map([], |r| {
        Ok(Document {
            id: r.get(0)?,
            name: r.get(1)?,
        })
    })?;
    rows.collect()
}

pub fn insert_document(db: &mut Connection, name: &str, text: &str) -> Result<i64> {
    let tx = db.transaction()?;
    tx.execute("INSERT INTO documents(name) VALUES(?)", [name])?;
    let id = tx.last_insert_rowid();
    let chars: Vec<char> = text.chars().collect();
    {
        let mut insert = tx.prepare("INSERT INTO passages(document,section,text) VALUES(?,?,?)")?;
        for (section, start) in (0..chars.len()).step_by(520).enumerate() {
            let end = (start + 620).min(chars.len());
            let piece: String = chars[start..end].iter().collect();
            let ordinal = section as i64 + 1;
            insert.execute(params![id, ordinal, piece])?;
            if end == chars.len() {
                break;
            }
        }
    }
    tx.commit()?;
    Ok(id)
}

pub fn delete_document(db: &mut Connection, id: i64) -> Result<()> {
    let tx = db.transaction()?;
    tx.execute("DELETE FROM passages WHERE document=?", [id])?;
    tx.execute("DELETE FROM documents WHERE id=?", [id])?;
    tx.commit()
}

pub fn passages(db: &Connection, id: Option<i64>, question: &str) -> Result<Vec<Passage>> {
    let tokens: Vec<_> = question
        .split(|c: char| !c.is_alphanumeric())
        .filter(|term| term.chars().count() > 1)
        .take(24)
        .map(|term| format!("\"{term}\""))
        .collect();
    let filter = if id.is_some() { " AND d.id=?1" } else { "" };
    let projection = "SELECT d.name,p.section,p.text FROM passages p
                      JOIN documents d ON d.id=p.document";
    let sql = if tokens.is_empty() {
        format!("{projection} WHERE 1=1{filter} ORDER BY d.id DESC,p.rowid LIMIT 3")
    } else {
        let parameter = if id.is_some() { "?2" } else { "?1" };
        format!("{projection} WHERE passages MATCH {parameter}{filter} ORDER BY rank LIMIT 3")
    };
    let mut query = db.prepare(&sql)?;
    let decode = |r: &rusqlite::Row<'_>| {
        Ok(Passage {
            name: r.get(0)?,
            section: r.get(1)?,
            text: r.get(2)?,
        })
    };
    match (id, tokens.is_empty()) {
        (Some(id), true) => query.query_map([id], decode)?.collect(),
        (None, true) => query.query_map([], decode)?.collect(),
        (Some(id), false) => query
            .query_map(params![id, tokens.join(" OR ")], decode)?
            .collect(),
        (None, false) => query.query_map([tokens.join(" OR ")], decode)?.collect(),
    }
}

#[cfg(target_os = "android")]
pub fn context(passages: &[Passage]) -> String {
    passages
        .iter()
        .enumerate()
        .map(|(i, p)| {
            format!(
                "[{}] {} (section {})\n{}\n",
                i + 1,
                p.name,
                p.section,
                p.text
            )
        })
        .collect()
}

#[cfg(target_os = "android")]
pub fn citations(passages: &[Passage]) -> String {
    passages
        .iter()
        .enumerate()
        .map(|(i, p)| format!("[{}] {} (section {})", i + 1, p.name, p.section))
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn preview(db: &Connection, id: i64) -> Result<Vec<Passage>> {
    ordered_sections(db, id, 12)
}

pub fn ordered_sections(db: &Connection, id: i64, maximum: i64) -> Result<Vec<Passage>> {
    let mut query = db.prepare(
        "SELECT d.name,p.section,p.text FROM passages p
        JOIN documents d ON d.id=p.document WHERE d.id=? ORDER BY p.rowid LIMIT ?2",
    )?;
    let rows = query.query_map(params![id, maximum], |r| {
        Ok(Passage {
            name: r.get(0)?,
            section: r.get(1)?,
            text: r.get(2)?,
        })
    })?;
    rows.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn continuing_a_draft_uses_its_ending_without_changing_saved_history() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE conversations(id INTEGER PRIMARY KEY, title TEXT);
            CREATE TABLE messages(id INTEGER PRIMARY KEY, conversation INTEGER, role TEXT, body TEXT);").unwrap();
        let (id, _) = start_turn(&mut db, None, "Draft a chapter", false).unwrap();
        let draft = format!("{}The final line.", "é".repeat(1800));
        save_answer(&db, id, &draft).unwrap();

        let (_, history) = start_turn(&mut db, Some(id), "Continue the draft", true).unwrap();
        let ending = &history.last().unwrap().body;
        assert!(ending.ends_with("The final line."));
        assert!(ending.len() <= 3000);
        assert_eq!(messages(&db, id).unwrap()[1].body, draft);
    }

    #[test]
    fn restart_retrieval_and_deletion() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("localmind.db");
        let (chat, doc) = {
            let store = Store::open(&path).unwrap();
            let mut db = store.0.lock().unwrap();
            let (chat, _) = start_turn(&mut db, None, "What is the launch code?", false).unwrap();
            save_answer(&db, chat, "Orchid").unwrap();
            let doc = insert_document(&mut db, "Notes.txt", "The launch code is Orchid.").unwrap();
            insert_document(&mut db, "Other.txt", "Orchid is also a flower.").unwrap();
            (chat, doc)
        };
        let store = Store::open(&path).unwrap();
        let mut db = store.0.lock().unwrap();
        assert_eq!(messages(&db, chat).unwrap()[1].body, "Orchid");
        let found = passages(&db, Some(doc), "Orchid \" OR **").unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "Notes.txt");
        assert_eq!(preview(&db, doc).unwrap()[0].section, 1);
        assert_eq!(documents(&db).unwrap().len(), 2);
        assert_eq!(conversations(&db).unwrap().len(), 1);
        delete_document(&mut db, doc).unwrap();
        assert!(passages(&db, Some(doc), "Orchid").unwrap().is_empty());
        db.execute("DELETE FROM conversations WHERE id=?", [chat])
            .unwrap();
        assert!(messages(&db, chat).unwrap().is_empty());
    }
}

#[cfg(target_os = "android")]
pub fn transcript(db: &Connection, id: i64) -> Result<String> {
    let mut text = String::new();
    for message in messages(db, id)? {
        text.push_str(&format!("{}\n{}\n\n", message.role, message.body));
        if text.len() > 180_000 {
            text.truncate(text.floor_char_boundary(180_000));
            text.push_str("\n[Transcript truncated for Android sharing]");
            break;
        }
    }
    Ok(text)
}
