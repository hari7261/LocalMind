//! Restrict worker writes and child creation before parsing untrusted data.
#[cfg(windows)]
pub fn lockdown()->Result<(),String>{
 use windows_sys::Win32::{Foundation::{CloseHandle,HANDLE},Security::{AllocateAndInitializeSid,FreeSid,GetLengthSid,SetTokenInformation,TokenIntegrityLevel,TOKEN_MANDATORY_LABEL,TOKEN_ADJUST_DEFAULT,TOKEN_QUERY,SID_IDENTIFIER_AUTHORITY},System::Threading::{GetCurrentProcess,OpenProcessToken,SetProcessMitigationPolicy,ProcessExtensionPointDisablePolicy,ProcessChildProcessPolicy}};
 unsafe{
  let mut token:HANDLE=std::ptr::null_mut();
  if OpenProcessToken(GetCurrentProcess(),TOKEN_ADJUST_DEFAULT|TOKEN_QUERY,&mut token)==0{return Err("Cannot open worker token".into())}
  let authority=SID_IDENTIFIER_AUTHORITY{Value:[0,0,0,0,0,16]};
  let mut sid=std::ptr::null_mut();
  if AllocateAndInitializeSid(&authority,1,4096,0,0,0,0,0,0,0,&mut sid)==0{CloseHandle(token);return Err("Cannot allocate low-integrity SID".into())}
  let mut label:TOKEN_MANDATORY_LABEL=std::mem::zeroed();label.Label.Sid=sid;label.Label.Attributes=0x20;
  let lowered=SetTokenInformation(token,TokenIntegrityLevel,&label as *const _ as *const _,std::mem::size_of_val(&label) as u32+GetLengthSid(sid));
  FreeSid(sid);CloseHandle(token);
  if lowered==0{return Err("Cannot lower worker integrity".into())}
  let enabled=1u32;
  if SetProcessMitigationPolicy(ProcessExtensionPointDisablePolicy,&enabled as *const _ as *const _,4)==0||SetProcessMitigationPolicy(ProcessChildProcessPolicy,&enabled as *const _ as *const _,4)==0{return Err("Cannot establish worker mitigation policy".into())}
  Ok(())
 }
}
#[cfg(not(windows))]
pub fn lockdown()->Result<(),String>{Err("Windows worker security is required".into())}
