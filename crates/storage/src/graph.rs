use super::{Error,Result,Store,validate};
use rusqlite::{params,OptionalExtension};
use serde::{Deserialize,Serialize};
use std::collections::{HashMap,HashSet};
#[derive(Debug,Clone,Serialize,Deserialize,PartialEq,Eq)]
#[serde(rename_all="snake_case")]
pub enum Kind{Generate,Contains,Finish}
#[derive(Debug,Clone,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Node{pub id:String,pub kind:Kind,pub text:String,pub next:Option<String>,pub otherwise:Option<String>,pub x:i32,pub y:i32}
#[derive(Debug,Clone,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Graph{pub entry:String,pub nodes:Vec<Node>}
#[derive(Debug,Serialize)]pub struct Trace{pub ordinal:i64,pub node_id:String,pub output:String}
impl Graph{
 pub fn validate(&self)->Result<()>{
  if !(2..=12).contains(&self.nodes.len()){return Err(Error::Invalid("Graph requires 2–12 nodes"))}
  let mut map=HashMap::new();
  for n in &self.nodes{
   if n.id.is_empty()||n.id.len()>40||!n.id.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'-')||map.insert(n.id.as_str(),n).is_some(){return Err(Error::Invalid("Invalid or duplicate node ID"))}
   if !(0..=4000).contains(&n.x)||!(0..=4000).contains(&n.y){return Err(Error::Invalid("Invalid node position"))}
   match n.kind{
    Kind::Generate=>{validate(&n.text,1200)?;if n.next.is_none()||n.otherwise.is_some(){return Err(Error::Invalid("Generation requires one next node"))}}
    Kind::Contains=>{validate(&n.text,300)?;if n.next.is_none()||n.otherwise.is_none(){return Err(Error::Invalid("Condition requires both branches"))}}
    Kind::Finish=>{if n.next.is_some()||n.otherwise.is_some()||!n.text.is_empty(){return Err(Error::Invalid("Finish cannot have outgoing edges or text"))}}
   }
  }
  fn visit<'a>(id:&'a str,map:&HashMap<&'a str,&'a Node>,active:&mut HashSet<&'a str>,seen:&mut HashSet<&'a str>)->Result<()>{
   if active.contains(id){return Err(Error::Invalid("Workflow cycles are not allowed"))}
   if seen.contains(id){return Ok(())}
   let n=map.get(id).ok_or(Error::Invalid("Unknown graph node"))?;
   active.insert(id);
   for target in [&n.next,&n.otherwise].into_iter().flatten(){visit(target,map,active,seen)?;}
   active.remove(id);seen.insert(id);Ok(())
  }
  let mut seen=HashSet::new();visit(&self.entry,&map,&mut HashSet::new(),&mut seen)?;
  if seen.len()!=self.nodes.len(){return Err(Error::Invalid("Every node must be reachable from the entry"))}
  if !self.nodes.iter().any(|n|n.kind==Kind::Generate)||!self.nodes.iter().any(|n|n.kind==Kind::Finish){return Err(Error::Invalid("Graph requires generation and finish nodes"))}
  Ok(())
 }
 pub fn node(&self,id:&str)->Result<&Node>{self.nodes.iter().find(|n|n.id==id).ok_or(Error::Invalid("Unknown graph node"))}
 pub fn branch(node:&Node,input:&str)->Result<String>{
  if node.kind!=Kind::Contains{return Err(Error::Invalid("Not a condition node"))}
  let target=if input.to_lowercase().contains(&node.text.to_lowercase()){&node.next}else{&node.otherwise};
  target.clone().ok_or(Error::Invalid("Missing branch"))
 }
}
impl Store{
 pub fn create_graph(&mut self,name:&str,graph:&Graph)->Result<i64>{
  validate(name,120)?;graph.validate()?;
  let json=serde_json::to_string(graph).map_err(|_|Error::Invalid("Invalid graph encoding"))?;
  let tx=self.0.transaction()?;
  tx.execute("INSERT INTO workflows(name,instructions) VALUES(?1,'Graph workflow')",[name])?;
  let id=tx.last_insert_rowid();
  tx.execute("INSERT INTO workflow_graphs VALUES(?1,?2)",params![id,json])?;
  tx.commit()?;Ok(id)
 }
 pub fn workflow_graph(&self,id:i64)->Result<Option<Graph>>{
  let json:Option<String>=self.0.query_row("SELECT definition FROM workflow_graphs WHERE workflow_id=?1",[id],|r|r.get(0)).optional()?;
  json.map(|s|{let g:Graph=serde_json::from_str(&s).map_err(|_|Error::Invalid("Corrupt graph"))?;g.validate()?;Ok(g)}).transpose()
 }
 pub fn record_graph_trace(&self,run:i64,ordinal:i64,node:&str,output:&str)->Result<()>{
  validate(node,40)?;validate(output,16000)?;
  self.0.execute("INSERT INTO workflow_graph_trace VALUES(?1,?2,?3,?4)",params![run,ordinal,node,output])?;Ok(())
 }
 pub fn graph_trace(&self,run:i64)->Result<Vec<Trace>>{
  let mut s=self.0.prepare("SELECT ordinal,node_id,output FROM workflow_graph_trace WHERE run_id=?1 ORDER BY ordinal")?;
  let rows=s.query_map([run],|r|Ok(Trace{ordinal:r.get(0)?,node_id:r.get(1)?,output:r.get(2)?}))?;
  Ok(rows.collect::<rusqlite::Result<_>>()?)
 }
}
#[cfg(test)]mod tests{
 use super::*;use rusqlite::Connection;
 fn fixture()->Graph{Graph{entry:"a".into(),nodes:vec![
 Node{id:"a".into(),kind:Kind::Generate,text:"Classify".into(),next:Some("b".into()),otherwise:None,x:0,y:0},
 Node{id:"b".into(),kind:Kind::Contains,text:"paid".into(),next:Some("c".into()),otherwise:Some("d".into()),x:0,y:0},
 Node{id:"c".into(),kind:Kind::Finish,text:"".into(),next:None,otherwise:None,x:0,y:0},
 Node{id:"d".into(),kind:Kind::Generate,text:"Review".into(),next:Some("c".into()),otherwise:None,x:0,y:0},
 ]}}
 #[test]fn validate_branch_persist(){
  let g=fixture();g.validate().unwrap();
  assert_eq!(Graph::branch(g.node("b").unwrap(),"PAID").unwrap(),"c");
  assert_eq!(Graph::branch(g.node("b").unwrap(),"outstanding").unwrap(),"d");
  let mut bad=g.clone();bad.nodes[3].next=Some("a".into());assert!(bad.validate().is_err());
  bad=g.clone();bad.nodes[0].next=Some("missing".into());assert!(bad.validate().is_err());
  let mut db=Store::initialize(Connection::open_in_memory().unwrap()).unwrap();
  let id=db.create_graph("Test",&g).unwrap();assert_eq!(db.workflow_graph(id).unwrap().unwrap().nodes.len(),4);
  let run=db.begin_run(id).unwrap();db.record_graph_trace(run,1,"a","Result").unwrap();assert_eq!(db.graph_trace(run).unwrap()[0].node_id,"a");
 }
}
