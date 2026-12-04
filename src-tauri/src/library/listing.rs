//! 전체 ID·파일명만 먼저 읽고 실제 표시 범위의 상세만 조회한다. 정렬과 선택은 화면 범위와 독립적이다.
use super::*;
#[derive(Clone,Serialize)]
pub struct Entry {pub id:String,pub name:String}
pub(super) fn index(db:&Connection,root:&str,query:&str,kind:&str,primary:&str)->Result<Vec<Entry>,String>{
 let mut stmt=db.prepare("SELECT t.id,t.path,COALESCE(json_extract(metadata,'$.album'),''),COALESCE(json_extract(metadata,'$.artist'),''),COALESCE(json_extract(metadata,'$.title'),'') FROM tracks t LEFT JOIN track_flags f ON f.track_id=t.id WHERE t.root=?1 AND t.missing=0 AND (?3='all' OR (?3='liked' AND f.liked=1) OR (?3='recent' AND f.last_played IS NOT NULL)) AND (?2='' OR instr(lower(metadata),lower(?2))>0 OR instr(lower(path),lower(?2))>0)").map_err(|e|e.to_string())?;
 let rows=stmt.query_map(params![root,query,kind],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,String>(3)?,r.get::<_,String>(4)?))).map_err(|e|e.to_string())?;
 let mut rows=rows.map(|r|{let(id,path,album,artist,title)=r.map_err(|e|e.to_string())?;let name=Path::new(&path).file_name().unwrap_or_default().to_string_lossy().to_string();let keys=[name.to_lowercase(),album.to_lowercase(),artist.to_lowercase(),title.to_lowercase()];Ok((Entry{id,name},keys))}).collect::<Result<Vec<_>,String>>()?;
 let first=match primary{"album"=>1,"artist"=>2,"title"=>3,_=>0};let mut order=vec![first];order.extend((0..4).filter(|i|*i!=first));
 rows.sort_by(|a,b|{for i in &order {let x=&a.1[*i];let y=&b.1[*i];let cmp=match(x.is_empty(),y.is_empty()){(true,false)=>std::cmp::Ordering::Greater,(false,true)=>std::cmp::Ordering::Less,_=>x.cmp(y)};if !cmp.is_eq(){return cmp}}a.0.id.cmp(&b.0.id)});
 Ok(rows.into_iter().map(|(entry,_)|entry).collect())
}
#[tauri::command]
pub async fn library_index(app:tauri::AppHandle,query:String,kind:String,sort:String)->Result<Vec<Entry>,String>{
 tauri::async_runtime::spawn_blocking(move||{let service=app.state::<Library>();let Some(root)=service.core.root()?else{return Ok(vec![])};let db=service.core.db.lock().map_err(|e|e.to_string())?;index(&db,&root,&query,&kind,&sort)}).await.map_err(|e|e.to_string())?
}
#[tauri::command]
pub async fn library_rows(app:tauri::AppHandle,ids:Vec<String>)->Result<Vec<Track>,String>{
 if ids.len()>200{return Err("표시 범위는 200곡 이하입니다.".into())}
 tauri::async_runtime::spawn_blocking(move||{let service=app.state::<Library>();let Some(root)=service.core.root()?else{return Ok(vec![])};let db=service.core.db.lock().map_err(|e|e.to_string())?;
 let mut stmt=db.prepare("SELECT t.id,t.path,t.metadata,t.conflict,t.read_error FROM json_each(?1) j JOIN tracks t ON t.id=j.value WHERE t.root=?2 AND t.missing=0 ORDER BY CAST(j.key AS INTEGER)").map_err(|e|e.to_string())?;
 let result=stmt.query_map(params![serde_json::to_string(&ids).map_err(|e|e.to_string())?,root],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,Option<String>>(3)?,r.get::<_,Option<String>>(4)?))).map_err(|e|e.to_string())?.map(|row|{let(id,path,json,conflict,read_error)=row.map_err(|e|e.to_string())?;Ok(Track{id,file_name:Path::new(&path).file_name().unwrap_or_default().to_string_lossy().into(),path,metadata:serde_json::from_str(&json).map_err(|e|e.to_string())?,conflict:conflict.is_some(),read_error})}).collect();result
 }).await.map_err(|e|e.to_string())?
}
#[cfg(test)]mod tests{
 use super::*;
 #[test]#[ignore="대량 색인 비용은 별도 계측"]fn benchmark_large_index(){
 let mut db=Connection::open_in_memory().unwrap();db.execute_batch(include_str!("schema.sql")).unwrap();
 let tx=db.transaction().unwrap();{let mut stmt=tx.prepare("INSERT INTO tracks(id,root,path,identity,size,modified,metadata,base)VALUES(?1,'root',?2,'',0,0,?3,?3)").unwrap();for i in 0..50000{let json=serde_json::json!({"artist":format!("Artist {}",i%300),"album":format!("Album {}",i%1000),"title":format!("Title {i}")}).to_string();stmt.execute(params![i.to_string(),format!("Track {i:05}.mp3"),json]).unwrap();}}tx.commit().unwrap();
 let start=std::time::Instant::now();let rows=index(&db,"root","","all","artist").unwrap();assert_eq!(rows.len(),50000);println!("HUTCH 50000곡 경량 색인 및 4기준 정렬: {:?}",start.elapsed());
 }
 #[test]fn ascending_promotion_and_empty_last(){
 let db=Connection::open_in_memory().unwrap();db.execute_batch(include_str!("schema.sql")).unwrap();
 for(id,name,album,artist,title)in[("a","A.mp3","Z","B","X"),("b","B.mp3","A","B","X"),("c","C.mp3","A","A","X"),("d","D.mp3","","","X")] {
 let metadata=serde_json::json!({"album":album,"artist":artist,"title":title}).to_string();db.execute("INSERT INTO tracks(id,root,path,identity,size,modified,metadata,base)VALUES(?1,'root',?2,'',0,0,?3,?3)",params![id,name,metadata]).unwrap();}
 let ids=|sort|index(&db,"root","","all",sort).unwrap().into_iter().map(|v|v.id).collect::<Vec<_>>();
 assert_eq!(ids("fileName"),["a","b","c","d"]);assert_eq!(ids("artist"),["c","a","b","d"]);assert_eq!(ids("album"),["b","c","a","d"]);
 assert_eq!(index(&db,"root","B.mp3","all","artist").unwrap().len(),1);
 }
}
