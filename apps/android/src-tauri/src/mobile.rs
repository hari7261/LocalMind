use crate::{
    documents::{extract, MAX_INPUT},
    store::{self, Conversation, Document, Message, Passage, Store},
};
use std::io::Read;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    MutexGuard,
};
use tauri::{plugin::PluginHandle, AppHandle, Manager, State, Wry};

struct Native(PluginHandle<Wry>);
#[derive(Default)]
struct Generation(AtomicBool);

#[derive(Serialize)]
struct GenerateRequest {
    prompt: String,
    sections: Vec<String>,
    question: String,
    words: usize,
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
fn history(store: State<'_, Store>, id: i64) -> Result<Vec<Message>> {
    let connection = db(&store)?;
    sql(store::messages(&connection, id))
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
async fn import_document(app: AppHandle) -> Result<Option<i64>> {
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
    if !staged.starts_with("localmind-import-") || !staged.ends_with(".part")
        || !staged.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.') {
        return Err("Invalid staged document".into());
    }
    let path = app.path().app_cache_dir().map_err(|e| e.to_string())?.join(staged);
    tauri::async_runtime::spawn_blocking(move || {
        let file = std::fs::File::open(&path).map_err(|e| e.to_string())?;
        // Unlink before parsing. The open file remains readable on Android and
        // an extraction error or process interruption cannot retain the import.
        std::fs::remove_file(path).map_err(|e| e.to_string())?;
        if name.len() > 200 || name.chars().any(|c| c.is_control() || c == '/' || c == '\\') {
            return Err("Invalid document name".into());
        }
        let mut bytes = Vec::new();
        file.take((MAX_INPUT + 1) as u64).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
        let extension = name
            .rsplit_once('.')
            .map(|(_, ext)| ext.to_ascii_lowercase())
            .ok_or("The document has no file extension")?;
        let text = extract(&extension, &bytes)?;
        let store = app.state::<Store>();
        let mut connection = db(&store)?;
        sql(store::insert_document(&mut connection, &name, &text)).map(Some)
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
    let (id, earlier, passages) = {
        let mut connection = db(&store)?;
        let sources = if let Some(document) = document {
            let passages = if summarize || crate::intent::whole_document_request(question) {
                sql(store::ordered_sections(&connection, document, -1))?
            } else {
                sql(store::passages(&connection, Some(document), question))?
            };
            if passages.is_empty() {
                return Err("No matching passages. Try another question or choose Summary.".into());
            }
            passages
        } else {
            Vec::new()
        };
        let (id, earlier) = sql(store::start_turn(
            &mut connection,
            id,
            question,
            continue_draft,
        ))?;
        (id, earlier, sources)
    };
    let whole =
        document.is_some() && (summarize || crate::intent::whole_document_request(question));
    let sections = if whole && passages.len() > 3 {
        passages.chunks(2).map(store::context).collect()
    } else {
        Vec::new()
    };
    let sources = if sections.is_empty() {
        store::context(&passages)
    } else {
        String::new()
    };
    let prompt = crate::prompt::chat_prompt(&earlier, question, &sources);
    let generated: Generated = app
        .state::<Native>()
        .0
        .run_mobile_plugin_async(
            "generate",
            GenerateRequest {
                prompt,
                sections,
                question: question.to_string(),
                words: crate::intent::requested_words(question).min(100_000),
                threads,
                limit,
            },
        )
        .await
        .map_err(|err| err.to_string())?;

    if !generated.text.trim().is_empty() {
        let mut body = generated.text;
        if !passages.is_empty() {
            let names = store::citations(&passages);
            body.push_str(&format!("\n\nRetrieved excerpts\n{names}"));
        }
        if generated.hit_limit {
            body.push_str("\n\n[Draft incomplete: generation stopped making progress or reached its resource budget.]");
        }
        if generated.stopped {
            body.push_str("\n\n[Generation stopped]");
        }
        let connection = db(&store)?;
        sql(store::save_answer(&connection, id, &body))?;
    }
    Ok(Turn {
        id,
        stopped: generated.stopped,
        hit_limit: generated.hit_limit,
    })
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
async fn catalog(app: AppHandle) -> Result<serde_json::Value> {
    app.state::<Native>()
        .0
        .run_mobile_plugin_async("catalog", ())
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn manage_pack(app: AppHandle, id: String, action: String) -> Result<serde_json::Value> {
    app.state::<Native>()
        .0
        .run_mobile_plugin_async(
            "managePack",
            serde_json::json!({ "id": id, "action": action }),
        )
        .await
        .map_err(|e| e.to_string())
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
            catalog,
            manage_pack,
        ])
        .run(tauri::generate_context!())
        .expect("LocalMind Android failed to start");
}
