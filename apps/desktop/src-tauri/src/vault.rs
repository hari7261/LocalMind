//! Current-user Windows DPAPI protects the SQLCipher key. Fail closed on key loss.
use localmind_storage::Store;
use rand::{rngs::OsRng,RngCore};
use serde::Serialize;
use std::{fs,io::Write,path::Path};
use tauri::{AppHandle,Manager};
use zeroize::{Zeroize,Zeroizing};
const LEGACY:&str="workspace.sqlite";
const DB:&str="workspace.protected.sqlite";
const KEY:&str="workspace.dpapi";
#[cfg(windows)]
fn dpapi(bytes:&[u8],protect:bool)->Result<Zeroizing<Vec<u8>>,String>{
 use windows_sys::Win32::{Foundation::LocalFree,Security::Cryptography::{CryptProtectData,CryptUnprotectData,CRYPT_INTEGER_BLOB,CRYPTPROTECT_UI_FORBIDDEN}};
 let input=CRYPT_INTEGER_BLOB{cbData:bytes.len().try_into().map_err(|_|"Invalid key blob")?,pbData:bytes.as_ptr() as *mut u8};
 let mut output:CRYPT_INTEGER_BLOB=unsafe{std::mem::zeroed()};
 let ok=unsafe{if protect{CryptProtectData(&input,std::ptr::null(),std::ptr::null(),std::ptr::null_mut(),std::ptr::null(),CRYPTPROTECT_UI_FORBIDDEN,&mut output)}
 else{CryptUnprotectData(&input,std::ptr::null_mut(),std::ptr::null(),std::ptr::null_mut(),std::ptr::null(),CRYPTPROTECT_UI_FORBIDDEN,&mut output)}};
 if ok==0||output.pbData.is_null(){return Err("Windows could not protect or unlock the workspace key".into())}
 let slice=unsafe{std::slice::from_raw_parts_mut(output.pbData,output.cbData as usize)};
 let data=Zeroizing::new(slice.to_vec());slice.zeroize();
 unsafe{LocalFree(output.pbData as _);}
 Ok(data)
}
#[cfg(not(windows))]
fn dpapi(_: &[u8],_:bool)->Result<Zeroizing<Vec<u8>>,String>{Err("Encrypted workspace requires Windows DPAPI".into())}
fn key(dir:&Path)->Result<Zeroizing<[u8;32]>,String>{
 let path=dir.join(KEY);
 if path.exists(){
  let metadata=fs::symlink_metadata(&path).map_err(|_|"Cannot inspect key")?;
  if !metadata.is_file()||metadata.len()>16384{return Err("Invalid workspace key file".into())}
  let data=fs::read(&path).map_err(|_|"Cannot read workspace key")?;
  let plain=dpapi(&data,false)?;
  let mut out=Zeroizing::new([0u8;32]);
  if plain.len()!=out.len(){return Err("Invalid workspace key length".into())}
  out.copy_from_slice(&plain);return Ok(out)
 }
 if dir.join(DB).exists(){return Err("Workspace key is missing; refusing to overwrite your encrypted database".into())}
 let mut key=Zeroizing::new([0u8;32]);OsRng.fill_bytes(&mut *key);
 let protected=dpapi(&*key,true)?;
 let mut temp=tempfile::NamedTempFile::new_in(dir).map_err(|_|"Cannot create workspace key")?;
 temp.write_all(&protected).and_then(|_|temp.as_file().sync_all()).map_err(|_|"Cannot write workspace key")?;
 temp.persist_noclobber(path).map_err(|_|"Cannot publish workspace key")?;
 Ok(key)
}
pub fn open_workspace(dir:&Path)->Result<Store,String>{
 let key=key(dir)?;
 let target=dir.join(DB);let legacy=dir.join(LEGACY);
 if target.exists(){return Store::open_encrypted(&target,&key).map_err(|e|format!("Encrypted workspace unavailable: {e}"))}
 let scratch=tempfile::tempdir_in(dir).map_err(|_|"Cannot create encrypted migration directory")?;
 let candidate=scratch.path().join("protected.sqlite");
 if legacy.exists(){
  let old=Store::open(&legacy).map_err(|e|format!("Legacy workspace unavailable: {e}"))?;
  old.check_integrity().map_err(|e|e.to_string())?;
  old.export_encrypted(&candidate,&key).map_err(|e|e.to_string())?;
 }else{drop(Store::open_encrypted(&candidate,&key).map_err(|e|e.to_string())?);}
 let verified=Store::open_encrypted(&candidate,&key).map_err(|e|e.to_string())?;
 verified.check_integrity().map_err(|e|e.to_string())?;drop(verified);
 // Same-volume rename, no replacement. The legacy database is never modified by cleanup here.
 if target.exists(){return Err("Encrypted database unexpectedly exists".into())}
 fs::rename(&candidate,&target).map_err(|_|"Cannot publish encrypted workspace")?;
 Store::open_encrypted(&target,&key).map_err(|e|e.to_string())
}
#[derive(Serialize)]pub struct VaultStatus{encrypted:bool,legacy_copy_present:bool}
#[tauri::command]pub fn vault_status(app:AppHandle)->Result<VaultStatus,String>{
 let dir=app.path().app_data_dir().map_err(|e|e.to_string())?;
 Ok(VaultStatus{encrypted:dir.join(DB).is_file(),legacy_copy_present:[LEGACY,"workspace.sqlite-wal","workspace.sqlite-shm","workspace.sqlite-journal"].iter().any(|p|dir.join(p).exists())})
}
#[tauri::command]pub fn remove_legacy_copy(app:AppHandle)->Result<(),String>{
 let state=app.state::<crate::AppStore>();let db=state.lock().map_err(|_|"Storage unavailable")?;
 db.check_integrity().map_err(|e|e.to_string())?;
 let dir=app.path().app_data_dir().map_err(|e|e.to_string())?;
 if !dir.join(DB).is_file(){return Err("Encrypted workspace missing".into())}
 let backups=dir.join("backups");
 let has_backup=fs::read_dir(backups).map_err(|_|"Create an encrypted backup first")?.filter_map(Result::ok).any(|x|x.file_name().to_string_lossy().ends_with(".lmbak")&&x.file_type().map(|t|t.is_file()).unwrap_or(false));
 if !has_backup{return Err("Create an encrypted backup first".into())}
 for name in [LEGACY,"workspace.sqlite-wal","workspace.sqlite-shm","workspace.sqlite-journal"]{
  let path=dir.join(name);
  match fs::symlink_metadata(&path){Ok(m) if m.is_file()=>fs::remove_file(path).map_err(|_|"Unable to remove legacy database file")?,Ok(_)=>return Err("Unexpected legacy file type".into()),Err(e) if e.kind()==std::io::ErrorKind::NotFound=>{},Err(_)=>return Err("Cannot inspect legacy database".into())}
 }
 Ok(())
}
#[cfg(all(test,windows))]mod tests{
 use super::*;
 #[test]fn dpapi_and_encrypted_restart(){
  let dir=tempfile::tempdir().unwrap();let mut store=open_workspace(dir.path()).unwrap();
  let id=store.create("Secret").unwrap();store.append_user_message(id,"Persisted").unwrap();drop(store);
  let store=open_workspace(dir.path()).unwrap();assert_eq!(store.messages(id).unwrap()[0].content,"Persisted");drop(store);
  fs::remove_file(dir.path().join(KEY)).unwrap();assert!(open_workspace(dir.path()).is_err());
 }
}
