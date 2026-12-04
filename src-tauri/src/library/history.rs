//! 앱 전체의 변경 비교·검토 후 복구·충돌 해결과 최근 100개 커밋 보관을 관리한다.
use super::*;
pub mod actions;
use serde_json::Value;
fn err(e:impl std::fmt::Display)->String{e.to_string()}
#[derive(Serialize)]#[serde(rename_all="camelCase")]pub struct Commit{commit_id:String,created:u64,direction:String,tracks:u64,changes:u64,pending:u64}
#[derive(Serialize)]#[serde(rename_all="camelCase")]pub struct Change{id:String,track_id:String,file_name:String,before:Value,after:Value,state:String,error:String}
#[derive(Serialize)]#[serde(rename_all="camelCase")]pub struct Conflict{id:String,file_name:String,base:Value,db:Value,file:Value}
fn values(text:&str)->Result<Value,String>{let mut value:Value=serde_json::from_str(text).map_err(err)?;if let Some(cover)=value.get_mut("cover"){if !cover.is_null(){*cover=Value::String("커버 이미지".into());}}Ok(value)}
fn name(path:&str)->String{Path::new(path).file_name().unwrap_or_default().to_string_lossy().into()}
fn commits(db:&Connection)->Result<Vec<Commit>,String>{let mut stmt=db.prepare("SELECT commit_id,MAX(created),MAX(direction),COUNT(DISTINCT track_id),COUNT(*),SUM(CASE WHEN state='완료' THEN 0 ELSE 1 END) FROM changes GROUP BY commit_id ORDER BY MAX(created) DESC,MAX(rowid) DESC LIMIT 100").map_err(err)?;
 let result=stmt.query_map([],|r|Ok(Commit{commit_id:r.get(0)?,created:r.get(1)?,direction:r.get(2)?,tracks:r.get(3)?,changes:r.get(4)?,pending:r.get(5)?})).map_err(err)?.collect::<Result<Vec<_>,_>>().map_err(err);result}
fn changes(db:&Connection,id:&str)->Result<Vec<Change>,String>{let mut stmt=db.prepare("SELECT c.id,c.track_id,COALESCE(t.path,c.track_id),c.before_json,c.after_json,c.state,c.error FROM changes c LEFT JOIN tracks t ON t.id=c.track_id WHERE c.commit_id=?1 ORDER BY t.path,c.created,c.rowid").map_err(err)?;
 let rows=stmt.query_map([id],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,String>(3)?,r.get::<_,String>(4)?,r.get::<_,String>(5)?,r.get::<_,String>(6)?))).map_err(err)?;
 rows.map(|r|{let(id,track_id,path,b,a,state,error)=r.map_err(err)?;let before:Value=serde_json::from_str(&b).map_err(err)?;let after:Value=serde_json::from_str(&a).map_err(err)?;let fields=["title","artist","sourceUrl","description","album","albumArtist","year","trackNumber","cover","fileName","tags","relations"];let mut changed_before=serde_json::Map::new();let mut changed_after=serde_json::Map::new();for field in fields{if let Some(value)=after.get(field){if before.get(field)!=Some(value){changed_before.insert(field.into(),before.get(field).cloned().unwrap_or(Value::Null));changed_after.insert(field.into(),value.clone());}}}Ok(Change{id,track_id,file_name:name(&path),before:values(&Value::Object(changed_before).to_string())?,after:values(&Value::Object(changed_after).to_string())?,state,error})}).collect()}
#[tauri::command]pub async fn history_commits(app:tauri::AppHandle)->Result<Vec<Commit>,String>{tauri::async_runtime::spawn_blocking(move||{let service=app.state::<Library>();let db=service.core.db.lock().map_err(err)?;commits(&db)}).await.map_err(err)?}
#[tauri::command]pub async fn history_changes(app:tauri::AppHandle,commit_id:String)->Result<Vec<Change>,String>{tauri::async_runtime::spawn_blocking(move||{let service=app.state::<Library>();let db=service.core.db.lock().map_err(err)?;changes(&db,&commit_id)}).await.map_err(err)?}
#[tauri::command]pub async fn history_conflicts(app:tauri::AppHandle)->Result<Vec<Conflict>,String>{tauri::async_runtime::spawn_blocking(move||{let service=app.state::<Library>();let Some(root)=service.core.root()?else{return Ok(vec![])};let db=service.core.db.lock().map_err(err)?;
 let mut stmt=db.prepare("SELECT id,path,base,metadata,conflict FROM tracks WHERE root=?1 AND missing=0 AND conflict IS NOT NULL ORDER BY path").map_err(err)?;
 let rows=stmt.query_map([root],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,String>(3)?,r.get::<_,String>(4)?))).map_err(err)?;
 rows.map(|r|{let(id,path,base,db,file)=r.map_err(err)?;Ok(Conflict{id,file_name:name(&path),base:values(&base)?,db:values(&db)?,file:values(&file)?})}).collect()
 }).await.map_err(err)?}
#[cfg(test)]mod tests{use super::*;#[test]fn groups_commits_and_omits_image_payload(){let db=Connection::open_in_memory().unwrap();db.execute_batch(include_str!("schema.sql")).unwrap();
 for(id,track)in[("a","one"),("b","two")]{db.execute("INSERT INTO changes(id,commit_id,track_id,created,direction,before_json,after_json,state)VALUES(?1,'batch',?2,1,'다중 편집','{\"cover\":null}','{\"cover\":\"data:image/png;base64,large\"}','완료')",params![id,track]).unwrap();}
 let list=commits(&db).unwrap();assert_eq!(list.len(),1);assert_eq!(list[0].tracks,2);assert_eq!(list[0].changes,2);assert_eq!(list[0].pending,0);let rows=changes(&db,"batch").unwrap();assert_eq!(rows.len(),2);assert_eq!(rows[0].after["cover"],"커버 이미지");}}

/// 곡 수와 무관하게 마지막으로 갱신된 커밋 100개만 남긴다. 이미지도 이력 JSON과 함께 제거된다.
pub(super) fn prune(db:&Connection)->Result<(),String>{
 db.execute("DELETE FROM changes WHERE commit_id NOT IN (SELECT commit_id FROM changes GROUP BY commit_id ORDER BY MAX(created) DESC,MAX(rowid) DESC LIMIT 100)",[]).map_err(err)?;Ok(())
}
