//! 다중 편집은 커버와 허용된 다섯 항목만 명시적으로 적용한다. 파일별 안전 기록과 기존 복구 이력을 재사용한다.
use super::*;
const FIELDS:[&str;6]=["cover","artist","description","album","albumArtist","year"];
#[derive(Clone,Serialize,Deserialize)]#[serde(rename_all="camelCase")]pub struct Row{pub id:String,pub values:serde_json::Map<String,Value>,#[serde(default,skip_serializing_if="Option::is_none")]pub cover_preview:Option<String>}
// 대량 선택에서 같은 커버를 곡마다 IPC로 보내지 않는다. 비교는 지문, 미리보기는 첫 곡만 전송한다.
fn cover_signature(value:&Value)->Value{if let Some(text)=value.as_str(){json!(format!("sha256:{:x}",Sha256::digest(text.as_bytes())))}else{Value::Null}}
fn validate_cover(value:&Value)->Result<(),String>{
 if value.is_null(){return Ok(())}let text=value.as_str().ok_or("커버 이미지를 확인해 주세요.")?;
 let(_,encoded)=text.split_once(',').ok_or("커버 이미지를 확인해 주세요.")?;if encoded.len()>28_000_000{return Err("이미지는 20MB 이하만 지원합니다.".into())}
 let bytes=STANDARD.decode(encoded).map_err(err)?;Picture::from_reader(&mut std::io::Cursor::new(bytes)).map_err(err)?;Ok(())
}
#[derive(Serialize)]#[serde(rename_all="camelCase")]pub struct ResultSet{pub completed:Vec<String>,pub failed:Vec<(String,String)>}
#[derive(Clone,Serialize)]#[serde(rename_all="camelCase")]struct Progress{commit_id:String,done:usize,total:usize}
pub(super) fn prepare(service:&Library,ids:Vec<String>)->Result<Vec<Row>,String>{
 if ids.is_empty(){return Err("편집할 곡을 선택해 주세요.".into())}
 let mut seen=std::collections::HashSet::new();ids.into_iter().filter(|id|seen.insert(id.clone())).enumerate().map(|(index,id)|{
 let row=stored(service,&id)?;if !Path::new(&row.path).extension().is_some_and(|e|e.eq_ignore_ascii_case("mp3")){return Err("다중 ID3 편집은 MP3만 지원합니다.".into())}
 let image=value_from(&row,"cover")?;let cover_preview=if index==0{image.as_str().map(str::to_owned)}else{None};
 let values=FIELDS.into_iter().chain(["title","sourceUrl","trackNumber"]).map(|field|Ok((field.into(),if field=="cover"{cover_signature(&image)}else{value_from(&row,field)?}))).collect::<Result<_,String>>()?;Ok(Row{id,values,cover_preview})
 }).collect()
}
#[tauri::command]pub async fn editor_bulk_prepare(app:tauri::AppHandle,ids:Vec<String>)->Result<Vec<Row>,String>{tauri::async_runtime::spawn_blocking(move||prepare(&app.state::<Library>(),ids)).await.map_err(err)?}
pub(super) fn apply_all(service:&Library,rows:Vec<Row>,values:serde_json::Map<String,Value>,commit_id:String,progress:impl Fn(usize,usize))->Result<ResultSet,String>{
 if rows.is_empty()||values.is_empty()||values.keys().any(|f|!FIELDS.contains(&f.as_str())){return Err("다중 편집 항목을 확인해 주세요.".into())}
 if commit_id.is_empty(){return Err("편집 이력이 없습니다.".into())}
 if let Some(cover)=values.get("cover"){validate_cover(cover)?;}
 let mut ids=std::collections::HashSet::new();
 // 먼저 전체 대상을 검증한다. 그 뒤 외부 변경은 곡별 기존 안전 저장 검증이 다시 차단한다.
 for row in &rows{
 if !ids.insert(&row.id){return Err("중복된 편집 대상입니다.".into())}
 let current=stored(service,&row.id)?;
 if !Path::new(&current.path).extension().is_some_and(|e|e.eq_ignore_ascii_case("mp3"))||current.conflict.is_some(){return Err("편집 대상의 형식 또는 충돌을 확인해 주세요.".into())}
 for(field,value)in &values{
 let actual=value_from(&current,field)?;let actual=if field=="cover"{cover_signature(&actual)}else{actual};if row.values.get(field)!=Some(&actual){return Err("선택한 곡이 외부에서 변경되었습니다. 편집창을 다시 열어 주세요.".into())}
 if field=="cover"{continue;}
 if field=="year"{if !value.is_null()&&value.as_u64().is_none_or(|n|n==0||n>9999){return Err("연도는 1–9999 사이입니다.".into())}}
 else if !value.is_string()||value.as_str().is_some_and(|v|v.len()>100_000){return Err("메타데이터 입력값을 확인해 주세요.".into())}
 }
 }
 let total=rows.len();let mut result=ResultSet{completed:vec![],failed:vec![]};
 for(row_index,row)in rows.into_iter().enumerate(){
 let mut failure=None;
 for field in FIELDS {let Some(value)=values.get(field)else{continue};let expected=if field=="cover"{
 let actual=stored(service,&row.id).and_then(|current|value_from(&current,"cover"));
 match actual{Ok(value)=>{if row.values.get("cover")!=Some(&cover_signature(&value)){failure=Some("커버가 외부에서 변경되었습니다.".into());break;}value},Err(error)=>{failure=Some(error);break;}}
 }else{row.values.get(field).cloned().unwrap_or(Value::Null)};
 if let Err(error)=apply(service,Edit{id:row.id.clone(),field:field.into(),value:value.clone(),expected,commit_id:commit_id.clone()},"다중 편집 → FS"){let label=match field{"cover"=>"커버","artist"=>"아티스트","description"=>"설명","album"=>"앨범","albumArtist"=>"앨범 아티스트",_=>"연도"};failure=Some(format!("{}: {}",label,error));break;}}
 if let Some(error)=failure{result.failed.push((row.id,error));}else{result.completed.push(row.id);}progress(row_index+1,total);
 }
 Ok(result)
}
#[tauri::command]pub async fn editor_bulk_apply(app:tauri::AppHandle,rows:Vec<Row>,values:serde_json::Map<String,Value>,commit_id:String)->Result<ResultSet,String>{
 tauri::async_runtime::spawn_blocking(move||{use tauri::Emitter;let progress_id=commit_id.clone();apply_all(&app.state::<Library>(),rows,values,commit_id,|done,total|{let _=app.emit("hutch-bulk-progress",Progress{commit_id:progress_id.clone(),done,total});})}).await.map_err(err)?
}
