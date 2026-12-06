//! SQLCipher-backed database and explicit export/restore. No plaintext fallback.
use super::{Error,Result,Store};
use rusqlite::{params,Connection};
use std::path::Path;
use zeroize::Zeroizing;
const TABLES:&[&str]=&["conversations","messages","message_sources","models","documents","chunks","chunk_embeddings","workflows","workflow_steps","workflow_graphs","workflow_runs","workflow_run_steps","workflow_graph_trace","agents","agent_runs","agent_steps","workflow_schedules"];
fn raw_key(key:&[u8;32])->Zeroizing<String>{
 use std::fmt::Write;
 let mut s=Zeroizing::new(String::with_capacity(67));
 s.push_str("x'");
 for b in key{let _=write!(&mut *s,"{b:02x}");}
 s.push('\'');
 s
}
fn integrity(c:&Connection)->Result<()>{
 let value:String=c.query_row("PRAGMA integrity_check",[],|r|r.get(0))?;
 if value!="ok"{return Err(Error::Invalid("Database integrity check failed"))}
 let mut stmt=c.prepare("PRAGMA foreign_key_check")?;
 if stmt.query([])?.next()?.is_some(){return Err(Error::Invalid("Database foreign key check failed"))}
 Ok(())
}
impl Store{
 pub fn open_encrypted(path:&Path,key:&[u8;32])->Result<Self>{
  let conn=Connection::open(path)?;
  let cipher:String=conn.query_row("PRAGMA cipher_version",[],|r|r.get(0))?;
  if cipher.is_empty(){return Err(Error::Invalid("SQLCipher is not available"))}
  let raw=raw_key(key);
  conn.pragma_update(None,"key",raw.as_str())?;
  conn.pragma_update(None,"temp_store","MEMORY")?;
  conn.query_row("SELECT count(*) FROM sqlite_master",[],|r|r.get::<_,i64>(0))?;
  Self::initialize(conn)
 }
 pub fn check_integrity(&self)->Result<()>{integrity(&self.0)}
 pub fn export_encrypted(&self,path:&Path,key:&[u8;32])->Result<()>{self.export_to(path,&raw_key(key))}
 pub(crate) fn export_to(&self,path:&Path,key:&str)->Result<()>{
  if path.exists(){return Err(Error::Invalid("Export destination already exists"))}
  let path=path.to_str().ok_or(Error::Invalid("Invalid export path"))?;
  let version:i64=self.0.pragma_query_value(None,"user_version",|r|r.get(0))?;
  self.0.execute("ATTACH DATABASE ?1 AS lm_export KEY ?2",params![path,key])?;
  let result=(||->Result<()>{
   self.0.query_row("SELECT sqlcipher_export('lm_export')",[],|_|Ok(()))?;
   self.0.execute_batch(&format!("PRAGMA lm_export.user_version={version}"))?;
   Ok(())
  })();
  let detach=self.0.execute_batch("DETACH DATABASE lm_export");
  result?;detach?;Ok(())
 }
 pub(crate) fn restore_rows(&mut self,path:&Path)->Result<()>{
  let path=path.to_str().ok_or(Error::Invalid("Invalid restore path"))?;
  self.0.execute("ATTACH DATABASE ?1 AS lm_restore KEY ''",[path])?;
  let result=(||->Result<()>{
   let tx=self.0.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
   for table in TABLES.iter().rev(){tx.execute(&format!("DELETE FROM main.{table}"),[])?;}
   for table in TABLES{
    tx.execute(&format!("INSERT INTO main.{table} SELECT * FROM lm_restore.{table}"),[])?;
   }
   tx.execute("DELETE FROM main.sqlite_sequence",[])?;
   tx.execute("INSERT INTO main.sqlite_sequence SELECT name,seq FROM lm_restore.sqlite_sequence",[])?;
   integrity(&tx)?;
   tx.commit()?;Ok(())
  })();
  let detach=self.0.execute_batch("DETACH DATABASE lm_restore");
  result?;detach?;Ok(())
 }
}
#[cfg(test)]mod tests{
 use super::*;
 #[test]fn encrypted_migration_and_restore(){
  let base=std::env::temp_dir().join(format!("lm-cipher-{}",std::process::id()));
  std::fs::create_dir_all(&base).unwrap();
  let plain=base.join("plain.sqlite");let encrypted=base.join("protected.sqlite");let backup=base.join("backup.sqlite");
  for p in [&plain,&encrypted,&backup]{let _=std::fs::remove_file(p);}
  let mut old=Store::open(&plain).unwrap();let id=old.create("Private workspace").unwrap();
  old.append_user_message(id,"private message").unwrap();
  old.import_document("invoice.txt","hash","Payment due 42").unwrap();
  old.export_encrypted(&encrypted,&[7;32]).unwrap();drop(old);
  let raw=std::fs::read(&encrypted).unwrap();assert!(!raw.starts_with(b"SQLite format 3"));assert!(!raw.windows(15).any(|w|w==b"private message"));
  assert!(Store::open_encrypted(&encrypted,&[8;32]).is_err());
  let mut new=Store::open_encrypted(&encrypted,&[7;32]).unwrap();
  new.check_integrity().unwrap();assert_eq!(new.messages(id).unwrap()[0].content,"private message");
  assert!(!new.search_documents("payment").unwrap().is_empty());
  new.snapshot(&backup).unwrap();new.delete(id).unwrap();new.restore_snapshot(&backup).unwrap();
  assert_eq!(new.messages(id).unwrap()[0].content,"private message");assert!(!new.search_documents("payment").unwrap().is_empty());
  drop(new);assert!(Store::open(&encrypted).is_err());
  let _=std::fs::remove_dir_all(base);
 }
}
