//! 로컬 ID3에서 앨범·개별 아티스트를 묶는다. 목록에는 경량 정보만 보내고 상세 트랙은 기존 범위 조회를 사용한다.
use super::*;
use std::collections::{BTreeMap,BTreeSet};
fn err(e:impl std::fmt::Display)->String{e.to_string()}
struct Source{id:String,path:String,title:String,artists:Vec<String>,album:String,album_artist:String,year:Option<u32>,number:Option<u32>,duration:u64}
#[derive(Clone,Serialize)]#[serde(rename_all="camelCase")]pub struct Entity{key:String,name:String,artist:String,year:Option<u32>,count:usize,duration_ms:u64,cover_ids:Vec<String>}
struct Group{entity:Entity,members:Vec<usize>,years:BTreeSet<u32>}
#[derive(Serialize)]pub struct Detail{entity:Entity,ids:Vec<String>,related:Vec<Entity>,warnings:Vec<String>}
fn sources(db:&Connection,root:&str)->Result<Vec<Source>,String>{
 let mut stmt=db.prepare("SELECT id,path,COALESCE(json_extract(metadata,'$.title'),''),COALESCE(json_extract(metadata,'$.artist'),''),COALESCE(json_extract(metadata,'$.album'),''),COALESCE(json_extract(metadata,'$.albumArtist'),''),json_extract(metadata,'$.year'),json_extract(metadata,'$.trackNumber'),COALESCE(json_extract(metadata,'$.durationMs'),0) FROM tracks WHERE root=?1 AND missing=0 ORDER BY path,id").map_err(err)?;
 let result=stmt.query_map([root],|r|{let artist:String=r.get(3)?;Ok(Source{id:r.get(0)?,path:r.get(1)?,title:r.get(2)?,artists:metadata::artists(&artist),album:r.get::<_,String>(4)?.trim().into(),album_artist:metadata::artists(&r.get::<_,String>(5)?).join("; "),year:r.get(6)?,number:r.get(7)?,duration:r.get(8)?})}).map_err(err)?.collect::<Result<Vec<_>,_>>().map_err(err);result
}
fn groups(rows:&[Source],kind:&str)->Vec<Group>{
 let mut groups=BTreeMap::<String,Group>::new();
 for(index,row)in rows.iter().enumerate(){
 let names=if kind=="artist"{row.artists.clone()}else if row.album.is_empty(){vec![]}else{vec![row.album.clone()]};
 for name in names{let artist=if kind=="album"{row.album_artist.clone()}else{String::new()};let key=serde_json::json!([kind,name,artist]).to_string();
 let group=groups.entry(key.clone()).or_insert_with(||Group{entity:Entity{key,name,artist,year:None,count:0,duration_ms:0,cover_ids:vec![]},members:vec![],years:BTreeSet::new()});group.members.push(index);group.entity.count+=1;group.entity.duration_ms=group.entity.duration_ms.saturating_add(row.duration);if let Some(year)=row.year{group.years.insert(year);}
 }
 }
 let mut result=groups.into_values().collect::<Vec<_>>();
 for group in &mut result{group.entity.year=(group.years.len()==1).then(||*group.years.first().unwrap());group.members.sort_by(|a,b|{let a=&rows[*a];let b=&rows[*b];if kind=="album"{a.number.unwrap_or(u32::MAX).cmp(&b.number.unwrap_or(u32::MAX)).then_with(||a.path.cmp(&b.path))}else{a.title.to_lowercase().cmp(&b.title.to_lowercase()).then_with(||a.path.cmp(&b.path))}});if kind=="album"{group.entity.cover_ids=group.members.iter().take(3).map(|i|rows[*i].id.clone()).collect();}}
 result.sort_by(|a,b|a.entity.name.to_lowercase().cmp(&b.entity.name.to_lowercase()).then_with(||a.entity.artist.cmp(&b.entity.artist)));result
}
fn detail(rows:&[Source],kind:&str,key:&str)->Option<Detail>{let selected=groups(rows,kind).into_iter().find(|g|g.entity.key==key)?;
 let artists=if kind=="artist"{vec![selected.entity.name.clone()]}else{metadata::artists(&selected.entity.artist)};
 let mut related=groups(rows,"album").into_iter().filter(|g|g.entity.key!=selected.entity.key&&metadata::artists(&g.entity.artist).iter().any(|a|artists.contains(a))).map(|g|g.entity).collect::<Vec<_>>();related.sort_by(|a,b|b.year.cmp(&a.year).then_with(||a.name.cmp(&b.name)));
 let mut warnings=vec![];if kind=="album"{if selected.entity.artist.is_empty(){warnings.push("앨범 아티스트 없음".into());}if selected.years.len()>1{warnings.push("연도 불일치".into());}let mut numbers=BTreeSet::new();if selected.members.iter().filter_map(|i|rows[*i].number).any(|n|!numbers.insert(n)){warnings.push("트랙 번호 중복".into());}}
 Some(Detail{ids:selected.members.iter().map(|i|rows[*i].id.clone()).collect(),entity:selected.entity,related,warnings})
}
#[tauri::command]pub async fn entity_list(app:tauri::AppHandle,kind:String,query:String)->Result<Vec<Entity>,String>{
 if !["album","artist"].contains(&kind.as_str()){return Err("목록 종류를 확인해 주세요.".into())}
 tauri::async_runtime::spawn_blocking(move||{let service=app.state::<Library>();let Some(root)=service.core.root()?else{return Ok(vec![])};let db=service.core.db.lock().map_err(err)?;let rows=sources(&db,&root)?;let query=query.trim().to_lowercase();Ok(groups(&rows,&kind).into_iter().map(|g|g.entity).filter(|e|query.is_empty()||e.name.to_lowercase().contains(&query)||e.artist.to_lowercase().contains(&query)).collect())}).await.map_err(err)?
}
#[tauri::command]pub async fn entity_detail(app:tauri::AppHandle,kind:String,key:String)->Result<Option<Detail>,String>{
 if !["album","artist"].contains(&kind.as_str()){return Err("목록 종류를 확인해 주세요.".into())}
 tauri::async_runtime::spawn_blocking(move||{let service=app.state::<Library>();let Some(root)=service.core.root()?else{return Ok(None)};let db=service.core.db.lock().map_err(err)?;Ok(detail(&sources(&db,&root)?,&kind,&key))}).await.map_err(err)?
}
#[cfg(test)]mod tests{use super::*;#[test]fn groups_individual_artists_and_distinct_album_artists(){
 let db=Connection::open_in_memory().unwrap();db.execute_batch(include_str!("schema.sql")).unwrap();for(id,artist,aa,missing)in[("a","A; B","A",0),("b","B","A",0),("c","Hidden","Hidden",1),("d","B","B",0)]{let json=serde_json::json!({"title":id,"artist":artist,"album":"Same","albumArtist":aa,"trackNumber":1,"year":2026,"durationMs":1000}).to_string();db.execute("INSERT INTO tracks(id,root,path,identity,size,modified,metadata,base,missing)VALUES(?1,'root',?1,'',0,0,?2,?2,?3)",params![id,json,missing]).unwrap();}
 let rows=sources(&db,"root").unwrap();let artists=groups(&rows,"artist");assert_eq!(artists.len(),2);assert_eq!(artists[0].entity.count,1);assert_eq!(artists[1].entity.count,3);let albums=groups(&rows,"album");assert_eq!(albums.len(),2);let d=detail(&rows,"album",&albums[0].entity.key).unwrap();assert_eq!(d.ids,vec!["a","b"]);assert!(d.warnings.contains(&"트랙 번호 중복".to_string()));assert_eq!(d.related.len(),0);let a=detail(&rows,"artist",&artists[0].entity.key).unwrap();assert_eq!(a.related.len(),1);assert_eq!(a.related[0].artist,"A");
}}
