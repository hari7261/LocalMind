use super::{Error,Result,Store};
use crate::runtime::Source;
use rusqlite::params;
use serde::Serialize;
#[derive(Debug)]pub struct Chunk{pub id:i64,pub body:String}
#[derive(Serialize)]pub struct EmbeddingStatus{pub indexed:i64,pub total:i64}
pub fn normalized(v:&[f32])->Result<Vec<f32>>{
 if v.is_empty()||v.len()>4096||v.iter().any(|x|!x.is_finite()){return Err(Error::Invalid("Invalid embedding vector"))}
 let norm=v.iter().map(|x|(*x as f64).powi(2)).sum::<f64>().sqrt();
 if norm<1e-12||!norm.is_finite(){return Err(Error::Invalid("Invalid vector norm"))}
 Ok(v.iter().map(|x|(*x as f64/norm) as f32).collect())
}
impl Store{
 pub fn embedding_status(&self,hash:&str)->Result<EmbeddingStatus>{
  Ok(EmbeddingStatus{indexed:self.0.query_row("SELECT count(*) FROM chunk_embeddings WHERE model_hash=?1",[hash],|r|r.get(0))?,total:self.0.query_row("SELECT count(*) FROM chunks",[],|r|r.get(0))?})
 }
 pub fn embedding_chunks(&self,document:i64,hash:&str)->Result<Vec<Chunk>>{
  let exists:bool=self.0.query_row("SELECT EXISTS(SELECT 1 FROM documents WHERE id=?1)",[document],|r|r.get(0))?;
  if !exists{return Err(Error::Invalid("Document not found"))}
  let mut s=self.0.prepare("SELECT c.id,c.body FROM chunks c WHERE c.document_id=?1 AND NOT EXISTS(SELECT 1 FROM chunk_embeddings e WHERE e.chunk_id=c.id AND e.model_hash=?2) ORDER BY c.ordinal LIMIT 65")?;
  let rows=s.query_map(params![document,hash],|r|Ok(Chunk{id:r.get(0)?,body:r.get(1)?}))?;
  Ok(rows.collect::<rusqlite::Result<_>>()?)
 }
 pub fn save_embeddings(&mut self,hash:&str,rows:&[(i64,Vec<f32>)])->Result<()>{
  let tx=self.0.transaction()?;
  let count:i64=tx.query_row("SELECT count(*) FROM chunk_embeddings WHERE model_hash=?1",[hash],|r|r.get(0))?;
  if count+rows.len() as i64>1000{return Err(Error::Invalid("Semantic index limit is 1000 chunks per model"))}
  for (id,vector) in rows{
   let v=normalized(vector)?;
   let bytes=v.iter().flat_map(|x|x.to_le_bytes()).collect::<Vec<_>>();
   tx.execute("INSERT INTO chunk_embeddings(chunk_id,model_hash,vector) VALUES(?1,?2,?3) ON CONFLICT(chunk_id,model_hash) DO UPDATE SET vector=excluded.vector",params![id,hash,bytes])?;
  }
  tx.commit()?;Ok(())
 }
 pub fn hybrid_retrieve(&self,hash:&str,query:&str,vector:&[f32])->Result<Vec<Source>>{
  let q=normalized(vector)?;
  let status=self.embedding_status(hash)?;
  if status.indexed==0{return Err(Error::Invalid("No semantic chunks indexed for this model"))}
  let mut s=self.0.prepare("SELECT d.name,c.ordinal,c.body,e.vector FROM chunk_embeddings e JOIN chunks c ON c.id=e.chunk_id JOIN documents d ON d.id=c.document_id WHERE e.model_hash=?1 LIMIT 1001")?;
  let mut rows=s.query([hash])?;
  let mut scores=Vec::new();
  while let Some(r)=rows.next()?{
   let bytes:Vec<u8>=r.get(3)?;
   if bytes.len()!=q.len()*4{return Err(Error::Invalid("Embedding dimension changed; rebuild index"))}
   let mut score=0f64;
   for (b,x) in bytes.chunks_exact(4).zip(&q){let y=f32::from_le_bytes(b.try_into().unwrap());if !y.is_finite(){return Err(Error::Invalid("Corrupt embedding"))}score+=y as f64*(*x as f64);}
   scores.push((score,Source{document_name:r.get(0)?,chunk_ordinal:r.get(1)?,excerpt:r.get(2)?}));
  }
  scores.sort_by(|a,b|b.0.total_cmp(&a.0).then_with(||a.1.document_name.cmp(&b.1.document_name)).then_with(||a.1.chunk_ordinal.cmp(&b.1.chunk_ordinal)));
  let lexical=self.search_documents(query)?;
  // Reciprocal rank fusion, keyed by source identity; retain top four sources.
  let mut fused:Vec<(f64,Source)>=Vec::new();
  for (rank,source) in scores.into_iter().take(12).map(|x|x.1).enumerate().chain(lexical.into_iter().enumerate()){
   let weight=1.0/(60.0+rank as f64+1.0);
   if let Some(entry)=fused.iter_mut().find(|(_,s)|s.document_name==source.document_name&&s.chunk_ordinal==source.chunk_ordinal&&s.excerpt==source.excerpt){entry.0+=weight;}
   else{fused.push((weight,source));}
  }
  fused.sort_by(|a,b|b.0.total_cmp(&a.0));
  Ok(fused.into_iter().take(4).map(|x|x.1).collect())
 }
}
#[cfg(test)]mod tests{
 use super::*;use rusqlite::Connection;
 #[test]fn vector_search_and_delete(){
  let mut db=Store::initialize(Connection::open_in_memory().unwrap()).unwrap();
  let a=db.import_document("first","a","motor vehicle").unwrap();
  let b=db.import_document("second","b","fruit").unwrap();
  let ca=db.embedding_chunks(a,"model").unwrap()[0].id;let cb=db.embedding_chunks(b,"model").unwrap()[0].id;
  db.save_embeddings("model",&[(ca,vec![1.,0.]),(cb,vec![0.,1.])]).unwrap();
  assert_eq!(db.hybrid_retrieve("model","automobile",&[1.,0.]).unwrap()[0].document_name,"first");
  db.delete_document(a).unwrap();assert_eq!(db.embedding_status("model").unwrap().indexed,1);
  assert!(normalized(&[f32::NAN]).is_err());
 }
}
