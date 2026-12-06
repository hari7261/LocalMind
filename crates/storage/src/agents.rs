use super::{validate,Error,Result,Store};
use rusqlite::{params,OptionalExtension};
use serde::Serialize;
#[derive(Debug,Serialize)]pub struct Agent{pub id:i64,pub name:String,pub instructions:String,pub allow_search:bool,pub allow_calc:bool}
#[derive(Debug,Serialize)]pub struct AgentRun{pub id:i64,pub agent_id:i64,pub status:String,pub input:String,pub output:String}
#[derive(Debug,Serialize)]pub struct AgentStep{pub ordinal:i64,pub action:String,pub observation:String}
fn row(r:&rusqlite::Row<'_>)->rusqlite::Result<Agent>{Ok(Agent{id:r.get(0)?,name:r.get(1)?,instructions:r.get(2)?,allow_search:r.get(3)?,allow_calc:r.get(4)?})}
impl Store{
 pub fn create_agent(&self,name:&str,instructions:&str,allow_search:bool,allow_calc:bool)->Result<i64>{
  validate(name,120)?;validate(instructions,1000)?;
  self.0.execute("INSERT INTO agents(name,instructions,allow_search,allow_calc) VALUES(?1,?2,?3,?4)",params![name,instructions,allow_search,allow_calc])?;Ok(self.0.last_insert_rowid())
 }
 pub fn agents(&self)->Result<Vec<Agent>>{let mut s=self.0.prepare("SELECT id,name,instructions,allow_search,allow_calc FROM agents ORDER BY id DESC LIMIT 100")?;let rows=s.query_map([],row)?;Ok(rows.collect::<rusqlite::Result<_>>()?)}
 pub fn agent(&self,id:i64)->Result<Agent>{self.0.query_row("SELECT id,name,instructions,allow_search,allow_calc FROM agents WHERE id=?1",[id],row).optional()?.ok_or(Error::Invalid("Agent not found"))}
 pub fn delete_agent(&self,id:i64)->Result<()>{
  let running:bool=self.0.query_row("SELECT EXISTS(SELECT 1 FROM agent_runs WHERE agent_id=?1 AND status='running')",[id],|r|r.get(0))?;
  if running{return Err(Error::Invalid("Agent is running"))}self.0.execute("DELETE FROM agents WHERE id=?1",[id])?;Ok(())
 }
 pub fn begin_agent_run(&self,id:i64,input:&str)->Result<i64>{validate(input,1200)?;self.0.execute("INSERT INTO agent_runs(agent_id,status,input) VALUES(?1,'running',?2)",params![id,input])?;Ok(self.0.last_insert_rowid())}
 pub fn finish_agent_run(&self,id:i64,status:&str,output:&str)->Result<()>{self.0.execute("UPDATE agent_runs SET status=?1,output=?2 WHERE id=?3 AND status='running'",params![status,output,id])?;Ok(())}
 pub fn record_agent_step(&self,run:i64,ordinal:i64,action:&str,observation:&str)->Result<()>{
  self.0.execute("INSERT INTO agent_steps VALUES(?1,?2,?3,?4)",params![run,ordinal,action,observation])?;Ok(())
 }
 pub fn agent_runs(&self)->Result<Vec<AgentRun>>{let mut s=self.0.prepare("SELECT id,agent_id,status,input,output FROM agent_runs ORDER BY id DESC LIMIT 50")?;let rows=s.query_map([],|r|Ok(AgentRun{id:r.get(0)?,agent_id:r.get(1)?,status:r.get(2)?,input:r.get(3)?,output:r.get(4)?}))?;Ok(rows.collect::<rusqlite::Result<_>>()?)}
 pub fn agent_steps(&self,id:i64)->Result<Vec<AgentStep>>{let mut s=self.0.prepare("SELECT ordinal,action,observation FROM agent_steps WHERE run_id=?1 ORDER BY ordinal")?;let rows=s.query_map([id],|r|Ok(AgentStep{ordinal:r.get(0)?,action:r.get(1)?,observation:r.get(2)?}))?;Ok(rows.collect::<rusqlite::Result<_>>()?)}
 pub fn interrupt_agent_runs(&self)->Result<()>{self.0.execute("UPDATE agent_runs SET status='interrupted' WHERE status='running'",[])?;Ok(())}
}
#[cfg(test)]mod tests{use super::*;use rusqlite::Connection;
 #[test]fn run_lifecycle(){let db=Store::initialize(Connection::open_in_memory().unwrap()).unwrap();let id=db.create_agent("A","Research",true,false).unwrap();let run=db.begin_agent_run(id,"Search").unwrap();assert!(db.delete_agent(id).is_err());db.record_agent_step(run,1,"search","Evidence").unwrap();assert_eq!(db.agent_steps(run).unwrap()[0].observation,"Evidence");db.finish_agent_run(run,"completed","Result").unwrap();assert_eq!(db.agent_runs().unwrap()[0].status,"completed");db.delete_agent(id).unwrap();assert!(db.agent_runs().unwrap().is_empty());}
}
