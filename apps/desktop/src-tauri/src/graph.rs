use crate::{AppStore,with_store,runtime::{generate,prompt}};
use localmind_storage::{graph::{Graph,Kind,Trace},runtime::{Model,Source}};
use tauri::{AppHandle,Manager,State};
use std::sync::atomic::{AtomicBool,Ordering};
#[tauri::command]pub fn create_graph(state:State<'_,AppStore>,name:String,graph:Graph)->Result<i64,String>{with_store(state,|s|s.create_graph(&name,&graph))}
#[tauri::command]pub fn get_graph(state:State<'_,AppStore>,id:i64)->Result<Option<Graph>,String>{with_store(state,|s|s.workflow_graph(id))}
#[tauri::command]pub fn get_trace(state:State<'_,AppStore>,id:i64)->Result<Vec<Trace>,String>{with_store(state,|s|s.graph_trace(id))}
pub fn execute(app:&AppHandle,model:&Model,graph:&Graph,sources:&[Source],run:i64,input:&str,flag:&AtomicBool)->Result<String,String>{
 graph.validate().map_err(|e|e.to_string())?;
 let mut next=graph.entry.clone();let mut current=input.to_owned();
 for ordinal in 1..=graph.nodes.len(){
  if flag.load(Ordering::SeqCst){return Err("Cancelled".into())}
  let node=graph.node(&next).map_err(|e|e.to_string())?;
  let (target,output)=match node.kind{
   Kind::Generate=>{current=generate(app,model,&prompt("",&current.chars().take(1200).collect::<String>(),sources,&node.text),flag)?;(node.next.clone(),current.clone())}
   Kind::Contains=>{let t=Graph::branch(node,&current).map_err(|e|e.to_string())?;(Some(t.clone()),format!("Selected branch: {t}"))}
   Kind::Finish=>(None,current.clone())
  };
  with_store(app.state::<AppStore>(),|s|s.record_graph_trace(run,ordinal as i64,&node.id,&output))?;
  if let Some(t)=target{next=t}else{return Ok(current)}
 }
 Err("Graph execution limit reached".into())
}
