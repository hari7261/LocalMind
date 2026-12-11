use crate::{
    documents::{extract, MAX_INPUT},
    store::{self, Conversation, Document, Passage, Store},
};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    MutexGuard,
};
use tauri::{plugin::PluginHandle, AppHandle, Manager, State, Wry};

struct Native(PluginHandle<Wry>);
#[derive(Default)]
struct Generation(AtomicBool);

#[derive(Serialize, Deserialize)]
struct GenerateRequest {
    prompt: String,
    sections: Vec<String>,
    question: String,
    words: usize,
    initial: String,
    #[serde(default)]
    creative: bool,
    threads: u32,
    limit: u32,
}

#[derive(Deserialize)]
struct Generated {
    text: String,
    stopped: bool,
    hit_limit: bool,
}

#[derive(Serialize, Deserialize)]
struct Progress {
    text: String,
    stage: String,
}

#[derive(Deserialize)]
struct PickedDocument {
    name: Option<String>,
    staged: Option<String>,
}

#[derive(Serialize)]
struct Turn {
    id: i64,
    stopped: bool,
    hit_limit: bool,
}

type Result<T> = std::result::Result<T, String>;

fn db(store: &Store) -> Result<MutexGuard<'_, Connection>> {
    store
        .0
        .lock()
        .map_err(|_| "Local database unavailable".into())
}

fn sql<T>(result: rusqlite::Result<T>) -> Result<T> {
    result.map_err(|err| err.to_string())
}

#[tauri::command]
fn chats(store: State<'_, Store>) -> Result<Vec<Conversation>> {
    let connection = db(&store)?;
    sql(store::conversations(&connection))
}

#[tauri::command]
fn history(store: State<'_, Store>, id: i64) -> Result<Vec<serde_json::Value>> {
    let connection = db(&store)?;
    let mut query = sql(connection.prepare(
        "SELECT role,body,source_document FROM messages WHERE conversation=? ORDER BY id",
    ))?;
    let rows = sql(query.query_map([id], |row| {
        Ok(serde_json::json!({
            "role":row.get::<_,String>(0)?, "body":row.get::<_,String>(1)?,
            "document":row.get::<_,Option<i64>>(2)?
        }))
    }))?;
    sql(rows.collect())
}

#[tauri::command]
fn cited_section(store: State<'_, Store>, document: i64, section: i64) -> Result<String> {
    let connection = db(&store)?;
    sql(connection
        .query_row(
            "SELECT text FROM passages WHERE document=? AND section=?",
            params![document, section],
            |r| r.get(0),
        )
        .optional())?
    .ok_or_else(|| "This document is no longer in the library.".into())
}

#[tauri::command]
fn remove_chat(store: State<'_, Store>, generation: State<'_, Generation>, id: i64) -> Result<()> {
    let connection = db(&store)?;
    if generation.0.load(Ordering::Acquire) {
        return Err("Stop generation before deleting chats".into());
    }
    sql(connection.execute("DELETE FROM conversations WHERE id=?", [id]))?;
    Ok(())
}

#[tauri::command]
fn library(store: State<'_, Store>) -> Result<Vec<Document>> {
    let connection = db(&store)?;
    sql(store::documents(&connection))
}

#[tauri::command]
fn preview(store: State<'_, Store>, id: i64) -> Result<Vec<Passage>> {
    let connection = db(&store)?;
    sql(store::preview(&connection, id))
}

#[tauri::command]
fn search(store: State<'_, Store>, query: String) -> Result<Vec<Passage>> {
    if query.trim().is_empty() || query.len() > 512 {
        return Err("Enter a search between 1 and 512 bytes".into());
    }
    let connection = db(&store)?;
    sql(store::passages(&connection, None, &query))
}

#[tauri::command]
fn remove_document(store: State<'_, Store>, id: i64) -> Result<()> {
    let mut connection = db(&store)?;
    sql(store::delete_document(&mut connection, id))
}

#[tauri::command]
async fn import_document(app: AppHandle) -> Result<Option<serde_json::Value>> {
    let picked: PickedDocument = app
        .state::<Native>()
        .0
        .run_mobile_plugin_async("pickDocument", ())
        .await
        .map_err(|err| err.to_string())?;
    let PickedDocument {
        name: Some(name),
        staged: Some(staged),
    } = picked
    else {
        return Ok(None);
    };
    if !staged.starts_with("localmind-import-")
        || !staged.ends_with(".part")
        || !staged
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.')
    {
        return Err("Invalid staged document".into());
    }
    let path = app
        .path()
        .app_cache_dir()
        .map_err(|e| e.to_string())?
        .join(&staged);
    tauri::async_runtime::spawn_blocking(move || {
        let file = std::fs::File::open(&path).map_err(|e| e.to_string())?;
        struct StagedFile(std::path::PathBuf);
        impl Drop for StagedFile {
            fn drop(&mut self) {
                let _ = std::fs::remove_file(&self.0);
            }
        }
        let _cleanup = StagedFile(path);
        if name.len() > 200
            || name
                .chars()
                .any(|c| c.is_control() || c == '/' || c == '\\')
        {
            return Err("Invalid document name".into());
        }
        let mut bytes = Vec::new();
        file.take((MAX_INPUT + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        let extension = name
            .rsplit_once('.')
            .map(|(_, ext)| ext.to_ascii_lowercase())
            .ok_or("The document has no file extension")?;
        let mut missing = Vec::new();
        let text = if extension == "pdf" {
            if bytes.len() > MAX_INPUT || !bytes.starts_with(b"%PDF-") {
                return Err("Invalid PDF".into());
            }
            let parsed = pdf_extract::extract_text_from_mem_by_pages(&bytes).unwrap_or_default();
            let readable: Vec<_> = parsed
                .iter()
                .enumerate()
                .filter(|(_, text)| !text.trim().is_empty())
                .map(|(i, _)| i)
                .collect();
            #[derive(Deserialize)]
            struct Ocr {
                pages: Vec<String>,
            }
            let ocr: Ocr =
                tauri::async_runtime::block_on(app.state::<Native>().0.run_mobile_plugin_async(
                    "pdfOcr",
                    serde_json::json!({"staged":staged,"readable":readable}),
                ))
                .map_err(|e| e.to_string())?;
            let mut result = String::new();
            for (i, scanned) in ocr.pages.iter().enumerate() {
                let text = parsed
                    .get(i)
                    .map(String::as_str)
                    .filter(|t| !t.trim().is_empty())
                    .unwrap_or(scanned);
                if text.trim().is_empty() {
                    missing.push(i + 1);
                    continue;
                }
                result.push_str(&format!("\nPage {}\n{}\n", i + 1, text));
            }
            crate::documents::check_output(result)?
        } else {
            extract(&extension, &bytes)?
        };
        let store = app.state::<Store>();
        let mut connection = db(&store)?;
        let id = sql(store::insert_document(&mut connection, &name, &text))?;
        Ok(Some(serde_json::json!({"id":id,"unreadable":missing})))
    })
    .await
    .map_err(|_| "Document extraction failed")?
}

struct TurnGuard<'a>(&'a AtomicBool);
impl Drop for TurnGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

#[tauri::command]
async fn ask(
    app: AppHandle,
    id: Option<i64>,
    question: String,
    document: Option<i64>,
    summarize: bool,
    continue_draft: Option<bool>,
    threads: u32,
    limit: u32,
) -> Result<Turn> {
    let continue_draft = continue_draft.unwrap_or(false);
    let question = question.trim();
    if question.is_empty() || question.chars().count() > 1200 || question.len() > 3200 {
        return Err("Enter a question of up to 1,200 characters and 3,200 bytes".into());
    }
    if !(1..=4).contains(&threads) || !(32..=1536).contains(&limit) {
        return Err("Invalid generation settings".into());
    }
    let generation = app.state::<Generation>();
    generation
        .0
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .map_err(|_| "LocalMind is already generating")?;
    let _guard = TurnGuard(&generation.0);
    let store = app.state::<Store>();
    let (id, request, citations) = {
        let mut connection = db(&store)?;
        let tx = sql(connection.transaction())?;
        let draft = if let Some(id) = id {
            sql(tx
                .query_row(
                    "SELECT request,citations,body FROM draft_jobs WHERE conversation=?",
                    [id],
                    |r| {
                        Ok((
                            r.get::<_, String>(0)?,
                            r.get::<_, String>(1)?,
                            r.get::<_, String>(2)?,
                        ))
                    },
                )
                .optional())?
        } else {
            None
        };
        let prepared = if let (Some(id), Some((json, citations, body))) = (id, draft) {
            if !continue_draft {
                return Err("Open the interrupted conversation to resume its draft.".into());
            }
            let mut request: GenerateRequest =
                serde_json::from_str(&json).map_err(|e| e.to_string())?;
            request.initial = body;
            (id, request, citations)
        } else {
            if continue_draft {
                return Err("There is no interrupted draft".into());
            }
            let whole = document.is_some()
                && (summarize || crate::intent::whole_document_request(question));
            let passages = match document {
                Some(doc) if whole => sql(store::ordered_sections(&tx, doc, -1))?,
                Some(doc) => sql(store::passages(&tx, Some(doc), question))?,
                None => Vec::new(),
            };
            if document.is_some() && passages.is_empty() {
                return Err("No supporting passage found in the selected document.".into());
            }
            let (id, earlier) = sql(store::start_turn_in(&tx, id, question, false))?;
            sql(tx.execute(
                "UPDATE conversations SET document=? WHERE id=?",
                params![document, id],
            ))?;
            let exact = match document {
                None => crate::intent::state_code_answer(question).or_else(|| crate::intent::linear_prediction(question)),
                Some(_) if !whole => crate::intent::exact_field(question, passages.iter().map(|p| p.text.as_str())),
                _ => None,
            };
            if let Some(mut answer) = exact {
                if !passages.is_empty() {
                    answer.push_str(&format!("\n\nRetrieved excerpts\n{}", store::citations(&passages)));
                }
                sql(store::save_answer(&tx, id, &answer))?;
                sql(tx.execute("UPDATE messages SET source_document=? WHERE id=?", params![document,tx.last_insert_rowid()]))?;
                sql(tx.commit())?;
                return Ok(Turn { id, stopped: false, hit_limit: false });
            }
            let sections: Vec<String> = if whole && passages.len() > 3 {
                passages.chunks(2).map(store::context).collect()
            } else {
                vec![]
            };
            let sources = if sections.is_empty() {
                store::context(&passages)
            } else {
                String::new()
            };
            let request = GenerateRequest {
                prompt: crate::prompt::chat_prompt(&earlier, question, &sources),
                sections,
                question: question.to_owned(),
                words: crate::intent::requested_words(question).min(100_000),
                threads,
                limit,
                initial: String::new(),
                creative: document.is_none() && crate::intent::creative_request(question),
            };
            let citations = store::citations(&passages);
            let json = serde_json::to_string(&request).map_err(|e| e.to_string())?;
            sql(store::save_answer(&tx, id, "[Draft in progress]"))?;
            let message = tx.last_insert_rowid();
            sql(tx.execute(
                "UPDATE messages SET source_document=? WHERE id=?",
                params![document, message],
            ))?;
            sql(tx.execute(
                "INSERT INTO draft_jobs(conversation,message,request,citations) VALUES(?,?,?,?)",
                params![id, message, json, citations],
            ))?;
            (id, request, citations)
        };
        sql(tx.commit())?;
        prepared
    };
    let native = app.state::<Native>();
    let mut saved = request.initial.clone();
    let mut generation = Box::pin(
        native
            .0
            .run_mobile_plugin_async::<Generated>("generate", request),
    );
    let generated = loop {
        match tokio::time::timeout(std::time::Duration::from_secs(2), generation.as_mut()).await {
            Ok(result) => break result.map_err(|e| e.to_string())?,
            Err(_) => {
                let progress: Progress = native
                    .0
                    .run_mobile_plugin_async("progress", ())
                    .await
                    .map_err(|e| e.to_string())?;
                if progress.stage == "generating"
                    && !progress.text.is_empty()
                    && saved != progress.text
                {
                    let connection = db(&store)?;
                    sql(connection.execute(
                        "UPDATE draft_jobs SET body=? WHERE conversation=?",
                        params![progress.text, id],
                    ))?;
                    saved = progress.text;
                }
            }
        }
    };
    let mut body = generated.text;
    if generated.stopped {
        body.push_str("\n\n[Generation stopped]");
    }
    if generated.hit_limit {
        body.push_str("\n\n[Draft incomplete: model stopped making progress or exhausted its resource budget.]");
    }
    if !citations.is_empty() {
        body.push_str(&format!("\n\nRetrieved excerpts\n{citations}"));
    }
    {
        let mut connection = db(&store)?;
        let tx = sql(connection.transaction())?;
        sql(tx.execute("UPDATE messages SET body=? WHERE id=(SELECT message FROM draft_jobs WHERE conversation=?)",params![body,id]))?;
        sql(tx.execute("DELETE FROM draft_jobs WHERE conversation=?", [id]))?;
        sql(tx.commit())?;
    }
    Ok(Turn {
        id,
        stopped: generated.stopped,
        hit_limit: generated.hit_limit,
    })
}

#[tauri::command]
fn conversation_state(store: State<'_, Store>, id: i64) -> Result<serde_json::Value> {
    let connection = db(&store)?;
    sql(connection.query_row("SELECT c.document,j.body FROM conversations c LEFT JOIN draft_jobs j ON j.conversation=c.id WHERE c.id=?",[id],|r| {
        Ok(serde_json::json!({"document":r.get::<_,Option<i64>>(0)?,"draft":r.get::<_,Option<String>>(1)?}))
    }))
}

#[tauri::command]
async fn progress(app: AppHandle) -> Result<Progress> {
    app.state::<Native>()
        .0
        .run_mobile_plugin_async("progress", ())
        .await
        .map_err(|err| err.to_string())
}

#[tauri::command]
async fn stop(app: AppHandle) -> Result<()> {
    let _: serde_json::Value = app
        .state::<Native>()
        .0
        .run_mobile_plugin_async("stop", ())
        .await
        .map_err(|err| err.to_string())?;
    Ok(())
}

#[tauri::command]
async fn share_chat(app: AppHandle, id: i64) -> Result<()> {
    let transcript = {
        let store = app.state::<Store>();
        let connection = db(&store)?;
        sql(store::transcript(&connection, id))?
    };
    let _: serde_json::Value = app
        .state::<Native>()
        .0
        .run_mobile_plugin_async("share", serde_json::json!({ "text": transcript }))
        .await
        .map_err(|err| err.to_string())?;
    Ok(())
}

#[tauri::mobile_entry_point]
pub fn run() {
    tauri::Builder::default()
        .plugin(
            tauri::plugin::Builder::<Wry>::new("local-engine")
                .setup(|app, api| {
                    let native =
                        api.register_android_plugin("com.localmind.android", "EnginePlugin")?;
                    app.manage(Native(native));
                    Ok(())
                })
                .build(),
        )
        .setup(|app| {
            let path = app.path().app_local_data_dir()?;
            std::fs::create_dir_all(&path)?;
            app.manage(Store::open(&path.join("localmind.db"))?);
            app.manage(Generation::default());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            chats,
            history,
            conversation_state,
            cited_section,
            remove_chat,
            library,
            preview,
            search,
            import_document,
            remove_document,
            ask,
            progress,
            stop,
            share_chat,
        ])
        .run(tauri::generate_context!())
        .expect("LocalMind Android failed to start");
}
