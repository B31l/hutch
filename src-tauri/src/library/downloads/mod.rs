//! 다운로드는 주문 블록별 순서를 유지한다. 임시 파일은 라이브러리 밖에 보관하고 검증 후에만 편입한다.
use super::*;
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicUsize, Ordering};
pub mod editing;
mod process;
pub mod tools;
pub mod transfer;
mod worker;
pub struct Downloads {
    root: PathBuf,
    pub(super) active: AtomicUsize,
}
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn emit(app: &tauri::AppHandle) {
    use tauri::Emitter;
    let _ = app.emit("hutch-downloads-changed", ());
}
pub fn start(app: &tauri::AppHandle, root: PathBuf) -> Result<(), String> {
    std::fs::create_dir_all(&root).map_err(err)?;
    {
        let service = app.state::<Library>();
        let db = service.core.db.lock().map_err(err)?;
        db.execute_batch(include_str!("schema.sql")).map_err(err)?;
        recover(&db)?;
        db.execute("UPDATE download_items SET state='queued',progress=0 WHERE state IN ('downloading','converting')",[]).map_err(err)?;
    }
    app.asset_protocol_scope()
        .allow_directory(&root, true)
        .map_err(err)?;
    app.manage(Downloads {
        root,
        active: AtomicUsize::new(0),
    });
    let app = app.clone();
    std::thread::spawn(move || worker::run(app));
    Ok(())
}
fn folder(app: &tauri::AppHandle, block: &str, id: &str) -> Result<PathBuf, String> {
    staging_folder(&app.state::<Downloads>().root, block, id)
}
fn staging_folder(root: &Path, block: &str, id: &str) -> Result<PathBuf, String> {
    uuid::Uuid::parse_str(block).map_err(err)?;
    uuid::Uuid::parse_str(id).map_err(err)?;
    Ok(root.join(block).join(id))
}
pub(super) fn video_id(text: &str) -> Option<String> {
    let u = tauri::Url::parse(text).ok()?;
    if !["https", "http"].contains(&u.scheme())
        || !u.username().is_empty()
        || u.password().is_some()
        || u.port().is_some()
    {
        return None;
    }
    let host = u.host_str()?;
    if ![
        "youtu.be",
        "youtube.com",
        "www.youtube.com",
        "music.youtube.com",
        "m.youtube.com",
    ]
    .contains(&host)
    {
        return None;
    }
    let parts = u
        .path()
        .split('/')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>();
    let id = if host == "youtu.be" {
        parts.first().map(|s| s.to_string())
    } else {
        u.query_pairs()
            .find(|(k, _)| k == "v")
            .map(|(_, v)| v.into_owned())
            .or_else(|| {
                if parts
                    .first()
                    .is_some_and(|v| ["shorts", "embed", "live"].contains(v))
                {
                    parts.get(1).map(|s| s.to_string())
                } else {
                    None
                }
            })
    }?;
    if id.len() == 11
        && id
            .bytes()
            .all(|v| v.is_ascii_alphanumeric() || v == b'_' || v == b'-')
    {
        Some(id)
    } else {
        None
    }
}
fn playlist(text: &str) -> bool {
    tauri::Url::parse(text).ok().is_some_and(|u| {
        u.query_pairs().any(|(k, v)| {
            k == "list"
                && v.len() >= 2
                && v.len() <= 200
                && v.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        })
    })
}
fn file_name(metadata: &Value) -> String {
    let artist = metadata["artist"].as_str().unwrap_or_default();
    let title = metadata["title"]
        .as_str()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or("음악");
    sanitize(&if artist.is_empty() {
        title.into()
    } else {
        format!("{artist} - {title}")
    })
}
fn sanitize(text: &str) -> String {
    let s: String = text
        .chars()
        .map(|c| {
            if c < ' ' || "<>:\"/\\|?*".contains(c) {
                '_'
            } else {
                c
            }
        })
        .take(150)
        .collect();
    let s = s.trim().trim_end_matches(['.', ' ']);
    if s.is_empty() {
        "음악".into()
    } else {
        s.into()
    }
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Block {
    id: String,
    title: String,
    state: String,
    error: String,
    total: usize,
    downloaded: usize,
    failed: usize,
    remaining: usize,
    missing: usize,
    items: Vec<Item>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    id: String,
    position: usize,
    file_name: String,
    state: String,
    progress: f64,
    error: String,
    missing: usize,
    metadata: Value,
}
fn missing(metadata: &Value, cover: bool) -> usize {
    ["title", "artist", "sourceUrl", "album", "albumArtist"]
        .iter()
        .filter(|key| metadata[**key].as_str().is_none_or(|v| v.trim().is_empty()))
        .count()
        + ["year", "trackNumber"]
            .iter()
            .filter(|key| metadata[**key].as_u64().is_none_or(|v| v == 0))
            .count()
        + usize::from(!cover)
}
#[tauri::command]
pub async fn download_list(app: tauri::AppHandle) -> Result<Vec<Block>, String> {
    tauri::async_runtime::spawn_blocking(move || list(&app.state::<Library>()))
        .await
        .map_err(err)?
}
fn list(service: &Library) -> Result<Vec<Block>, String> {
    let db = service.core.db.lock().map_err(err)?;
    let mut stmt = db
        .prepare("SELECT id,title,state,error FROM download_blocks ORDER BY created,rowid")
        .map_err(err)?;
    let blocks = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
            ))
        })
        .map_err(err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(err)?;
    let mut out = Vec::new();
    for (id, title, state, error) in blocks {
        let mut stmt=db.prepare("SELECT id,position,file_name,state,progress,error,metadata,cover IS NOT NULL FROM download_items WHERE block_id=?1 AND state!='removed' ORDER BY position").map_err(err)?;
        let items = stmt
            .query_map([&id], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, usize>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, f64>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, String>(6)?,
                    r.get::<_, bool>(7)?,
                ))
            })
            .map_err(err)?
            .map(|row| {
                let (id, position, file_name, state, progress, error, text, cover) =
                    row.map_err(err)?;
                let metadata: Value = serde_json::from_str(&text).map_err(err)?;
                Ok(Item {
                    id,
                    position,
                    file_name,
                    state,
                    progress,
                    error,
                    missing: missing(&metadata, cover),
                    metadata,
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        out.push(Block {
            total: items.len(),
            downloaded: items
                .iter()
                .filter(|i| matches!(i.state.as_str(), "ready" | "moving" | "imported"))
                .count(),
            failed: items
                .iter()
                .filter(|i| ["failed", "unavailable"].contains(&i.state.as_str()))
                .count(),
            remaining: items.iter().filter(|i| i.state != "imported").count(),
            missing: items
                .iter()
                .filter(|i| i.state != "imported" && i.missing > 0)
                .count(),
            id,
            title,
            state,
            error,
            items,
        });
    }
    Ok(out)
}
#[tauri::command]
pub async fn download_add(
    app: tauri::AppHandle,
    url: String,
    mode: String,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let u = crate::browser::youtube_url(&url)?;
        if !["single", "playlist"].contains(&mode.as_str())
            || if mode == "single" {
                video_id(u.as_str()).is_none()
            } else {
                !playlist(u.as_str())
            }
        {
            return Err("영상 또는 재생목록 주소를 확인해 주세요.".into());
        }
        let id = uuid::Uuid::new_v4().to_string();
        let service = app.state::<Library>();
        let db = service.core.db.lock().map_err(err)?;
        let duplicate: bool = db
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM download_blocks WHERE url=?1)",
                [u.as_str()],
                |r| r.get(0),
            )
            .map_err(err)?;
        if duplicate {
            return Err("같은 링크가 이미 대기 중입니다.".into());
        }
        db.execute(
            "INSERT INTO download_blocks(id,created,url,title,state)VALUES(?1,?2,?3,?4,?5)",
            params![
                id,
                now(),
                u.as_str(),
                if mode == "playlist" {
                    "재생목록"
                } else {
                    "단일 곡"
                },
                if mode == "playlist" {
                    "queued-playlist"
                } else {
                    "queued"
                }
            ],
        )
        .map_err(err)?;
        drop(db);
        emit(&app);
        Ok(id)
    })
    .await
    .map_err(err)?
}
#[tauri::command]
pub async fn download_retry(app: tauri::AppHandle, id: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move||{let service=app.state::<Library>();let db=service.core.db.lock().map_err(err)?;db.execute("UPDATE download_items SET state='queued',error='',progress=0 WHERE id=?1 AND state IN ('failed','duplicate')",[&id]).map_err(err)?;db.execute("UPDATE download_blocks SET state=CASE WHEN state='failed-playlist' THEN 'queued-playlist' ELSE 'queued' END,error='' WHERE id=?1 AND state IN ('failed','failed-playlist')",[id]).map_err(err)?;drop(db);emit(&app);Ok(())}).await.map_err(err)?
}
#[tauri::command]
pub async fn download_remove(
    app: tauri::AppHandle,
    ids: Vec<String>,
    block_id: Option<String>,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move||{let service=app.state::<Library>();let _op=service.core.operation.lock().map_err(err)?;
    crate::updates::ensure_writable()?;let first:Option<String>=service.core.db.lock().map_err(err)?.query_row("SELECT id FROM download_blocks ORDER BY created,rowid LIMIT 1",[],|r|r.get(0)).optional().map_err(err)?;if first.is_none(){return Ok(())}let block=first.unwrap();if let Some(target)=block_id{if target!=block{return Err("현재 블록만 취소할 수 있습니다.".into())}let rows={let db=service.core.db.lock().map_err(err)?;let mut s=db.prepare("SELECT id FROM download_items WHERE block_id=?1 AND state NOT IN ('imported','removed')").map_err(err)?;s.query_map([&block],|r|r.get::<_,String>(0)).map_err(err)?.collect::<Result<Vec<_>,_>>().map_err(err)?};for id in rows{remove_item(&app,&id,&block)?;}forget_block(&*service.core.db.lock().map_err(err)?,&block)?;}else{for id in ids{remove_item(&app,&id,&block)?;}}emit(&app);Ok(())}).await.map_err(err)?
}
fn remove_item(app: &tauri::AppHandle, id: &str, block: &str) -> Result<(), String> {
    let service = app.state::<Library>();
    let row: Option<(String, String)> = service
        .core
        .db
        .lock()
        .map_err(err)?
        .query_row(
            "SELECT path,state FROM download_items WHERE id=?1 AND block_id=?2",
            params![id, block],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(err)?;
    let Some((path, state)) = row else {
        return Err("현재 블록의 항목이 아닙니다.".into());
    };
    if matches!(state.as_str(), "moving" | "imported") {
        return Err("편입한 항목은 로컬 파일에서 삭제해 주세요.".into());
    }
    if !path.is_empty() && Path::new(&path).is_file() {
        transfer::trash(Path::new(&path))?;
    }
    service
        .core
        .db
        .lock()
        .map_err(err)?
        .execute(
            "UPDATE download_items SET state='removed',path='',cover=NULL WHERE id=?1",
            [id],
        )
        .map_err(err)?;
    Ok(())
}

/// 중단된 목록 읽기를 재개한다. 편집한 메타데이터와 원래 순번은 바꾸지 않는다.
fn recover(db: &Connection) -> Result<(), String> {
    db.execute("UPDATE download_blocks SET state=CASE WHEN state='reading-playlist' THEN 'queued-playlist' ELSE 'queued' END WHERE state IN ('reading','reading-playlist')",[]).map_err(err)?;
    Ok(())
}
fn forget_block(db: &Connection, id: &str) -> Result<(), String> {
    db.execute("DELETE FROM download_edits WHERE item_id IN(SELECT id FROM download_items WHERE block_id=?1)",[id]).map_err(err)?;
    db.execute("DELETE FROM download_items WHERE block_id=?1", [id])
        .map_err(err)?;
    db.execute("DELETE FROM download_blocks WHERE id=?1", [id])
        .map_err(err)?;
    Ok(())
}

#[cfg(test)]
mod tests;
