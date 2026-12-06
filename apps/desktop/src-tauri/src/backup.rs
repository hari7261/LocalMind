//! Password-encrypted authenticated snapshots. Live SQLite remains plaintext.
use crate::{AppStore,with_store};
use aes_gcm::{Aes256Gcm,KeyInit,Nonce,aead::{Aead,Payload}};
use argon2::{Argon2,Algorithm,Version,Params};
use rand::{rngs::OsRng,RngCore};
use serde::Serialize;
use std::{fs,io::Write,path::{Path,PathBuf}};
use tauri::{AppHandle,Manager};
use zeroize::Zeroizing;
const MAGIC:&[u8;8]=b"LMBACK01";
const MAX:usize=64*1024*1024;
#[derive(Serialize)]pub struct Backup{pub name:String,pub bytes:u64}
fn key(password:&str,salt:&[u8])->Result<Zeroizing<[u8;32]>,String>{
 if password.chars().count()<12||password.len()>1024{return Err("Use a passphrase of at least 12 characters".into())}
 let params=Params::new(32768,3,1,Some(32)).map_err(|_|"Invalid KDF parameters")?;
 let mut k=Zeroizing::new([0u8;32]);
 Argon2::new(Algorithm::Argon2id,Version::V0x13,params).hash_password_into(password.as_bytes(),salt,&mut *k).map_err(|_|"Key derivation failed")?;
 Ok(k)
}
fn seal(password:&str,data:&[u8])->Result<Vec<u8>,String>{
 if data.len()>MAX{return Err("Backup exceeds size limit".into())}
 let mut salt=[0u8;16];let mut nonce=[0u8;12];OsRng.fill_bytes(&mut salt);OsRng.fill_bytes(&mut nonce);
 let mut header=MAGIC.to_vec();header.extend(salt);header.extend(nonce);
 let key=key(password,&salt)?;
 let cipher=Aes256Gcm::new_from_slice(&*key).map_err(|_|"Invalid key")?;
 let encrypted=cipher.encrypt(Nonce::from_slice(&nonce),Payload{msg:data,aad:&header}).map_err(|_|"Backup encryption failed")?;
 header.extend(encrypted);Ok(header)
}
fn open(password:&str,data:&[u8])->Result<Zeroizing<Vec<u8>>,String>{
 if data.len()<52||data.len()>MAX+52||&data[..8]!=MAGIC{return Err("Invalid backup format".into())}
 let key=key(password,&data[8..24])?;
 let cipher=Aes256Gcm::new_from_slice(&*key).map_err(|_|"Invalid key")?;
 let plain=cipher.decrypt(Nonce::from_slice(&data[24..36]),Payload{msg:&data[36..],aad:&data[..36]}).map_err(|_|"Wrong passphrase or damaged backup")?;
 Ok(Zeroizing::new(plain))
}
fn dir(app:&AppHandle)->Result<PathBuf,String>{let p=app.path().app_data_dir().map_err(|e|e.to_string())?.join("backups");fs::create_dir_all(&p).map_err(|_|"Cannot create backup directory")?;Ok(p)}
fn valid_name(name:&str)->bool{name.starts_with("backup-")&&name.ends_with(".lmbak")&&name.len()<90&&name.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'-'||b==b'.')}
fn read_limited(path:&Path)->Result<Vec<u8>,String>{
 use std::io::Read;
 let file=fs::File::open(path).map_err(|_|"Cannot open backup")?;
 let mut data=Vec::new();file.take((MAX+53) as u64).read_to_end(&mut data).map_err(|_|"Cannot read backup")?;
 if data.len()>MAX+52{return Err("Backup exceeds limit".into())}Ok(data)
}
#[tauri::command]pub async fn create_backup(app:AppHandle,password:String)->Result<Backup,String>{
 let password=Zeroizing::new(password);
 tauri::async_runtime::spawn_blocking(move||{
  let dir=dir(&app)?;let scratch=tempfile::tempdir_in(&dir).map_err(|_|"Cannot create backup scratch space")?;
  let snapshot=scratch.path().join("snapshot.sqlite");
  with_store(app.state::<AppStore>(),|db|db.snapshot(&snapshot))?;
  let data=Zeroizing::new(read_limited(&snapshot)?);let encrypted=seal(&password,&data)?;
  let mut random=[0u8;12];OsRng.fill_bytes(&mut random);
  let name=format!("backup-{}.lmbak",random.iter().map(|v|format!("{v:02x}")).collect::<String>());
  let mut out=tempfile::NamedTempFile::new_in(&dir).map_err(|_|"Cannot create encrypted backup")?;
  out.write_all(&encrypted).and_then(|_|out.as_file().sync_all()).map_err(|_|"Cannot write backup")?;
  out.persist_noclobber(dir.join(&name)).map_err(|_|"Cannot finalize backup")?;
  Ok(Backup{name,bytes:encrypted.len() as u64})
 }).await.map_err(|e|e.to_string())?
}
#[tauri::command]pub fn list_backups(app:AppHandle)->Result<Vec<Backup>,String>{
 let mut out=Vec::new();for entry in fs::read_dir(dir(&app)?).map_err(|_|"Cannot list backups")?{
  let e=entry.map_err(|_|"Cannot read backup entry")?;let name=e.file_name().to_string_lossy().into_owned();
  if valid_name(&name)&&e.file_type().map_err(|_|"Cannot inspect backup")?.is_file(){out.push(Backup{name,bytes:e.metadata().map_err(|_|"Cannot inspect backup")?.len()});}
 }
 out.sort_by(|a,b|a.name.cmp(&b.name));Ok(out)
}
#[tauri::command]pub async fn verify_backup(app:AppHandle,name:String,password:String)->Result<(),String>{
 let password=Zeroizing::new(password);
 tauri::async_runtime::spawn_blocking(move||{
  if !valid_name(&name){return Err("Invalid backup name".into())}
  let dir=dir(&app)?;let source=dir.join(name);
  if !fs::symlink_metadata(&source).map_err(|_|"Backup missing")?.file_type().is_file(){return Err("Invalid backup file".into())}
  let encrypted=read_limited(&source)?;let plain=open(&password,&encrypted)?;
  let mut file=tempfile::NamedTempFile::new_in(&dir).map_err(|_|"Cannot create verification file")?;
  file.write_all(&plain).map_err(|_|"Cannot write verification file")?;file.flush().map_err(|_|"Cannot flush verification file")?;
  localmind_storage::Store::verify_snapshot(file.path()).map_err(|e|e.to_string())
 }).await.map_err(|e|e.to_string())?
}
#[cfg(test)]mod tests{
 use super::*;
 #[test]fn authenticated_roundtrip(){let p="long test passphrase";let mut data=seal(p,b"sqlite").unwrap();assert_eq!(&**open(p,&data).unwrap(),b"sqlite");assert!(open("wrong passphrase here",&data).is_err());let n=data.len()-1;data[n]^=1;assert!(open(p,&data).is_err());}
 #[test]fn rejects_paths(){assert!(!valid_name("../backup-x.lmbak"));assert!(valid_name("backup-123.lmbak"));}
}

#[tauri::command]pub async fn restore_backup(app:AppHandle,name:String,password:String)->Result<Backup,String>{
 let password=Zeroizing::new(password);
 tauri::async_runtime::spawn_blocking(move||{
  let runtime=app.state::<crate::runtime::Runtime>();
  let _lease=runtime.acquire()?;
  if !valid_name(&name){return Err("Invalid backup name".into())}
  let dir=dir(&app)?;
  let source=dir.join(name);
  if !fs::symlink_metadata(&source).map_err(|_|"Backup missing")?.file_type().is_file(){return Err("Invalid backup file".into())}
  let plain=open(&password,&read_limited(&source)?)?;
  let scratch=tempfile::tempdir_in(&dir).map_err(|_|"Cannot create restore scratch space")?;
  let incoming=scratch.path().join("incoming.sqlite");
  let mut f=fs::File::create(&incoming).map_err(|_|"Cannot create restore file")?;
  f.write_all(&plain).and_then(|_|f.sync_all()).map_err(|_|"Cannot write restore file")?;
  drop(f);
  localmind_storage::Store::verify_snapshot(&incoming).map_err(|e|e.to_string())?;
  let current=scratch.path().join("current.sqlite");
  // Hold the storage mutex throughout the safety snapshot and restore.
  let state=app.state::<AppStore>();
  let mut db=state.lock().map_err(|_|"Storage unavailable")?;
  db.snapshot(&current).map_err(|e|e.to_string())?;
  let before=Zeroizing::new(read_limited(&current)?);
  let encrypted=seal(&password,&before)?;
  let mut random=[0u8;12];OsRng.fill_bytes(&mut random);
  let name=format!("backup-{}.lmbak",random.iter().map(|v|format!("{v:02x}")).collect::<String>());
  let mut out=tempfile::NamedTempFile::new_in(&dir).map_err(|_|"Cannot create recovery backup")?;
  out.write_all(&encrypted).and_then(|_|out.as_file().sync_all()).map_err(|_|"Cannot write recovery backup")?;
  out.persist_noclobber(dir.join(&name)).map_err(|_|"Cannot finalize recovery backup")?;
  db.restore_snapshot(&incoming).map_err(|e|format!("Restore failed; recovery backup {name}: {e}"))?;
  Ok(Backup{name,bytes:encrypted.len() as u64})
 }).await.map_err(|e|e.to_string())?
}
