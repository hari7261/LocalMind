use super::{Error,Result,Store};
use rusqlite::{Connection,OpenFlags};
use std::path::Path;
impl Store{
 /// SQLite creates a consistent standalone snapshot including committed WAL changes.
 pub fn snapshot(&self,path:&Path)->Result<()>{
  let pages:i64=self.0.pragma_query_value(None,"page_count",|r|r.get(0))?;
  let size:i64=self.0.pragma_query_value(None,"page_size",|r|r.get(0))?;
  if pages.saturating_mul(size)>64*1024*1024{return Err(Error::Invalid("Database exceeds 64 MiB backup limit"))}
  let path=path.to_str().ok_or(Error::Invalid("Invalid backup path"))?;
  self.0.execute("VACUUM INTO ?1",[path])?;
  Self::verify_snapshot(Path::new(path))
 }
 pub fn verify_snapshot(path:&Path)->Result<()>{
  let c=Connection::open_with_flags(path,OpenFlags::SQLITE_OPEN_READ_ONLY)?;
  let integrity:String=c.query_row("PRAGMA integrity_check",[],|r|r.get(0))?;
  if integrity!="ok"{return Err(Error::Invalid("Backup integrity check failed"))}
  let version:i64=c.pragma_query_value(None,"user_version",|r|r.get(0))?;
  if !(1..=3).contains(&version){return Err(Error::Invalid("Unsupported backup schema"))}
  Ok(())
 }
}
#[cfg(test)]mod tests{
 use super::*;
 #[test]fn snapshot_includes_committed_data(){
  let mut db=Store::initialize(Connection::open_in_memory().unwrap()).unwrap();
  let id=db.create("Backup").unwrap();db.append_user_message(id,"Saved").unwrap();
  let path=std::env::temp_dir().join(format!("localmind-snapshot-test-{}.sqlite",std::process::id()));
  let _=std::fs::remove_file(&path);
  db.snapshot(&path).unwrap();
  let restored=Store::open(&path).unwrap();assert_eq!(restored.messages(id).unwrap()[0].content,"Saved");drop(restored);
  std::fs::remove_file(path).unwrap();
 }
}
