#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#[path = "../../../../shared/intent.rs"]
mod intent;
mod runtime;
mod packs;
mod document_worker;
mod agent;
mod process_guard;
mod backup;
mod semantic;
mod ocr;
mod scheduler;
mod vault;
mod persistent;
mod graph;
mod worker_security;
use localmind_storage::{Conversation, Message, Store};
use serde::Serialize;
use std::sync::Mutex;
use tauri::{Manager, State};

type AppStore = Mutex<Store>;
fn with_store<T>(state: State<'_, AppStore>, f: impl FnOnce(&mut Store) -> Result<T, localmind_storage::Error>) -> Result<T,String> {
    let mut db = state.lock().map_err(|_| "Storage unavailable; restart the app".to_string())?;
    f(&mut db).map_err(|e| e.to_string())
}
#[tauri::command]
fn list_conversations(state: State<'_,AppStore>) -> Result<Vec<Conversation>,String> { with_store(state,|db| db.list()) }
#[tauri::command]
fn create_conversation(state: State<'_,AppStore>, title: String) -> Result<i64,String> { with_store(state,|db| db.create(&title)) }
#[tauri::command]
fn rename_conversation(state: State<'_,AppStore>, id: i64, title: String) -> Result<(),String> { with_store(state,|db| db.rename(id,&title)) }
#[tauri::command]
fn list_messages(state: State<'_,AppStore>, id:i64) -> Result<Vec<Message>,String> { with_store(state,|db| db.messages(id)) }
#[tauri::command]
fn append_prompt(state: State<'_,AppStore>, id:i64, content:String) -> Result<(),String> { with_store(state,|db| db.append_user_message(id,&content)) }
#[tauri::command]
fn delete_conversation(state: State<'_,AppStore>, id:i64) -> Result<(),String> { with_store(state,|db| db.delete(id)) }
#[derive(Serialize)]
struct SystemInfo { os: &'static str, architecture: &'static str, available_threads: Option<usize>, version: &'static str,total_memory:Option<u64>,available_memory:Option<u64> }
#[tauri::command]
fn system_info() -> SystemInfo { let memory=process_guard::memory_status().ok();SystemInfo { os: std::env::consts::OS, architecture:std::env::consts::ARCH, available_threads:std::thread::available_parallelism().ok().map(|n|n.get()), version:env!("CARGO_PKG_VERSION"),total_memory:memory.map(|m|m.0),available_memory:memory.map(|m|m.1) } }
fn main() {
    let mut args=std::env::args();
    let _=args.next();
    if args.next().as_deref()==Some("--parse-document") {
        if let Err(e)=worker_security::lockdown(){let _=serde_json::to_writer(std::io::stdout().lock(),&Err::<String,String>(e));return;}
        document_worker::entry(args.next().as_deref().unwrap_or(""));
        return;
    }
    if std::env::args().nth(1).as_deref()==Some("--worker-security-probe"){
        let result=worker_security::lockdown().and_then(|_|{
            let path=std::env::args().nth(2).ok_or("Missing probe file")?;
            if std::fs::OpenOptions::new().write(true).open(path).is_ok(){Err("Low-integrity write unexpectedly succeeded".into())}else{Ok("write-denied")}
        });
        println!("{}",serde_json::to_string(&result).unwrap_or_default());
        std::process::exit(if result.is_ok(){0}else{1});
    }
    tauri::Builder::default()
        .setup(|app| {
            let dir=app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let lock=std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).open(dir.join("workspace.lock"))?;
            fs2::FileExt::try_lock_exclusive(&lock).map_err(|_|std::io::Error::new(std::io::ErrorKind::AlreadyExists,"LocalMind is already running"))?;
            app.manage(lock);
            let store=vault::open_workspace(&dir).map_err(std::io::Error::other)?;
            store.interrupt_runs()?;
            store.interrupt_agent_runs()?;
            app.manage(Mutex::new(store));
            app.manage(runtime::Runtime::new());
            scheduler::start(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![packs::model_catalog,packs::install_pack,list_conversations,create_conversation,rename_conversation,list_messages,append_prompt,delete_conversation,system_info,runtime::engine_status,runtime::list_models,runtime::import_model,runtime::remove_model,runtime::list_documents,runtime::import_document,runtime::delete_document,runtime::search_documents,runtime::message_sources,runtime::list_workflows,runtime::create_workflow,runtime::list_runs,runtime::cancel_generation,runtime::generate_reply,runtime::run_workflow,runtime::workflow_step_outputs,agent::list_agents,agent::create_agent,agent::delete_agent,agent::list_agent_runs,agent::agent_steps,agent::run_agent,backup::create_backup,backup::list_backups,backup::verify_backup,backup::restore_backup,semantic::index_document,semantic::hybrid_search,semantic::embedding_status,runtime::bundled_model_available,runtime::register_bundled_model,scheduler::list_schedules,scheduler::create_schedule,scheduler::delete_schedule,vault::vault_status,vault::remove_legacy_copy,persistent::unload_model,persistent::cache_status,graph::create_graph,graph::get_graph,graph::get_trace,persistent::benchmark_model,runtime::bundled_embedding_available,runtime::register_bundled_embedding])
        .run(tauri::generate_context!())
        .expect("LocalMind startup failed");
}
