//! 검토 중에는 ID3 초안을 DB에 저장한다. 실제 음원 쓰기는 블록 편입 승인 후 한 번 수행한다.
use super::*;
const FIELDS: [&str; 10] = [
    "title",
    "artist",
    "sourceUrl",
    "description",
    "album",
    "albumArtist",
    "year",
    "trackNumber",
    "fileName",
    "cover",
];
fn first(db: &Connection) -> Result<String, String> {
    db.query_row(
        "SELECT id FROM download_blocks ORDER BY created,rowid LIMIT 1",
        [],
        |r| r.get(0),
    )
    .map_err(err)
}
fn row(
    service: &Library,
    id: &str,
) -> Result<(String, String, String, Value, Option<String>, String), String> {
    let db = service.core.db.lock().map_err(err)?;
    let(block,name,path,text,cover,state):(String,String,String,String,Option<String>,String)=db.query_row("SELECT block_id,file_name,path,metadata,cover,state FROM download_items WHERE id=?1 AND state!='removed'",[id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?))).map_err(err)?;
    if first(&db)? != block {
        return Err("현재 블록만 편집할 수 있습니다.".into());
    }
    Ok((
        block,
        name,
        path,
        serde_json::from_str(&text).map_err(err)?,
        cover,
        state,
    ))
}
pub(super) fn detail(service: &Library, id: &str) -> Result<Value, String> {
    let (_, name, path, meta, cover, _) = row(service, id)?;
    let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    let metadata: Metadata = serde_json::from_value(meta).map_err(err)?;
    Ok(
        json!({"track":Track{id:id.into(),path:path.clone(),file_name:name,metadata,conflict:false,read_error:None},"cover":cover,"size":size,"bitrate":if path.is_empty(){service.core.db.lock().map_err(err)?.query_row("SELECT CAST(value AS INTEGER) FROM settings WHERE key='download:bitrate'",[],|r|r.get::<_,u32>(0)).unwrap_or(256)}else{use lofty::file::AudioFile;lofty::probe::Probe::open(&path).ok().and_then(|p|p.read().ok()).and_then(|f|f.properties().audio_bitrate()).unwrap_or(256)},"tags":"","relations":"","related":[]}),
    )
}
fn value(service: &Library, id: &str, field: &str) -> Result<Value, String> {
    let (_, name, _, meta, cover, _) = row(service, id)?;
    Ok(match field {
        "fileName" => json!(
            Path::new(&name)
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
        ),
        "cover" => json!(cover),
        _ => meta
            .get(field)
            .cloned()
            .ok_or("지원하지 않는 항목입니다.")?,
    })
}
pub(super) fn save(service: &Library, mut edit: editor::Edit) -> Result<Value, String> {
    let _op = service.core.operation.lock().map_err(err)?;
    crate::updates::ensure_writable()?;
    if !FIELDS.contains(&edit.field.as_str()) {
        return Err("다운로드 검토에서는 ID3만 편집할 수 있습니다.".into());
    }
    let (_, name, _, mut meta, cover, state) = row(service, &edit.id)?;
    if ["moving", "imported"].contains(&state.as_str()) {
        return Err("이미 편입 중인 항목입니다.".into());
    }
    let before = value(service, &edit.id, &edit.field)?;
    if before != edit.expected {
        return Err("편집 중 값이 변경되었습니다. 다시 확인해 주세요.".into());
    }
    if edit.field == "artist" || edit.field == "albumArtist" {
        edit.value = json!(
            metadata::artists(edit.value.as_str().ok_or("문자를 입력해 주세요.")?).join("; ")
        );
    }
    if ["year", "trackNumber"].contains(&edit.field.as_str()) {
        if !edit.value.is_null() && edit.value.as_u64().is_none_or(|n| n == 0 || n > 9999) {
            return Err("1–9999 사이의 정수를 입력해 주세요.".into());
        }
    } else if edit.field == "cover" {
        if let Some(text) = edit.value.as_str() {
            use base64::Engine;
            let (_, data) = text.split_once(',').ok_or("이미지를 확인해 주세요.")?;
            if data.len() > 28_000_000 {
                return Err("이미지는 20MB 이하만 지원합니다.".into());
            }
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(data)
                .map_err(err)?;
            lofty::picture::Picture::from_reader(&mut std::io::Cursor::new(bytes)).map_err(err)?;
        }
    } else if !edit.value.is_string() || edit.value.as_str().is_some_and(|s| s.len() > 100_000) {
        return Err("입력값을 확인해 주세요.".into());
    }
    let mut db = service.core.db.lock().map_err(err)?;
    let mut edited: Vec<String> = serde_json::from_str(
        &db.query_row(
            "SELECT edited FROM download_items WHERE id=?1",
            [&edit.id],
            |r| r.get::<_, String>(0),
        )
        .map_err(err)?,
    )
    .map_err(err)?;
    if !edited.contains(&edit.field) {
        edited.push(edit.field.clone());
    }
    let mut name = name;
    let mut cover = cover;
    if edit.field == "fileName" {
        let raw = edit.value.as_str().unwrap().trim();
        if raw.is_empty() || sanitize(raw) != raw {
            return Err("사용할 수 없는 파일명입니다.".into());
        }
        name = format!("{raw}.mp3");
    } else if edit.field == "cover" {
        cover = edit.value.as_str().map(str::to_string);
    } else {
        meta[&edit.field] = edit.value.clone();
        if !edited.contains(&"fileName".into())
            && ["title", "artist"].contains(&edit.field.as_str())
        {
            name = format!("{}.mp3", file_name(&meta));
        }
    }
    let tx = db.transaction().map_err(err)?;
    tx.execute(
        "UPDATE download_items SET metadata=?1,cover=?2,file_name=?3,edited=?4 WHERE id=?5",
        params![
            meta.to_string(),
            cover,
            name,
            serde_json::to_string(&edited).map_err(err)?,
            edit.id
        ],
    )
    .map_err(err)?;
    tx.execute("INSERT INTO download_edits(id,item_id,session,field,before_json,after_json,created)VALUES(?1,?2,?3,?4,?5,?6,?7)",params![uuid::Uuid::new_v4().to_string(),edit.id,edit.commit_id,edit.field,before.to_string(),edit.value.to_string(),now()]).map_err(err)?;
    if !["sourceUrl", "fileName"].contains(&edit.field.as_str())
        && !edit.value.is_null()
        && edit.value.as_str().is_none_or(|v| !v.trim().is_empty())
    {
        tx.execute("INSERT INTO settings(key,value)VALUES(?1,?2) ON CONFLICT(key)DO UPDATE SET value=excluded.value",params![format!("recent:{}",edit.field),edit.value.to_string()]).map_err(err)?;
    }
    tx.commit().map_err(err)?;
    drop(db);
    detail(service, &edit.id)
}
#[tauri::command]
pub async fn download_editor_detail(app: tauri::AppHandle, id: String) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || detail(&app.state::<Library>(), &id))
        .await
        .map_err(err)?
}
#[tauri::command]
pub async fn download_editor_save(
    app: tauri::AppHandle,
    edit: editor::Edit,
) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let result = save(&app.state::<Library>(), edit);
        emit(&app);
        result
    })
    .await
    .map_err(err)?
}
#[tauri::command]
pub async fn download_editor_bulk_prepare(
    app: tauri::AppHandle,
    ids: Vec<String>,
) -> Result<Vec<Value>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let service = app.state::<Library>();
        ids.iter()
            .enumerate()
            .map(|(i, id)| {
                let (_, _, _, meta, cover, _) = row(&service, id)?;
                let mut values = meta;
                use sha2::{Digest, Sha256};
                values["cover"] = cover
                    .as_ref()
                    .map(|v| json!(format!("sha256:{:x}", Sha256::digest(v.as_bytes()))))
                    .unwrap_or(Value::Null);
                Ok(json!({"id":id,"values":values,"coverPreview":if i==0{cover}else{None}}))
            })
            .collect()
    })
    .await
    .map_err(err)?
}
#[derive(Deserialize)]
pub struct BulkRow {
    id: String,
    values: serde_json::Map<String, Value>,
}
#[tauri::command]
pub async fn download_editor_bulk_apply(
    app: tauri::AppHandle,
    rows: Vec<BulkRow>,
    values: serde_json::Map<String, Value>,
    commit_id: String,
) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let service = app.state::<Library>();
        let allowed = [
            "cover",
            "artist",
            "description",
            "album",
            "albumArtist",
            "year",
        ];
        if values.keys().any(|v| !allowed.contains(&v.as_str())) {
            return Err("일괄 편집 항목을 확인해 주세요.".into());
        }
        for r in &rows {
            for f in values.keys() {
                let actual = value(&service, &r.id, f)?;
                use sha2::{Digest, Sha256};
                let actual = if f == "cover" {
                    actual
                        .as_str()
                        .map(|v| json!(format!("sha256:{:x}", Sha256::digest(v.as_bytes()))))
                        .unwrap_or(Value::Null)
                } else {
                    actual
                };
                if r.values.get(f) != Some(&actual) {
                    return Err("선택한 곡이 변경되었습니다.".into());
                }
            }
        }
        let mut completed = vec![];
        let mut failed = vec![];
        for r in rows {
            let result = (|| -> Result<(), String> {
                for (f, v) in &values {
                    save(
                        &service,
                        editor::Edit {
                            id: r.id.clone(),
                            field: f.clone(),
                            value: v.clone(),
                            expected: value(&service, &r.id, f)?,
                            commit_id: commit_id.clone(),
                        },
                    )?;
                }
                Ok(())
            })();
            match result {
                Ok(()) => completed.push(r.id),
                Err(e) => failed.push((r.id, e)),
            }
        }
        emit(&app);
        Ok(json!({"completed":completed,"failed":failed}))
    })
    .await
    .map_err(err)?
}
#[tauri::command]
pub async fn download_editor_undo(
    app: tauri::AppHandle,
    id: String,
    commit_id: String,
    undone: Vec<String>,
) -> Result<Option<(Value, String)>, String> {
    tauri::async_runtime::spawn_blocking(move||{let service=app.state::<Library>();let candidate:Option<(String,String,String,String)>={let db=service.core.db.lock().map_err(err)?;db.query_row("SELECT id,field,before_json,after_json FROM download_edits WHERE item_id=?1 AND session=?2 AND id NOT IN(SELECT value FROM json_each(?3)) ORDER BY created DESC,rowid DESC LIMIT 1",params![id,commit_id,serde_json::to_string(&undone).map_err(err)?],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).optional().map_err(err)?};let Some((key,field,before,after))=candidate else{return Ok(None)};let result=save(&service,editor::Edit{id,field,value:serde_json::from_str(&before).map_err(err)?,expected:serde_json::from_str(&after).map_err(err)?,commit_id:uuid::Uuid::new_v4().to_string()})?;emit(&app);Ok(Some((result,key)))}).await.map_err(err)?
}
#[tauri::command]
pub async fn download_editor_suggestions(
    app: tauri::AppHandle,
    field: String,
    query: String,
) -> Result<Vec<(String, u64)>, String> {
    let library = editor::editor_suggestions(app.clone(), field.clone(), query.clone()).await?;
    tauri::async_runtime::spawn_blocking(move || {
        if !["artist", "albumArtist", "album"].contains(&field.as_str()) {
            return Ok(library);
        }
        let service = app.state::<Library>();
        let db = service.core.db.lock().map_err(err)?;
        let mut s = db
            .prepare(
                "SELECT metadata FROM download_items WHERE state NOT IN ('removed','imported')",
            )
            .map_err(err)?;
        let rows = s
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(err)?;
        let mut counts = HashMap::<String, u64>::new();
        for row in rows {
            let m: Value = serde_json::from_str(&row).map_err(err)?;
            let text = m[&field].as_str().unwrap_or_default();
            let names = if field == "album" {
                vec![text.to_string()]
            } else {
                metadata::artists(text)
            };
            for name in names {
                if !name.is_empty() && name.to_lowercase().starts_with(&query.to_lowercase()) {
                    *counts.entry(name).or_default() += 1;
                }
            }
        }
        let mut out = counts.into_iter().collect::<Vec<_>>();
        out.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        for item in library {
            if !out.iter().any(|v| v.0 == item.0) {
                out.push(item)
            }
        }
        out.truncate(50);
        Ok(out)
    })
    .await
    .map_err(err)?
}

/// 미리듣기 ID는 라이브러리 트랙과 구분한다. 첫 블록의 완성된 임시 파일만 재생한다.
pub(crate) fn preview(service: &Library, id: &str) -> Result<Track, String> {
    let (_, name, path, meta, _, state) = row(service, id)?;
    if !["ready", "moving"].contains(&state.as_str()) || !Path::new(&path).is_file() {
        return Err("다운로드 완료 후 재생할 수 있습니다.".into());
    }
    Ok(Track {
        id: format!("draft:{id}"),
        file_name: name,
        path,
        metadata: serde_json::from_value(meta).map_err(err)?,
        conflict: false,
        read_error: None,
    })
}
pub(crate) fn preview_cover(service: &Library, id: &str) -> Result<Option<String>, String> {
    let (_, _, _, _, cover, _) = row(service, id)?;
    Ok(cover)
}
