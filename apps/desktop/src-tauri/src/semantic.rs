use crate::{AppStore,with_store,runtime::{Runtime,fingerprint},process_guard::{Guard,inference_budget}};
use localmind_storage::{runtime::{Model,Source},embeddings::EmbeddingStatus};
use std::{io::{Read,Write},path::Path,process::{Command,Stdio},sync::atomic::{AtomicBool,Ordering},thread,time::{Duration,Instant}};
use tauri::{AppHandle,Manager,State};
const SEP:&str="<#localmind-sep-4207#>";
fn verify(model:&Model)->Result<(),String>{
 let (size,hash)=fingerprint(Path::new(&model.path))?;
 if size!=model.bytes||hash!=model.sha256{return Err("Embedding model changed; re-register it".into())}Ok(())
}
fn embed(app:&AppHandle,model:&Model,texts:&[String],flag:&AtomicBool)->Result<Vec<Vec<f32>>,String>{
 if texts.is_empty()||texts.len()>4{return Err("Invalid embedding batch".into())}
 if flag.load(Ordering::SeqCst){return Err("Cancelled".into())}
 let binary=app.path().resource_dir().map_err(|e|e.to_string())?.join("native").join("llama-embedding.exe");
 if !binary.is_file(){return Err("Native embedding engine is not bundled".into())}
 let mut tmp=tempfile::NamedTempFile::new().map_err(|_|"Cannot create embedding input")?;
 let prompt=texts.iter().map(|s|s.replace(SEP," ").replace('\0',"")).collect::<Vec<_>>().join(SEP);
 tmp.write_all(prompt.as_bytes()).and_then(|_|tmp.flush()).map_err(|_|"Cannot write embedding input")?;
 let mut cmd=Command::new(binary);
 cmd.args(["-m",&model.path,"-f"]).arg(tmp.path()).args(["-ngl","0","-c","4096","-b","4096","-ub","4096","-t","2","--pooling","mean","--embd-normalize","2","--embd-separator",SEP,"--embd-output-format","array","--log-disable"]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
 #[cfg(windows)] {use std::os::windows::process::CommandExt;cmd.creation_flags(0x08000000);}
 let mut child=Guard::spawn(&mut cmd,inference_budget()?)?;
 let output=child.child.stdout.take().ok_or("Missing embedding output")?;
 let reader=thread::spawn(move||{let mut buf=Vec::new();output.take(2_000_000).read_to_end(&mut buf).map(|_|buf)});
 let start=Instant::now();
 let result=loop{
  if flag.load(Ordering::SeqCst){break Err("Cancelled".to_string())}
  if start.elapsed()>Duration::from_secs(120){break Err("Embedding timed out".into())}
  match child.child.try_wait(){Ok(Some(s)) if s.success()=>break Ok(()),Ok(Some(_))=>break Err("Embedding engine failed".into()),Ok(None)=>thread::sleep(Duration::from_millis(50)),Err(_)=>break Err("Cannot monitor embedding engine".into())}
 };
 drop(child);
 let raw=reader.join().map_err(|_|"Embedding reader failed")?.map_err(|_|"Embedding output failed")?;
 result?;
 let vectors:Vec<Vec<f32>>=serde_json::from_slice(&raw).map_err(|_|"Embedding engine did not return a JSON array")?;
 if vectors.len()!=texts.len(){return Err("Embedding count mismatch".into())}
 vectors.iter().map(|v|localmind_storage::embeddings::normalized(v).map_err(|e|e.to_string())).collect()
}
pub fn retrieve(app:&AppHandle,id:i64,query:&str,flag:&AtomicBool)->Result<Vec<Source>,String>{
 crate::persistent::evict(app)?;
 let model=with_store(app.state::<AppStore>(),|s|s.model(id))?;
 verify(&model)?;
 let status=with_store(app.state::<AppStore>(),|s|s.embedding_status(&model.sha256))?;
 if status.indexed==0{return Err("Build a semantic index for the selected model first".into())}
 let vectors=embed(app,&model,&[query.chars().take(1800).collect()],flag)?;
 with_store(app.state::<AppStore>(),|s|s.hybrid_retrieve(&model.sha256,query,&vectors[0]))
}
#[tauri::command]pub fn embedding_status(state:State<'_,AppStore>,model_id:i64)->Result<EmbeddingStatus,String>{with_store(state,|s|{let m=s.model(model_id)?;s.embedding_status(&m.sha256)})}
#[tauri::command]pub async fn index_document(app:AppHandle,document_id:i64,model_id:i64)->Result<usize,String>{
 tauri::async_runtime::spawn_blocking(move||{
  let runtime=app.state::<Runtime>();let lease=runtime.acquire()?;
  crate::persistent::evict(&app)?;
  let model=with_store(app.state::<AppStore>(),|s|s.model(model_id))?;verify(&model)?;
  let chunks=with_store(app.state::<AppStore>(),|s|s.embedding_chunks(document_id,&model.sha256))?;
  let mut count=0;
  // Commit small batches; rerunning resumes the next unindexed chunks.
  for batch in chunks[..chunks.len().min(64)].chunks(4){
   let texts=batch.iter().map(|c|c.body.clone()).collect::<Vec<_>>();
   let vectors=embed(&app,&model,&texts,&lease.flag)?;
   let rows=batch.iter().zip(vectors).map(|(c,v)|(c.id,v)).collect::<Vec<_>>();
   with_store(app.state::<AppStore>(),|s|s.save_embeddings(&model.sha256,&rows))?;
   count+=rows.len();
  }
  Ok(count)
 }).await.map_err(|e|e.to_string())?
}
#[tauri::command]pub async fn hybrid_search(app:AppHandle,model_id:i64,query:String)->Result<Vec<Source>,String>{
 if query.trim().is_empty()||query.chars().count()>1800{return Err("Query must contain 1–1800 characters".into())}
 tauri::async_runtime::spawn_blocking(move||{let runtime=app.state::<Runtime>();let lease=runtime.acquire()?;retrieve(&app,model_id,&query,&lease.flag)}).await.map_err(|e|e.to_string())?
}
