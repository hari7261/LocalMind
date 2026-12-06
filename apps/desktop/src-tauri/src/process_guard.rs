//! Windows job limits constrain committed memory and kill worker trees when the host exits.
//! They are not a privilege or filesystem/network sandbox.
use std::process::{Child,Command};
#[cfg(windows)]
use std::os::windows::io::AsRawHandle;
#[cfg(windows)]
use windows_sys::Win32::{Foundation::{CloseHandle,HANDLE},System::{JobObjects::*,SystemInformation::{GlobalMemoryStatusEx,MEMORYSTATUSEX}}};

pub struct Guard {
 pub child:Child,
 #[cfg(windows)] job:HANDLE,
}
// The job handle is owned by this guard, not thread-affine, and may be closed by its new owner.
#[cfg(windows)] unsafe impl Send for Guard {}
impl Guard {
 pub fn spawn(cmd:&mut Command,bytes:usize)->Result<Self,String>{
  #[cfg(windows)] unsafe {
   let job=CreateJobObjectW(std::ptr::null(),std::ptr::null());
   if job.is_null(){return Err("Cannot create Windows worker job".into())}
   let mut limits:JOBOBJECT_EXTENDED_LIMIT_INFORMATION=std::mem::zeroed();
   limits.BasicLimitInformation.LimitFlags=JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE|JOB_OBJECT_LIMIT_JOB_MEMORY|JOB_OBJECT_LIMIT_ACTIVE_PROCESS;
   limits.BasicLimitInformation.ActiveProcessLimit=1;
   limits.JobMemoryLimit=bytes;
   if SetInformationJobObject(job,JobObjectExtendedLimitInformation,&limits as *const _ as *const _,std::mem::size_of_val(&limits) as u32)==0{
    CloseHandle(job);return Err("Cannot apply Windows worker limits".into())
   }
   // Do not propagate application secrets, proxy settings or arbitrary DLL lookup paths.
   let Some(root)=std::env::var_os("SystemRoot")else{CloseHandle(job);return Err("Windows system root unavailable".into())};
   let system=std::path::PathBuf::from(&root).join("System32");
   cmd.env_clear().env("SystemRoot",&root).env("WINDIR",&root).env("PATH",&system).current_dir(&system);
   let mut child=match cmd.spawn(){Ok(c)=>c,Err(_)=>{CloseHandle(job);return Err("Cannot launch worker".into())}};
   if AssignProcessToJobObject(job,child.as_raw_handle() as HANDLE)==0{
    let _=child.kill();let _=child.wait();CloseHandle(job);return Err("Cannot attach worker to Windows job".into())
   }
   Ok(Self{child,job})
  }
  #[cfg(not(windows))] {let _=(cmd,bytes);Err("Worker isolation is supported on Windows only".into())}
 }
}
impl Drop for Guard{
 fn drop(&mut self){
  #[cfg(windows)] unsafe{CloseHandle(self.job);}
  let _=self.child.kill();let _=self.child.wait();
 }
}
pub fn memory_status()->Result<(u64,u64),String>{
 #[cfg(windows)] unsafe{
  let mut info:MEMORYSTATUSEX=std::mem::zeroed();info.dwLength=std::mem::size_of::<MEMORYSTATUSEX>() as u32;
  if GlobalMemoryStatusEx(&mut info)==0{return Err("Cannot measure device memory".into())}
  Ok((info.ullTotalPhys,info.ullAvailPhys))
 }
 #[cfg(not(windows))] {Err("Windows only".into())}
}
pub fn inference_budget()->Result<usize,String>{
 #[cfg(windows)] unsafe{
  let mut info:MEMORYSTATUSEX=std::mem::zeroed();info.dwLength=std::mem::size_of::<MEMORYSTATUSEX>() as u32;
  if GlobalMemoryStatusEx(&mut info)==0{return Err("Cannot measure available RAM".into())}
  let available=info.ullAvailPhys;
  let budget=available.saturating_sub(512*1024*1024).min(info.ullTotalPhys/2).min(16*1024*1024*1024);
  if budget<512*1024*1024{return Err("Insufficient available RAM for inference".into())}
  usize::try_from(budget).map_err(|_|"Memory budget overflow".into())
 }
 #[cfg(not(windows))] {Err("Windows only".into())}
}
#[cfg(all(test,windows))]
mod tests{
 use super::*;
 #[test]fn guarded_process(){let mut cmd=Command::new(std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32").join("cmd.exe"));cmd.args(["/C","exit","0"]);let mut guard=Guard::spawn(&mut cmd,128*1024*1024).unwrap();assert!(guard.child.wait().unwrap().success());}
}
