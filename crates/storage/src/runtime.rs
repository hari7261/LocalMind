use super::{validate, Error, Result, Store};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};

#[derive(Debug,Serialize,Deserialize,Clone)]
pub struct Model { pub id:i64,pub name:String,pub path:String,pub bytes:i64,pub sha256:String }
#[derive(Debug,Serialize,Clone)]
pub struct Document { pub id:i64,pub name:String }
#[derive(Debug,Serialize,Clone)]
pub struct Source { pub document_name:String,pub chunk_ordinal:i64,pub excerpt:String }
#[derive(Debug,Serialize)]
pub struct Workflow { pub id:i64,pub name:String,pub instructions:String,pub steps:Vec<String> }
#[derive(Debug,Serialize)]
pub struct Run { pub id:i64,pub workflow_id:i64,pub status:String,pub output:String }

impl Store {
 pub fn register_model(&self,name:&str,path:&str,bytes:i64,sha256:&str)->Result<i64>{
  validate(name,255)?;
  self.0.execute("INSERT INTO models(name,path,bytes,sha256) VALUES(?1,?2,?3,?4) ON CONFLICT(path) DO UPDATE SET name=excluded.name,bytes=excluded.bytes,sha256=excluded.sha256",params![name,path,bytes,sha256])?;
  Ok(self.0.query_row("SELECT id FROM models WHERE path=?1",[path],|r|r.get(0))?)
 }
 pub fn models(&self)->Result<Vec<Model>>{
  let mut s=self.0.prepare("SELECT id,name,path,bytes,sha256 FROM models ORDER BY id DESC LIMIT 100")?;
  let rows=s.query_map([],|r|Ok(Model{id:r.get(0)?,name:r.get(1)?,path:r.get(2)?,bytes:r.get(3)?,sha256:r.get(4)?}))?;
  Ok(rows.collect::<rusqlite::Result<_>>()?)
 }
 pub fn model(&self,id:i64)->Result<Model>{
  self.0.query_row("SELECT id,name,path,bytes,sha256 FROM models WHERE id=?1",[id],|r|Ok(Model{id:r.get(0)?,name:r.get(1)?,path:r.get(2)?,bytes:r.get(3)?,sha256:r.get(4)?})).optional()?.ok_or(Error::Invalid("Model not found"))
 }
 pub fn remove_model(&self,id:i64)->Result<()>{
  self.0.execute("DELETE FROM models WHERE id=?1",[id])?; Ok(())
 }
 pub fn import_document(&mut self,name:&str,hash:&str,text:&str)->Result<i64>{
  validate(name,255)?;validate(text,500_000)?;
  let tx=self.0.transaction()?;
  tx.execute("INSERT INTO documents(name,content_hash) VALUES(?1,?2) ON CONFLICT(content_hash) DO NOTHING",params![name,hash])?;
  let id:i64=tx.query_row("SELECT id FROM documents WHERE content_hash=?1",[hash],|r|r.get(0))?;
  let count:i64=tx.query_row("SELECT count(*) FROM chunks WHERE document_id=?1",[id],|r|r.get(0))?;
  if count==0 {
   let chars:Vec<char>=text.chars().collect();
   for (ordinal,start) in (0..chars.len()).step_by(650).enumerate(){
    let body:String=chars[start..(start+800).min(chars.len())].iter().collect();
    tx.execute("INSERT INTO chunks(document_id,ordinal,body) VALUES(?1,?2,?3)",params![id,ordinal as i64+1,body])?;
   }
  }
  tx.commit()?;Ok(id)
 }
 pub fn documents(&self)->Result<Vec<Document>>{
  let mut s=self.0.prepare("SELECT id,name FROM documents ORDER BY id DESC LIMIT 500")?;
  let rows=s.query_map([],|r|Ok(Document{id:r.get(0)?,name:r.get(1)?}))?;
  Ok(rows.collect::<rusqlite::Result<_>>()?)
 }
 pub fn delete_document(&self,id:i64)->Result<()>{
  self.0.execute("DELETE FROM documents WHERE id=?1",[id])?;Ok(())
 }
 pub fn document_sections(&self,id:i64)->Result<Vec<Source>>{
  let mut stmt=self.0.prepare("SELECT d.name,c.ordinal,c.body FROM chunks c JOIN documents d ON d.id=c.document_id WHERE d.id=? ORDER BY c.ordinal")?;
  let rows=stmt.query_map([id],|r|Ok(Source{document_name:r.get(0)?,chunk_ordinal:r.get(1)?,excerpt:r.get(2)?}))?;
  Ok(rows.collect::<rusqlite::Result<_>>()?)
 }
 pub fn search_document(&self,id:i64,query:&str)->Result<Vec<Source>>{
  self.filtered_search(query,Some(id))
 }
 pub fn search_documents(&self,query:&str)->Result<Vec<Source>>{
  self.filtered_search(query,None)
 }
 fn filtered_search(&self,query:&str,id:Option<i64>)->Result<Vec<Source>>{
  let query=query.split(|c:char|!c.is_alphanumeric()).filter(|s|s.chars().count()>2).take(16).map(|s|format!("\"{}\"",s)).collect::<Vec<_>>().join(" OR ");
  if query.is_empty(){return Ok(vec![])}
  let mut s=self.0.prepare("SELECT d.name,c.ordinal,c.body FROM chunks_fts JOIN chunks c ON c.id=chunks_fts.rowid JOIN documents d ON d.id=c.document_id WHERE chunks_fts MATCH ?1 AND (?2 IS NULL OR d.id=?2) ORDER BY bm25(chunks_fts) LIMIT 4")?;
  let rows=s.query_map(params![query,id],|r|Ok(Source{document_name:r.get(0)?,chunk_ordinal:r.get(1)?,excerpt:r.get(2)?}))?;
  Ok(rows.collect::<rusqlite::Result<_>>()?)
 }
 pub fn save_reply(&mut self,id:i64,content:&str,sources:&[Source])->Result<i64>{
  validate(content,500_000)?;
  let tx=self.0.transaction()?;
  let n=tx.execute("UPDATE conversations SET updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id=?1",[id])?;
  if n==0{return Err(Error::NotFound)}
  tx.execute("INSERT INTO messages(conversation_id,role,content) VALUES(?1,'assistant',?2)",params![id,content])?;
  let mid=tx.last_insert_rowid();
  for (i,s) in sources.iter().enumerate(){
   tx.execute("INSERT INTO message_sources VALUES(?1,?2,?3,?4,?5)",params![mid,i as i64+1,s.document_name,s.chunk_ordinal,s.excerpt])?;
  }
  tx.commit()?;Ok(mid)
 }
 pub fn sources(&self,id:i64)->Result<Vec<Source>>{
  let mut s=self.0.prepare("SELECT document_name,chunk_ordinal,excerpt FROM message_sources WHERE message_id=?1 ORDER BY ordinal")?;
  let rows=s.query_map([id],|r|Ok(Source{document_name:r.get(0)?,chunk_ordinal:r.get(1)?,excerpt:r.get(2)?}))?;
  Ok(rows.collect::<rusqlite::Result<_>>()?)
 }
 pub fn create_workflow(&mut self,name:&str,instructions:&str)->Result<i64>{
  self.create_workflow_steps(name,&[instructions.to_owned(),"Review the draft against evidence and correct unsupported claims.".to_owned()])
 }
 pub fn create_workflow_steps(&mut self,name:&str,steps:&[String])->Result<i64>{
  validate(name,120)?;
  if !(1..=4).contains(&steps.len()){return Err(Error::Invalid("Workflow requires 1–4 steps"))}
  for step in steps {validate(step,1200)?;}
  let tx=self.0.transaction()?;
  tx.execute("INSERT INTO workflows(name,instructions) VALUES(?1,?2)",params![name,steps[0]])?;
  let id=tx.last_insert_rowid();
  for (i,step) in steps.iter().enumerate(){tx.execute("INSERT INTO workflow_steps(workflow_id,ordinal,instructions) VALUES(?1,?2,?3)",params![id,i as i64+1,step])?;}
  tx.commit()?;Ok(id)
 }
 pub fn record_workflow_step(&self,run:i64,ordinal:i64,output:&str)->Result<()>{
  validate(output,16000)?;
  self.0.execute("INSERT INTO workflow_run_steps(run_id,ordinal,output) VALUES(?1,?2,?3)",params![run,ordinal,output])?;Ok(())
 }
 pub fn workflow_step_outputs(&self,run:i64)->Result<Vec<String>>{
  let mut s=self.0.prepare("SELECT output FROM workflow_run_steps WHERE run_id=?1 ORDER BY ordinal")?;
  let rows=s.query_map([run],|r|r.get(0))?;Ok(rows.collect::<rusqlite::Result<_>>()?)
 }
 pub fn workflows(&self)->Result<Vec<Workflow>>{
  let mut s=self.0.prepare("SELECT id,name,instructions FROM workflows ORDER BY id DESC LIMIT 100")?;
  let rows=s.query_map([],|r|Ok(Workflow{id:r.get(0)?,name:r.get(1)?,instructions:r.get(2)?,steps:vec![]}))?;
  let mut workflows=rows.collect::<rusqlite::Result<Vec<_>>>()?;
  let mut step=self.0.prepare("SELECT instructions FROM workflow_steps WHERE workflow_id=?1 ORDER BY ordinal")?;
  for w in &mut workflows{w.steps=step.query_map([w.id],|r|r.get(0))?.collect::<rusqlite::Result<_>>()?;}
  Ok(workflows)
 }
 pub fn begin_run(&self,id:i64)->Result<i64>{
  self.0.execute("INSERT INTO workflow_runs(workflow_id,status) VALUES(?1,'running')",[id])?;Ok(self.0.last_insert_rowid())
 }
 pub fn finish_run(&self,id:i64,status:&str,output:&str)->Result<()>{
  self.0.execute("UPDATE workflow_runs SET status=?1,output=?2 WHERE id=?3 AND status='running'",params![status,output,id])?;Ok(())
 }
 pub fn interrupt_runs(&self)->Result<()>{
  self.0.execute("UPDATE workflow_runs SET status='interrupted' WHERE status='running'",[])?;Ok(())
 }
 pub fn runs(&self)->Result<Vec<Run>>{
  let mut s=self.0.prepare("SELECT id,workflow_id,status,output FROM workflow_runs ORDER BY id DESC LIMIT 50")?;
  let rows=s.query_map([],|r|Ok(Run{id:r.get(0)?,workflow_id:r.get(1)?,status:r.get(2)?,output:r.get(3)?}))?;
  Ok(rows.collect::<rusqlite::Result<_>>()?)
 }
}
#[cfg(test)]
mod tests{
 use super::*;
 use rusqlite::Connection;
 #[test] fn retrieval_and_cascade(){
  let mut db=Store::initialize(Connection::open_in_memory().unwrap()).unwrap();
  let id=db.import_document("invoice.txt","hash","Payment due in December.").unwrap();
  assert_eq!(db.search_documents("payment").unwrap()[0].document_name,"invoice.txt");
  assert!(db.search_documents("\" OR *").is_ok());
  db.delete_document(id).unwrap();assert!(db.search_documents("payment").unwrap().is_empty());
 }
 #[test] fn persists_sources_and_runs(){
  let mut db=Store::initialize(Connection::open_in_memory().unwrap()).unwrap();
  let id=db.create("Test").unwrap();
  let mid=db.save_reply(id,"Answer",&[Source{document_name:"test".into(),chunk_ordinal:1,excerpt:"Evidence".into()}]).unwrap();
  assert_eq!(db.sources(mid).unwrap().len(),1);
  let w=db.create_workflow("Test","Summarize").unwrap();let r=db.begin_run(w).unwrap();
  db.interrupt_runs().unwrap();assert_eq!(db.runs().unwrap()[0].id,r);assert_eq!(db.runs().unwrap()[0].status,"interrupted");
 }
}
