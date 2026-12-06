use super::{Error,Result,Store,validate};
use rusqlite::{params,OptionalExtension};
use serde::Serialize;
#[derive(Debug,Serialize)]pub struct Schedule{pub id:i64,pub workflow_id:i64,pub model_id:i64,pub input:String,pub next_at:i64,pub interval_seconds:Option<i64>,pub enabled:bool,pub last_run:Option<i64>}
fn row(r:&rusqlite::Row<'_>)->rusqlite::Result<Schedule>{Ok(Schedule{id:r.get(0)?,workflow_id:r.get(1)?,model_id:r.get(2)?,input:r.get(3)?,next_at:r.get(4)?,interval_seconds:r.get(5)?,enabled:r.get(6)?,last_run:r.get(7)?})}
impl Store{
 pub fn schedules(&self)->Result<Vec<Schedule>>{
  let mut s=self.0.prepare("SELECT id,workflow_id,model_id,input,next_at,interval_seconds,enabled,last_run FROM workflow_schedules ORDER BY id DESC LIMIT 100")?;
  let rows=s.query_map([],row)?;Ok(rows.collect::<rusqlite::Result<_>>()?)
 }
 pub fn create_schedule(&self,workflow_id:i64,model_id:i64,input:&str,next_at:i64,interval:Option<i64>,now:i64)->Result<i64>{
  validate(input,1200)?;
  if next_at<now||next_at>now.saturating_add(366*86400){return Err(Error::Invalid("First execution must be within the next year"))}
  if interval.is_some_and(|v|!(900..=604800).contains(&v)){return Err(Error::Invalid("Repeat interval must be 15 minutes to 7 days"))}
  let count:i64=self.0.query_row("SELECT count(*) FROM workflow_schedules",[],|r|r.get(0))?;
  if count>=100{return Err(Error::Invalid("Schedule limit reached"))}
  self.0.execute("INSERT INTO workflow_schedules(workflow_id,model_id,input,next_at,interval_seconds) VALUES(?1,?2,?3,?4,?5)",params![workflow_id,model_id,input,next_at,interval])?;Ok(self.0.last_insert_rowid())
 }
 pub fn delete_schedule(&self,id:i64)->Result<()>{self.0.execute("DELETE FROM workflow_schedules WHERE id=?1",[id])?;Ok(())}
 pub fn claim_schedule(&mut self,now:i64)->Result<Option<(Schedule,i64)>>{
  let tx=self.0.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
  let due=tx.query_row("SELECT id,workflow_id,model_id,input,next_at,interval_seconds,enabled,last_run FROM workflow_schedules WHERE enabled=1 AND next_at<=?1 ORDER BY next_at,id LIMIT 1",[now],row).optional()?;
  let Some(due)=due else{return Ok(None)};
  tx.execute("INSERT INTO workflow_runs(workflow_id,status) VALUES(?1,'running')",[due.workflow_id])?;
  let run=tx.last_insert_rowid();
  if let Some(interval)=due.interval_seconds{
   let passed=now.saturating_sub(due.next_at)/interval+1;
   let next=due.next_at.saturating_add(passed.saturating_mul(interval));
   tx.execute("UPDATE workflow_schedules SET next_at=?1,last_run=?2 WHERE id=?3",params![next,run,due.id])?;
  }else{tx.execute("UPDATE workflow_schedules SET enabled=0,last_run=?1 WHERE id=?2",params![run,due.id])?;}
  tx.commit()?;Ok(Some((due,run)))
 }
}
#[cfg(test)]mod tests{
 use super::*;use rusqlite::Connection;
 #[test]fn claims_once_and_coalesces(){
  let mut db=Store::initialize(Connection::open_in_memory().unwrap()).unwrap();
  let m=db.register_model("x","x",100,"hash").unwrap();let w=db.create_workflow_steps("flow",&["step".into()]).unwrap();
  let once=db.create_schedule(w,m,"input",100,None,0).unwrap();
  let recurring=db.create_schedule(w,m,"input",200,Some(900),0).unwrap();
  assert!(db.claim_schedule(99).unwrap().is_none());
  assert_eq!(db.claim_schedule(100).unwrap().unwrap().0.id,once);
  assert!(db.claim_schedule(100).unwrap().is_none());
  assert_eq!(db.claim_schedule(3000).unwrap().unwrap().0.id,recurring);
  assert!(db.claim_schedule(3000).unwrap().is_none());
  assert_eq!(db.schedules().unwrap().iter().find(|s|s.id==recurring).unwrap().next_at,3800);
 }
}
