use crate::{AppStore,with_store,runtime::{Runtime,fingerprint}};
use localmind_storage::{runtime::{Model,Source},embeddings::EmbeddingStatus};
use std::{path::Path,sync::atomic::AtomicBool};
use tauri::{AppHandle,Manager,State};
fn verify(model:&Model)->Result<(),String>{
 let (size,hash)=fingerprint(Path::new(&model.path))?;
 if size!=model.bytes||hash!=model.sha256{return Err("Embedding model changed; re-register it".into())}Ok(())
}
fn index_key(model:&Model)->String{format!("{}:native-default-pool-v2",model.sha256)}
fn embed(app:&AppHandle,model:&Model,texts:&[String],flag:&AtomicBool)->Result<Vec<Vec<f32>>,String>{
 crate::persistent::embed_batch(&crate::persistent::binary(app)?,model,texts,flag)
}
pub fn retrieve(app:&AppHandle,id:i64,query:&str,flag:&AtomicBool)->Result<Vec<Source>,String>{
 crate::persistent::evict(app)?;
 let model=with_store(app.state::<AppStore>(),|s|s.model(id))?;
 verify(&model)?;
 let status=with_store(app.state::<AppStore>(),|s|s.embedding_status(&index_key(&model)))?;
 if status.indexed==0{return Err("Build a semantic index for the selected model first".into())}
 let vectors=embed(app,&model,&[query.chars().take(1800).collect()],flag)?;
 with_store(app.state::<AppStore>(),|s|s.hybrid_retrieve(&index_key(&model),query,&vectors[0]))
}
#[tauri::command]pub fn embedding_status(state:State<'_,AppStore>,model_id:i64)->Result<EmbeddingStatus,String>{with_store(state,|s|{let m=s.model(model_id)?;s.embedding_status(&index_key(&m))})}
#[tauri::command]pub async fn index_document(app:AppHandle,document_id:i64,model_id:i64)->Result<usize,String>{
 tauri::async_runtime::spawn_blocking(move||{
  let runtime=app.state::<Runtime>();let lease=runtime.acquire()?;
  crate::persistent::evict(&app)?;
  let model=with_store(app.state::<AppStore>(),|s|s.model(model_id))?;verify(&model)?;
  let chunks=with_store(app.state::<AppStore>(),|s|s.embedding_chunks(document_id,&index_key(&model)))?;
  let mut count=0;
  // Commit small batches; rerunning resumes the next unindexed chunks.
  for batch in chunks[..chunks.len().min(64)].chunks(4){
   let texts=batch.iter().map(|c|c.body.clone()).collect::<Vec<_>>();
   let vectors=embed(&app,&model,&texts,&lease.flag)?;
   let rows=batch.iter().zip(vectors).map(|(c,v)|(c.id,v)).collect::<Vec<_>>();
   with_store(app.state::<AppStore>(),|s|s.save_embeddings(&index_key(&model),&rows))?;
   count+=rows.len();
  }
  Ok(count)
 }).await.map_err(|e|e.to_string())?
}
#[tauri::command]pub async fn hybrid_search(app:AppHandle,model_id:i64,query:String)->Result<Vec<Source>,String>{
 if query.trim().is_empty()||query.chars().count()>1800{return Err("Query must contain 1–1800 characters".into())}
 tauri::async_runtime::spawn_blocking(move||{let runtime=app.state::<Runtime>();let lease=runtime.acquire()?;retrieve(&app,model_id,&query,&lease.flag)}).await.map_err(|e|e.to_string())?
}
