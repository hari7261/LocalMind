//! Document extraction runs in a separate process. No paths or network endpoints are accepted.
use std::{io::{self,Cursor,Read,Write},process::{Command,Stdio,Child},thread,time::{Duration,Instant}};
const MAX_INPUT:usize=5_000_000;
const MAX_OUTPUT:usize=2_000_000;
const MAX_ARCHIVE:u64=32_000_000;

fn archive(bytes:&[u8])->Result<zip::ZipArchive<Cursor<&[u8]>>,String>{
 let mut z=zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_|"Invalid Office archive")?;
 if z.len()>1000{return Err("Office archive has too many entries".into())}
 let mut total=0u64;
 for i in 0..z.len(){
  let f=z.by_index(i).map_err(|_|"Invalid archive entry")?;
  if f.encrypted()||f.size()>MAX_ARCHIVE||f.enclosed_name().is_none(){return Err("Unsupported archive entry".into())}
  total=total.checked_add(f.size()).ok_or("Archive size overflow")?;
  if total>MAX_ARCHIVE{return Err("Expanded archive exceeds 32 MB".into())}
 }
 Ok(z)
}
fn check_output(s:String)->Result<String,String>{
 if s.trim().is_empty(){return Err("No extractable text. Scanned PDF OCR is not supported.".into())}
 if s.len()>MAX_OUTPUT||s.chars().count()>500_000{return Err("Extracted text exceeds size limit".into())}
 Ok(s.replace('\0',""))
}
fn extract(ext:&str,bytes:&[u8])->Result<String,String>{
 if bytes.is_empty()||bytes.len()>MAX_INPUT{return Err("Invalid input size".into())}
 let text=match ext {
  "txt"|"md"|"csv"=>String::from_utf8(bytes.to_vec()).map_err(|_|"Only UTF-8 text is supported")?,
  "ocr-pdf"|"png"|"jpg"|"jpeg"=>crate::ocr::recognize(ext,bytes)?,
  "pdf"=>{
   if !bytes.starts_with(b"%PDF-"){return Err("Invalid PDF header".into())}
   pdf_extract::extract_text_from_mem(bytes).map_err(|_|"Unable to extract PDF text")?
  },
  "docx"=>{
   let mut z=archive(bytes)?;
   let f=z.by_name("word/document.xml").map_err(|_|"Missing Word document body")?;
   let mut xml=String::new();f.take(MAX_ARCHIVE+1).read_to_string(&mut xml).map_err(|_|"Invalid Word XML")?;
   if xml.len() as u64>MAX_ARCHIVE{return Err("Word XML exceeds limit".into())}
   let opts=roxmltree::ParsingOptions{allow_dtd:false,nodes_limit:250_000,..Default::default()};
   let d=roxmltree::Document::parse_with_options(&xml,opts).map_err(|_|"Invalid Word XML")?;
   let mut s=String::new();
   for p in d.descendants().filter(|n|n.has_tag_name(("http://schemas.openxmlformats.org/wordprocessingml/2006/main","p"))){
    for t in p.descendants().filter(|n|n.has_tag_name(("http://schemas.openxmlformats.org/wordprocessingml/2006/main","t"))){
     if let Some(v)=t.text(){s.push_str(v);}
    }
    s.push('\n');if s.len()>MAX_OUTPUT{return Err("Word text exceeds limit".into())}
   }
   s
  },
  "xlsx"=>{
   use calamine::{Reader,Xlsx,open_workbook_from_rs};
   archive(bytes)?;
   let mut workbook:Xlsx<_>=open_workbook_from_rs(Cursor::new(bytes)).map_err(|_|"Invalid workbook")?;
   let names=workbook.sheet_names();
   if names.len()>100{return Err("Too many worksheets".into())}
   let mut s=String::new();let mut cells=0usize;
   for name in names {
    let range=workbook.worksheet_range(&name).map_err(|_|"Cannot read worksheet")?;
    s.push_str(&format!("Sheet: {name}\n"));
    for (i,row) in range.rows().enumerate(){
     cells=cells.checked_add(row.len()).ok_or("Too many cells")?;
     if cells>100_000{return Err("Workbook exceeds 100,000 cells".into())}
     s.push_str(&format!("Row {}: ",i+1));
     for (j,cell) in row.iter().enumerate(){if j>0{s.push_str(" | ")}s.push_str(&cell.to_string());if s.len()>MAX_OUTPUT{return Err("Workbook text exceeds limit".into())}}
     s.push('\n');
    }
   }
   s
  },
  _=>return Err("Unsupported document format".into()),
 };
 check_output(text)
}
pub fn entry(ext:&str){
 let mut bytes=Vec::new();
 let result=io::stdin().lock().take((MAX_INPUT+1) as u64).read_to_end(&mut bytes).map_err(|_|"Failed to read document".to_string()).and_then(|_|extract(ext,&bytes));
 let _=serde_json::to_writer(io::stdout().lock(),&result);
}

pub fn extract_isolated(ext:&str,bytes:Vec<u8>)->Result<String,String>{
 if !matches!(ext,"txt"|"md"|"csv"|"pdf"|"docx"|"xlsx"|"ocr-pdf"|"png"|"jpg"|"jpeg"){return Err("Unsupported document format".into())}
 let exe=std::env::current_exe().map_err(|_|"Cannot locate extraction worker")?;
 let mut cmd=Command::new(exe);
 cmd.arg("--parse-document").arg(ext).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
 #[cfg(windows)] {use std::os::windows::process::CommandExt;cmd.creation_flags(0x08000000);}
 let mut guard=crate::process_guard::Guard::spawn(&mut cmd,512*1024*1024)?;
 let mut input=guard.child.stdin.take().ok_or("Missing worker input")?;
 let output=guard.child.stdout.take().ok_or("Missing worker output")?;
 let writer=thread::spawn(move||input.write_all(&bytes));
 let reader=thread::spawn(move||{let mut v=Vec::new();output.take((MAX_OUTPUT*6+1024) as u64).read_to_end(&mut v).map(|_|v)});
 let start=Instant::now();
 let result=loop {
  if start.elapsed()>Duration::from_secs(if matches!(ext,"ocr-pdf"|"png"|"jpg"|"jpeg"){120}else{30}){break Err("Document extraction timed out".to_string())}
  match guard.child.try_wait(){
   Ok(Some(s)) if s.success()=>break Ok(()),
   Ok(Some(_))=>break Err("Document extraction worker failed".into()),
   Ok(None)=>thread::sleep(Duration::from_millis(50)),
   Err(_)=>break Err("Cannot monitor extraction worker".into())
  }
 };
 drop(guard);
 let _=writer.join();
 let bytes=reader.join().map_err(|_|"Worker reader failed")?.map_err(|_|"Worker output failed")?;
 result?;
 let decoded:Result<String,String>=serde_json::from_slice(&bytes).map_err(|_|"Invalid extraction worker result")?;
 decoded.and_then(check_output)
}
#[cfg(test)] mod tests{
 use super::*;
 #[test]fn valid_and_invalid_inputs(){
  assert_eq!(extract("txt",b"hello").unwrap(),"hello");
  assert!(extract("txt",&[255]).is_err());
  assert!(extract("pdf",b"not pdf").is_err());
  assert!(extract("docx",b"not zip").is_err());
  assert!(extract("xlsx",b"not zip").is_err());
  assert!(extract("exe",b"no").is_err());
 }
 #[test]fn docx_fixture(){
  let mut z=zip::ZipWriter::new(Cursor::new(Vec::new()));
  z.start_file("word/document.xml",zip::write::SimpleFileOptions::default()).unwrap();
  z.write_all(br#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>Invoice 42</w:t></w:r></w:p></w:body></w:document>"#).unwrap();
  let bytes=z.finish().unwrap().into_inner();
  assert_eq!(extract("docx",&bytes).unwrap().trim(),"Invoice 42");
 }
}
