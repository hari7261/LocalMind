//! A single resident native inference model, private pipe protocol and bounded lifetime.
use crate::{runtime::{Runtime,fingerprint},process_guard::{Guard,inference_budget}};
use localmind_storage::runtime::Model;
use serde::Serialize;
use std::{fs::{File,OpenOptions},io::{Read,Write},path::{Path,PathBuf},process::{ChildStdin,Command,Stdio},sync::{atomic::{AtomicBool,Ordering},mpsc::{self,Receiver,RecvTimeoutError}},thread,time::{Duration,Instant}};
use tauri::{AppHandle,Manager,Emitter,State};

const IDLE:Duration=Duration::from_secs(120);
const TIMEOUT:Duration=Duration::from_secs(300);
const MAX_OUTPUT:usize=128*1024;
#[derive(Clone,Serialize)]struct Chunk{conversation_id:i64,text:String}
#[derive(Serialize)]pub struct CacheStatus{loaded:bool,model_name:Option<String>,busy:bool}
pub struct Worker{
 guard:Guard, input:ChildStdin, rx:Receiver<Result<(u8,Vec<u8>),String>>,
 limited:bool, model:Model, last_used:Instant, _model_lock:File,
}
fn read_frame(reader:&mut impl Read)->Result<(u8,Vec<u8>),String>{
 let mut hdr=[0u8;5];reader.read_exact(&mut hdr).map_err(|_|"Native worker disconnected")?;
 let n=u32::from_le_bytes(hdr[1..].try_into().unwrap()) as usize;
 if n>65536||hdr[0]>5||matches!(hdr[0],0|2|5)&&n!=0{return Err("Invalid native frame".into())}
 let mut data=vec![0;n];reader.read_exact(&mut data).map_err(|_|"Truncated native frame")?;Ok((hdr[0],data))
}
fn lock_model(path:&Path)->Result<File,String>{
 let mut opts=OpenOptions::new();opts.read(true);
 #[cfg(windows)]{use std::os::windows::fs::OpenOptionsExt;opts.share_mode(1);}
 opts.open(path).map_err(|_|"Cannot lock registered model for reading".into())
}
fn verify(model:&Model)->Result<(),String>{
 let (size,hash)=fingerprint(Path::new(&model.path))?;
 if size!=model.bytes||hash!=model.sha256{return Err("Model changed; remove and register again".into())}Ok(())
}
pub fn binary(app:&AppHandle)->Result<PathBuf,String>{Ok(app.path().resource_dir().map_err(|e|e.to_string())?.join("native").join("localmind-worker.exe"))}
impl Worker{
 fn start(binary:&Path,model:&Model,flag:&AtomicBool)->Result<Self,String>{if model.sha256 != crate::runtime::BUNDLED_SHA { return Err("Select the included Gemma 3 chat model".into()); } Self::start_mode(binary,model,flag,false)}
 fn start_mode(binary:&Path,model:&Model,flag:&AtomicBool,embedding:bool)->Result<Self,String>{
  let model_lock=lock_model(Path::new(&model.path))?;verify(model)?;
  let threads=std::thread::available_parallelism().map(|n|n.get().saturating_sub(1).clamp(1,4)).unwrap_or(1).to_string();
  let mut cmd=Command::new(binary);cmd.arg(&model.path).arg(threads);if embedding{cmd.arg("--embed");}cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
  #[cfg(windows)] {use std::os::windows::process::CommandExt;cmd.creation_flags(0x08000000);}
  let mut guard=Guard::spawn(&mut cmd,inference_budget()?)?;
  let input=guard.child.stdin.take().ok_or("Worker input unavailable")?;
  let mut output=guard.child.stdout.take().ok_or("Worker output unavailable")?;
  let (tx,rx)=mpsc::sync_channel(32);
  thread::spawn(move||loop{let frame=read_frame(&mut output);let terminal=frame.is_err();if tx.send(frame).is_err()||terminal{break}});
  let mut worker=Self{guard,input,rx,limited:false,model:model.clone(),last_used:Instant::now(),_model_lock:model_lock};
  let (kind,data)=worker.receive(flag,Instant::now())?;
  if kind!=0{return Err(format!("Native worker failed to load: {}",String::from_utf8_lossy(&data)))}
  Ok(worker)
 }
 fn receive(&mut self,flag:&AtomicBool,start:Instant)->Result<(u8,Vec<u8>),String>{
  loop{
   if flag.load(Ordering::SeqCst){return Err("Cancelled".into())}
   if start.elapsed()>TIMEOUT{return Err("Native inference timed out".into())}
   match self.rx.recv_timeout(Duration::from_millis(50)){
    Ok(frame)=>return frame,
    Err(RecvTimeoutError::Disconnected)=>return Err("Native worker disconnected".into()),
    Err(RecvTimeoutError::Timeout)=>{if self.guard.child.try_wait().map_err(|_|"Cannot monitor worker")?.is_some(){return Err("Native worker exited".into())}}
   }
  }
 }
 fn embedding_request(&mut self,text:&str,flag:&AtomicBool)->Result<Vec<f32>,String>{
  if text.trim().is_empty()||text.len()>32768{return Err("Invalid embedding input".into())}
  if flag.load(Ordering::SeqCst){return Err("Cancelled".into())}
  self.input.write_all(&(text.len() as u32).to_le_bytes()).and_then(|_|self.input.write_all(text.as_bytes())).and_then(|_|self.input.flush()).map_err(|_|"Cannot write embedding request")?;
  let start=Instant::now();let (kind,data)=self.receive(flag,start)?;
  if kind!=4||data.is_empty()||data.len()%4!=0||data.len()>16384{return Err(format!("Invalid embedding response: {}",if kind==3{String::from_utf8_lossy(&data).into_owned()}else{"unexpected frame".into()}))}
  let (done,_)=self.receive(flag,start)?;if done!=2{return Err("Missing embedding completion".into())}
  let v=data.chunks_exact(4).map(|b|f32::from_le_bytes(b.try_into().unwrap())).collect::<Vec<_>>();
  localmind_storage::embeddings::normalized(&v).map_err(|e|e.to_string())
 }
 fn request(&mut self,prompt:&str,flag:&AtomicBool,mut stream:impl FnMut(&str))->Result<String,String>{
  if flag.load(Ordering::SeqCst){return Err("Cancelled".into())}
  if prompt.is_empty()||prompt.len()>32768{return Err("Invalid prompt length".into())}
  // Prompt frames are small and the worker is idle after the previous DONE frame.
  self.input.write_all(&(prompt.len() as u32).to_le_bytes()).and_then(|_|self.input.write_all(prompt.as_bytes())).and_then(|_|self.input.flush()).map_err(|_|"Cannot write native request")?;
  let start=Instant::now();let mut last=start-Duration::from_millis(100);let mut bytes=Vec::new();
  loop{
   let (kind,data)=self.receive(flag,start)?;
   match kind{
    1=>{if bytes.len()+data.len()>MAX_OUTPUT{return Err("Native output exceeds limit".into())}bytes.extend(data);if last.elapsed()>=Duration::from_millis(60){stream(&String::from_utf8_lossy(&bytes));last=Instant::now();}}
    2|5=>{self.limited=kind==5;break},
    3=>return Err(format!("Native inference failed: {}",String::from_utf8_lossy(&data))),
    _=>return Err("Unexpected native worker frame".into())
   }
  }
  let answer=String::from_utf8_lossy(&bytes).trim().trim_end_matches("<|im_end|>").trim().to_owned();
  if answer.is_empty()||answer.chars().count()>16000{return Err("Invalid native answer".into())}
  stream(&answer);self.last_used=Instant::now();Ok(answer)
 }
}
pub fn generate(app:&AppHandle,model:&Model,prompt:&str,flag:&AtomicBool,conversation:Option<i64>)->Result<String,String>{
 let runtime=app.state::<Runtime>();
 let mut cache=runtime.cache.lock().map_err(|_|"Model cache unavailable")?;
 if cache.as_ref().is_some_and(|w|w.model.sha256!=model.sha256||w.model.path!=model.path||w.last_used.elapsed()>IDLE){*cache=None;}
 if let Err(e)=verify(model){*cache=None;return Err(e)}
 if cache.is_none(){*cache=Some(Worker::start(&binary(app)?,model,flag)?);}
 let worker=cache.as_mut().ok_or("Model worker unavailable")?;
 let result=(|| {
  let Some(id)=conversation else {return worker.request(prompt,flag,|_|{})};
  let mut accumulated=String::new();
  let mut next=prompt.to_owned();
  let target=crate::intent::requested_words(prompt.rsplit_once("Request:\n").map_or(prompt, |(_,q)|q));
  for _ in 0..128 {
   let part=match worker.request(&next,flag,|text|{
    let _=app.emit("chat-stream",Chunk{conversation_id:id,text:format!("{accumulated}{text}")});
   }) {
    Ok(part)=>part,
    Err(e) if !accumulated.is_empty()=>{accumulated.push_str(&format!("\n\n[Draft interrupted: {e}]"));return Ok(accumulated)},
    Err(e)=>return Err(e),
   };
   if part.len()>80 && accumulated.contains(part.trim()) {break}
   accumulated.push_str(&part);
   if !worker.limited && accumulated.split_whitespace().count()>=target {return Ok(accumulated)}
   if accumulated.len()>450_000 {break}
   let tail=&accumulated[accumulated.ceil_char_boundary(accumulated.len().saturating_sub(2400))..];
   next=format!("{}{}",prompt,crate::runtime::sanitize(tail));
   if !worker.limited {
    next.push_str("<|im_end|>\n<|im_start|>user\nContinue with the next section to reach the requested length. Avoid repeating the draft.<|im_end|>\n<|im_start|>assistant\n");
    accumulated.push_str("\n\n");
   }
  }
  accumulated.push_str("\n\n[Draft incomplete: generation stopped making progress or reached its resource budget.]");
  Ok(accumulated)
 })();
 if result.is_err(){*cache=None;}result
}
pub fn evict(app:&AppHandle)->Result<(),String>{
 let runtime=app.state::<Runtime>();let mut cache=runtime.cache.lock().map_err(|_|"Model cache unavailable")?;*cache=None;Ok(())
}
// Never leave a lock-result temporary as the final expression of a scope.
fn evict_if<T>(cache:&std::sync::Mutex<Option<T>>,expired:impl FnOnce(&T)->bool){
 let Ok(mut slot)=cache.try_lock() else{return};
 if slot.as_ref().is_some_and(expired){*slot=None;}
}
pub fn evict_idle(app:&AppHandle){
 let runtime=app.state::<Runtime>();
 evict_if(&runtime.cache,|w|w.last_used.elapsed()>=IDLE);
}
#[tauri::command]pub fn unload_model(runtime:State<'_,Runtime>)->Result<(),String>{
 let _lease=runtime.acquire()?;let mut cache=runtime.cache.lock().map_err(|_|"Model cache unavailable")?;*cache=None;Ok(())
}
#[tauri::command]pub fn cache_status(runtime:State<'_,Runtime>)->Result<CacheStatus,String>{
 match runtime.cache.try_lock(){
  Ok(cache)=>Ok(CacheStatus{loaded:cache.is_some(),model_name:cache.as_ref().map(|w|w.model.name.clone()),busy:false}),
  Err(std::sync::TryLockError::WouldBlock)=>Ok(CacheStatus{loaded:false,model_name:None,busy:true}),
  Err(_)=>Err("Model cache unavailable".into())
 }
}
#[cfg(test)]mod tests{
 use super::*;
 #[test]fn idle_eviction_preserves_live_and_busy_cache(){
  let cache=std::sync::Mutex::new(Some(42));
  evict_if(&cache,|_|false);
  assert_eq!(*cache.lock().unwrap(),Some(42));
  let held=cache.lock().unwrap();
  evict_if(&cache,|_|true);
  assert_eq!(*held,Some(42));
  drop(held);
  evict_if(&cache,|_|true);
  assert!(cache.lock().unwrap().is_none());
  evict_if(&cache,|_|panic!("empty cache must not evaluate predicate"));
 }
 #[test]fn frame_bounds(){let mut invalid=&[1,1,0,1,0][..];assert!(read_frame(&mut invalid).is_err());let mut good=&[2,0,0,0,0][..];assert_eq!(read_frame(&mut good).unwrap().0,2);}
 #[test]#[ignore="requires native worker and real GGUF"]fn persistent_model_reuse(){
  let binary=PathBuf::from(std::env::var_os("LOCALMIND_TEST_PERSISTENT").expect("worker fixture"));
  let path=PathBuf::from(std::env::var_os("LOCALMIND_TEST_MODEL").expect("model fixture"));
  let (bytes,sha256)=fingerprint(&path).unwrap();
  let model=Model{id:1,name:"Qwen smoke".into(),path:path.to_str().unwrap().into(),bytes,sha256};
  let flag=AtomicBool::new(false);
  let load_start=Instant::now();let mut w=Worker::start(&binary,&model,&flag).unwrap();let pid=w.guard.child.id();let load_ms=load_start.elapsed().as_millis();
  let p=|n|format!("<|im_start|>system\nAnswer with the number only.<|im_end|>\n<|im_start|>user\nWhat number is {n}? /no_think<|im_end|>\n<|im_start|>assistant\n");
  let first=Instant::now();assert!(w.request(&p(42),&flag,|_|{}).unwrap().contains("42"));let first_ms=first.elapsed().as_millis();
  let second=Instant::now();assert!(w.request(&p(73),&flag,|_|{}).unwrap().contains("73"));let second_ms=second.elapsed().as_millis();
  println!("LOCALMIND_BENCHMARK load_ms={load_ms} first_request_ms={first_ms} second_request_ms={second_ms}");
  assert_eq!(w.guard.child.id(),pid);
 }
}

#[derive(Serialize)]pub struct Benchmark{model_name:String,load_ms:u64,first_ms:u64,second_ms:u64,first_output_bytes:usize,second_output_bytes:usize,logical_threads:usize,total_memory:u64,available_memory:u64}
#[tauri::command]pub async fn benchmark_model(app:AppHandle,model_id:i64)->Result<Benchmark,String>{
 tauri::async_runtime::spawn_blocking(move||{
  let runtime=app.state::<Runtime>();let lease=runtime.acquire()?;
  evict(&app)?;
  let model=crate::with_store(app.state::<crate::AppStore>(),|s|s.model(model_id))?;
  let (total_memory,available_memory)=crate::process_guard::memory_status()?;
  let logical_threads=std::thread::available_parallelism().map(|n|n.get()).unwrap_or(1);
  let start=Instant::now();let mut worker=Worker::start(&binary(&app)?,&model,&lease.flag)?;
  let load_ms=start.elapsed().as_millis() as u64;
  let prompt=|n|format!("<|im_start|>system\nAnswer with the number only.<|im_end|>\n<|im_start|>user\nWhat number is {n}? /no_think<|im_end|>\n<|im_start|>assistant\n");
  let start=Instant::now();let a=worker.request(&prompt(42),&lease.flag,|_|{})?;let first_ms=start.elapsed().as_millis() as u64;
  let start=Instant::now();let b=worker.request(&prompt(73),&lease.flag,|_|{})?;let second_ms=start.elapsed().as_millis() as u64;
  if !a.contains("42")||!b.contains("73"){return Err("Model did not pass the basic correctness benchmark".into())}
  Ok(Benchmark{model_name:model.name,load_ms,first_ms,second_ms,first_output_bytes:a.len(),second_output_bytes:b.len(),logical_threads,total_memory,available_memory})
 }).await.map_err(|e|e.to_string())?
}

pub fn embed_batch(binary:&Path,model:&Model,texts:&[String],flag:&AtomicBool)->Result<Vec<Vec<f32>>,String>{
 if texts.is_empty()||texts.len()>4{return Err("Embedding batch requires 1–4 inputs".into())}
 let mut worker=Worker::start_mode(binary,model,flag,true)?;
 texts.iter().map(|s|worker.embedding_request(s,flag)).collect()
}
#[cfg(test)]
#[test]
#[ignore="requires checksum-verified BGE GGUF and native worker"]
fn real_semantic_retrieval(){
 let binary=PathBuf::from(std::env::var_os("LOCALMIND_TEST_PERSISTENT").unwrap());
 let path=PathBuf::from(std::env::var_os("LOCALMIND_TEST_EMBEDDING").unwrap());
 let (bytes,sha256)=fingerprint(&path).unwrap();
 let model=Model{id:1,name:"BGE".into(),path:path.to_str().unwrap().into(),bytes,sha256};
 let flag=AtomicBool::new(false);
 let dir=tempfile::tempdir().unwrap();
 let mut db=localmind_storage::Store::open_encrypted(&dir.path().join("test.sqlite"),&[3;32]).unwrap();
 let a=db.import_document("vehicles","a","An automobile transports passengers along roads.").unwrap();
 let b=db.import_document("fruit","b","Bananas and apples are sweet fruit.").unwrap();
 let x=db.embedding_chunks(a,"bge-test").unwrap().remove(0);
 let y=db.embedding_chunks(b,"bge-test").unwrap().remove(0);
 let v=embed_batch(&binary,&model,&[x.body,y.body,"car transportation".into()],&flag).unwrap();
 assert_eq!(v.len(),3);assert_eq!(v[0].len(),384);
 db.save_embeddings("bge-test",&[(x.id,v[0].clone()),(y.id,v[1].clone())]).unwrap();
 assert_eq!(db.hybrid_retrieve("bge-test","car transportation",&v[2]).unwrap()[0].document_name,"vehicles");
}
