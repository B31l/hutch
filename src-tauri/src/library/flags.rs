//! 좋아요·최근 재생은 음원 파일에 쓰지 않고 DB에만 보관한다.
use super::*;
use tauri::Emitter;
#[tauri::command]
pub async fn library_likes(app:tauri::AppHandle)->Result<Vec<String>,String>{
 tauri::async_runtime::spawn_blocking(move||{let service=app.state::<Library>();let db=service.core.db.lock().map_err(|e|e.to_string())?;let mut stmt=db.prepare("SELECT track_id FROM track_flags WHERE liked=1").map_err(|e|e.to_string())?;stmt.query_map([],|r|r.get(0)).map_err(|e|e.to_string())?.collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())}).await.map_err(|e|e.to_string())?
}
fn set(core:&Core,id:&str,liked:Option<bool>)->Result<(),String>{let db=core.db.lock().map_err(|e|e.to_string())?;
 let exists:bool=db.query_row("SELECT EXISTS(SELECT 1 FROM tracks WHERE id=?1 AND missing=0)",[id],|r|r.get(0)).map_err(|e|e.to_string())?;
 if !exists{return Err("파일을 찾을 수 없습니다.".into());}
 if let Some(value)=liked{db.execute("INSERT INTO track_flags(track_id,liked) VALUES(?1,?2) ON CONFLICT(track_id) DO UPDATE SET liked=excluded.liked",params![id,value]).map_err(|e|e.to_string())?;}else{db.execute("INSERT INTO track_flags(track_id,last_played) VALUES(?1,?2) ON CONFLICT(track_id) DO UPDATE SET last_played=excluded.last_played",params![id,now()]).map_err(|e|e.to_string())?;}
 Ok(())
}
#[tauri::command]
pub async fn library_set_liked(app:tauri::AppHandle,id:String,liked:bool)->Result<(),String>{let event_id=id.clone();let handle=app.clone();tauri::async_runtime::spawn_blocking(move||set(&handle.state::<Library>().core,&id,Some(liked))).await.map_err(|e|e.to_string())??;app.emit("hutch-flags-changed",serde_json::json!({"kind":"like","id":event_id,"liked":liked})).map_err(|e|e.to_string())}
#[tauri::command]
pub async fn library_record_play(app:tauri::AppHandle,id:String)->Result<(),String>{let event_id=id.clone();let handle=app.clone();tauri::async_runtime::spawn_blocking(move||set(&handle.state::<Library>().core,&id,None)).await.map_err(|e|e.to_string())??;app.emit("hutch-flags-changed",serde_json::json!({"kind":"play","id":event_id})).map_err(|e|e.to_string())}

#[cfg(test)]
mod tests{
 use super::*;
 #[test]
 fn flags_persist_without_changing_metadata(){
  let path=std::env::temp_dir().join(format!("hutch-flags-{}.db",uuid::Uuid::new_v4()));
  let core=Core::open(&path).unwrap();
  core.db.lock().unwrap().execute("INSERT INTO tracks(id,root,path,identity,size,modified,metadata,base) VALUES('a','qa','qa/a.mp3','a',1,1,'{}','{}')",[]).unwrap();
  set(&core,"a",Some(true)).unwrap();set(&core,"a",None).unwrap();assert!(set(&core,"missing",Some(true)).is_err());drop(core);
  let core=Core::open(&path).unwrap();let db=core.db.lock().unwrap();
  let (liked,played,metadata):(bool,Option<i64>,String)=db.query_row("SELECT f.liked,f.last_played,t.metadata FROM track_flags f JOIN tracks t ON t.id=f.track_id WHERE t.id='a'",[],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).unwrap();assert!(liked);assert!(played.is_some());assert_eq!(metadata,"{}");drop(db);set(&core,"a",Some(false)).unwrap();assert!(core.db.lock().unwrap().query_row("SELECT last_played IS NOT NULL FROM track_flags WHERE track_id='a'",[],|r|r.get::<_,bool>(0)).unwrap());drop(core);std::fs::remove_file(path).unwrap();
 }
 #[test]
 fn v2_upgrade_keeps_track_and_history_tables(){let path=std::env::temp_dir().join(format!("hutch-v2-{}.db",uuid::Uuid::new_v4()));let core=Core::open(&path).unwrap();core.db.lock().unwrap().execute_batch("PRAGMA user_version=2; INSERT INTO settings(key,value) VALUES('qa-preserve','yes'); DROP TABLE track_flags;").unwrap();drop(core);let upgraded=Core::open(&path).unwrap();let db=upgraded.db.lock().unwrap();assert_eq!(db.query_row("SELECT value FROM settings WHERE key='qa-preserve'",[],|r|r.get::<_,String>(0)).unwrap(),"yes");assert_eq!(db.query_row("PRAGMA user_version",[],|r|r.get::<_,i64>(0)).unwrap(),3);drop(db);drop(upgraded);std::fs::remove_file(path).unwrap();}
}
