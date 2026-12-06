use crate::{AppStore,with_store,runtime::{Runtime,execute_workflow}};
use localmind_storage::schedules::Schedule;
use tauri::{AppHandle,Manager,State};
use std::{thread,time::{Duration,SystemTime,UNIX_EPOCH},sync::atomic::Ordering};
fn now()->Result<i64,String>{SystemTime::now().duration_since(UNIX_EPOCH).map(|d|d.as_secs().min(i64::MAX as u64) as i64).map_err(|_|"System clock before Unix epoch".into())}
#[tauri::command]pub fn list_schedules(state:State<'_,AppStore>)->Result<Vec<Schedule>,String>{with_store(state,|s|s.schedules())}
#[tauri::command]pub fn create_schedule(state:State<'_,AppStore>,workflow_id:i64,model_id:i64,input:String,next_at:i64,interval_seconds:Option<i64>)->Result<i64,String>{let now=now()?;with_store(state,|s|s.create_schedule(workflow_id,model_id,&input,next_at,interval_seconds,now))}
#[tauri::command]pub fn delete_schedule(state:State<'_,AppStore>,id:i64)->Result<(),String>{with_store(state,|s|s.delete_schedule(id))}
pub fn start(app:AppHandle){
 thread::spawn(move||loop{
  thread::sleep(Duration::from_secs(5));
  let Ok(time)=now()else{continue};
  crate::persistent::evict_idle(&app);
  let runtime=app.state::<Runtime>();
  let Ok(lease)=runtime.acquire()else{continue};
  let due=with_store(app.state::<AppStore>(),|s|s.claim_schedule(time));
  if let Ok(Some((schedule,run)))=due{
   if let Err(error)=execute_workflow(&app,schedule.workflow_id,schedule.model_id,schedule.input,Some(run),&lease.flag){
    let status=if lease.flag.load(Ordering::SeqCst){"cancelled"}else{"failed"};
    let _=with_store(app.state::<AppStore>(),|s|s.finish_run(run,status,&error));
   }
  }
 });
}
