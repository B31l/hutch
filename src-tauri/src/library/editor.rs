//! 편집 대상만 상세 조회하고 ID3를 임시 파일에 저장·검증한 뒤 교체한다.
//! 기록 전 이력을 남기므로 파일 교체와 DB 저장 사이에 중단돼도 변경을 추적할 수 있다.
use super::*;
pub mod bulk;
use base64::{Engine, engine::general_purpose::STANDARD};
use lofty::{
    config::WriteOptions,
    file::{AudioFile, TaggedFileExt},
    picture::{Picture, PictureType},
    tag::{ItemKey, Tag, TagType},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::io::{Read, Seek, SeekFrom};

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Detail {
    pub track: Track,
    pub cover: Option<String>,
    pub size: u64,
    pub bitrate: u32,
    pub tags: String,
    pub relations: String,
    pub related: Vec<(String, String)>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Edit {
    pub id: String,
    pub field: String,
    pub value: Value,
    pub expected: Value,
    pub commit_id: String,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    pub id: String,
    pub commit_id: String,
    pub created: u64,
    pub direction: String,
    pub before: Value,
    pub after: Value,
    pub state: String,
    pub error: String,
}

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}
pub(super) fn stored(service: &Library, id: &str) -> Result<Stored, String> {
    let root = service
        .core
        .root()?
        .ok_or("음악 폴더가 연결되지 않았습니다.")?;
    let db = service.core.db.lock().map_err(err)?;
    let (path,identity,size,modified,data,base,conflict,read_error):(String,String,u64,u64,String,String,Option<String>,Option<String>)=db.query_row("SELECT path,identity,size,modified,metadata,base,conflict,read_error FROM tracks WHERE id=?1 AND root=?2 AND missing=0",params![id,root],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?,r.get(6)?,r.get(7)?))).map_err(err)?;
    Ok(Stored {
        id: id.into(),
        path,
        identity,
        size,
        modified,
        metadata: serde_json::from_str(&data).map_err(err)?,
        base: serde_json::from_str(&base).map_err(err)?,
        conflict,
        missing: false,
        read_error,
    })
}
pub(super) fn cover(path: &Path) -> Result<Option<String>, String> {
    let file = lofty::probe::Probe::open(path)
        .map_err(err)?
        .guess_file_type()
        .map_err(err)?
        .read()
        .map_err(err)?;
    Ok(file
        .primary_tag()
        .or_else(|| file.first_tag())
        .and_then(|t| {
            t.pictures()
                .iter()
                .find(|p| p.pic_type() == PictureType::CoverFront)
                .or_else(|| t.pictures().first())
        })
        .map(|p| {
            format!(
                "data:{};base64,{}",
                p.mime_type()
                    .map(|v| v.to_string())
                    .unwrap_or("image/jpeg".into()),
                STANDARD.encode(p.data())
            )
        }))
}
fn detail(service: &Library, id: &str) -> Result<Detail, String> {
    let row = stored(service, id)?;
    let path = Path::new(&row.path);
    let audio = lofty::probe::Probe::open(path)
        .map_err(err)?
        .options(lofty::config::ParseOptions::new().read_cover_art(false))
        .read()
        .map_err(err)?;
    let (tags, relations): (String, String) = service
        .core
        .db
        .lock()
        .map_err(err)?
        .query_row(
            "SELECT tags,relations FROM user_metadata WHERE track_id=?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap_or_default();
    let ids: Vec<String> = serde_json::from_str(&relations).unwrap_or_default();
    let db = service.core.db.lock().map_err(err)?;
    let mut related = Vec::new();
    for linked in ids {
        if let Ok(title) = db.query_row(
            "SELECT json_extract(metadata,'$.title') FROM tracks WHERE id=?1",
            [&linked],
            |r| r.get::<_, String>(0),
        ) {
            related.push((linked, title));
        }
    }
    drop(db);
    Ok(Detail {
        related,
        size: std::fs::metadata(path).map_err(err)?.len(),
        bitrate: audio.properties().audio_bitrate().unwrap_or(0),
        cover: cover(path)?,
        tags,
        relations,
        track: Track {
            id: row.id,
            path: row.path.clone(),
            file_name: path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into(),
            metadata: row.metadata,
            conflict: row.conflict.is_some(),
            read_error: row.read_error,
        },
    })
}
pub(super) fn log(
    db: &Connection,
    commit: &str,
    id: &str,
    direction: &str,
    before: &Value,
    after: &Value,
    state: &str,
) -> Result<String, String> {
    let key = uuid::Uuid::new_v4().to_string();
    db.execute("INSERT INTO changes(id,commit_id,track_id,created,direction,before_json,after_json,state) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",params![key,commit,id,now(),direction,before.to_string(),after.to_string(),state]).map_err(err)?;
    super::history::prune(db)?;
    Ok(key)
}
pub(super) fn record_fs(
    db: &Connection,
    commit: &str,
    id: &str,
    before: &Metadata,
    after: &Metadata,
) -> Result<(), String> {
    if before != after {
        log(
            db,
            commit,
            id,
            "FS → DB",
            &serde_json::to_value(before).map_err(err)?,
            &serde_json::to_value(after).map_err(err)?,
            "완료",
        )?;
    }
    Ok(())
}
/// MP3 압축 데이터는 재인코딩하지 않는다. 선두 ID3v2·후미 ID3v1/APE 태그를 제외한 바이트를 검증한다.
pub(super) fn audio_hash(path: &Path) -> Result<Vec<u8>, String> {
    let mut f = std::fs::File::open(path).map_err(err)?;
    let length = f.metadata().map_err(err)?.len();
    let mut start = 0;
    let mut end = length;
    let mut head = [0u8; 10];
    if length >= 10 {
        f.read_exact(&mut head).map_err(err)?;
        if &head[..3] == b"ID3" {
            if head[6..10].iter().any(|v| v & 128 != 0) {
                return Err("잘못된 ID3 크기입니다.".into());
            }
            start = 10 + head[6..10].iter().fold(0u64, |n, v| (n << 7) | *v as u64);
            if head[5] & 0x10 != 0 {
                start += 10;
            }
        }
    }
    if end >= 128 {
        f.seek(SeekFrom::Start(end - 128)).map_err(err)?;
        let mut b = [0; 3];
        f.read_exact(&mut b).map_err(err)?;
        if &b == b"TAG" {
            end -= 128;
        }
    }
    if end >= 32 {
        f.seek(SeekFrom::Start(end - 32)).map_err(err)?;
        let mut b = [0; 32];
        f.read_exact(&mut b).map_err(err)?;
        if &b[..8] == b"APETAGEX" {
            end = end
                .checked_sub(u32::from_le_bytes(b[12..16].try_into().unwrap()) as u64)
                .ok_or("잘못된 APE 크기")?;
        }
    }
    if start >= end {
        return Err("MP3 오디오 데이터가 없습니다.".into());
    }
    f.seek(SeekFrom::Start(start)).map_err(err)?;
    let mut source = f.take(end - start);
    let mut hash = Sha256::new();
    let mut buf = [0; 65536];
    loop {
        let n = source.read(&mut buf).map_err(err)?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    Ok(hash.finalize().to_vec())
}
#[cfg(windows)]
pub(super) fn replace(source: &Path, target: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "Kernel32")]
    unsafe extern "system" {
        fn ReplaceFileW(
            replaced: *const u16,
            replacement: *const u16,
            backup: *const u16,
            flags: u32,
            exclude: *mut std::ffi::c_void,
            reserved: *mut std::ffi::c_void,
        ) -> i32;
    }
    let a: Vec<u16> = target.as_os_str().encode_wide().chain(Some(0)).collect();
    let b: Vec<u16> = source.as_os_str().encode_wide().chain(Some(0)).collect();
    if unsafe {
        ReplaceFileW(
            a.as_ptr(),
            b.as_ptr(),
            std::ptr::null(),
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    } == 0
    {
        return Err(format!(
            "파일 교체 실패: {}",
            std::io::Error::last_os_error()
        ));
    }
    Ok(())
}
#[cfg(not(windows))]
pub(super) fn replace(source: &Path, target: &Path) -> Result<(), String> {
    std::fs::rename(source, target).map_err(err)
}

fn tag_key(field: &str) -> Option<ItemKey> {
    Some(match field {
        "title" => ItemKey::TrackTitle,
        "artist" => ItemKey::TrackArtist,
        "album" => ItemKey::AlbumTitle,
        "albumArtist" => ItemKey::AlbumArtist,
        "year" => ItemKey::RecordingDate,
        "trackNumber" => ItemKey::TrackNumber,
        "description" => ItemKey::Comment,
        "sourceUrl" => ItemKey::AudioSourceUrl,
        _ => return None,
    })
}
pub(super) fn write_tag(path: &Path, field: &str, value: &Value) -> Result<(), String> {
    let mut audio = lofty::probe::Probe::open(path)
        .map_err(err)?
        .guess_file_type()
        .map_err(err)?
        .read()
        .map_err(err)?;
    if audio.primary_tag().is_none() {
        audio.insert_tag(Tag::new(TagType::Id3v2));
    }
    let tag = audio
        .primary_tag_mut()
        .ok_or("ID3 태그를 열 수 없습니다.")?;
    // Lofty 0.25의 빌린 태그 저장 경로는 URL Locator를 누락하므로, 표준 W 프레임으로 저장 가능한 텍스트 값으로 보존한다.
    let locators:Vec<_>=tag.items().filter_map(|item|item.value().locator().map(|url|(item.key().clone(),url.to_owned()))).collect();
    for(key,_)in &locators{tag.remove_key(key.clone());}
    for(key,url)in locators{tag.push(lofty::tag::TagItem::new(key,lofty::tag::ItemValue::Text(url)));}
    if field == "cover" {
        tag.remove_picture_type(PictureType::CoverFront);
        if let Some(text) = value.as_str().filter(|s| !s.is_empty()) {
            let (_, encoded) = text.split_once(',').ok_or("잘못된 이미지입니다.")?;
            if encoded.len() > 28_000_000 {
                return Err("이미지는 20MB 이하만 지원합니다.".into());
            }
            let bytes = STANDARD.decode(encoded).map_err(err)?;
            let mut cursor = std::io::Cursor::new(bytes);
            let mut picture = Picture::from_reader(&mut cursor).map_err(err)?;
            picture.set_pic_type(PictureType::CoverFront);
            tag.push_picture(picture);
        }
    } else {
        let key = tag_key(field).ok_or("지원하지 않는 항목입니다.")?;
        tag.remove_key(key.clone());
        let text = if value.is_null() {
            String::new()
        } else if let Some(v) = value.as_str() {
            v.into()
        } else {
            value.to_string()
        };
        if !text.is_empty() {
            if field == "sourceUrl" { tag.push(lofty::tag::TagItem::new(key,lofty::tag::ItemValue::Text(text))); } else if field == "artist" || field == "albumArtist" {
                for v in text.split(';').map(str::trim).filter(|v| !v.is_empty()) {
                    tag.push(lofty::tag::TagItem::new(
                        key.clone(),
                        lofty::tag::ItemValue::Text(v.into()),
                    ));
                }
            } else {
                tag.insert_text(key, text);
            }
        }
    }
    audio
        .save_to_path(path, WriteOptions::default())
        .map_err(err)
}
pub(super) fn value_from(row: &Stored, field: &str) -> Result<Value, String> {
    if field == "fileName" {
        return Ok(json!(
            Path::new(&row.path)
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
        ));
    }
    if field == "cover" {
        return Ok(json!(cover(Path::new(&row.path))?));
    }
    serde_json::to_value(&row.metadata)
        .map_err(err)?
        .get(field)
        .cloned()
        .ok_or("지원하지 않는 항목입니다.".into())
}
fn apply(service: &Library, edit: Edit, direction: &str) -> Result<Detail, String> {
 let _operation=service.core.operation.lock().map_err(err)?;
    crate::updates::ensure_writable()?;
 apply_locked(service,edit,direction)
}
pub(super) fn apply_locked(service: &Library, mut edit: Edit, direction: &str) -> Result<Detail, String> {
    if edit.field == "cover" {
        if let Some(text) = edit.value.as_str().filter(|s| !s.is_empty()) {
            let (_, encoded) = text.split_once(',').ok_or("잘못된 이미지입니다.")?;
            if encoded.len() > 28_000_000 {
                return Err("이미지는 20MB 이하만 지원합니다.".into());
            }
            let bytes = STANDARD.decode(encoded).map_err(err)?;
            let picture = Picture::from_reader(&mut std::io::Cursor::new(bytes)).map_err(err)?;
            edit.value = json!(format!(
                "data:{};base64,{}",
                picture
                    .mime_type()
                    .map(|m| m.to_string())
                    .unwrap_or("image/jpeg".into()),
                STANDARD.encode(picture.data())
            ));
        }
    }
    if matches!(edit.field.as_str(), "artist" | "albumArtist") {
        if let Some(text) = edit.value.as_str() {
            let mut parts = Vec::new();
            for value in text.split(';').map(str::trim).filter(|v| !v.is_empty()) {
                if !parts.contains(&value) {
                    parts.push(value)
                }
            }
            edit.value = json!(parts.join("; "));
        }
    }
    let row = stored(service, &edit.id)?;
    let logical = edit.field == "tags" || edit.field == "relations";
    if !logical
        && Path::new(&row.path)
            .extension()
            .is_none_or(|v| !v.eq_ignore_ascii_case("mp3"))
    {
        return Err("현재 파일 기록은 MP3만 지원합니다.".into());
    }
    if row.conflict.is_some() {
        return Err("외부 변경 충돌을 먼저 해결해 주세요.".into());
    }
    let old = if logical {
        let (tags, relations): (String, String) = service
            .core
            .db
            .lock()
            .map_err(err)?
            .query_row(
                "SELECT tags,relations FROM user_metadata WHERE track_id=?1",
                [&edit.id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap_or_default();
        json!(if edit.field == "tags" {
            tags
        } else {
            relations
        })
    } else {
        value_from(&row, &edit.field)?
    };
    if edit.value.as_str().is_some_and(|v| v.len() > 100_000) && edit.field != "cover" {
        return Err("입력값이 너무 깁니다.".into());
    }
    if old != edit.expected {
        return Err("편집 중 값이 변경되었습니다. 다시 확인해 주세요.".into());
    }
    if old == edit.value {
        return detail(service, &edit.id);
    }
    if matches!(edit.field.as_str(), "year" | "trackNumber")
        && !edit.value.is_null()
        && edit.value.as_u64().is_none_or(|v| v > 9999 || v == 0)
    {
        return Err("1–9999 사이의 정수를 입력해 주세요.".into());
    }
    let before = json!({&edit.field:old});
    let after = json!({&edit.field:edit.value});
    let key = log(
        &*service.core.db.lock().map_err(err)?,
        &edit.commit_id,
        &edit.id,
        direction,
        &before,
        &after,
        "기록 중",
    )?;
    let result = (|| -> Result<(), String> {
        if logical {
            if edit.field == "relations" {
                let ids: Vec<String> =
                    serde_json::from_str(edit.value.as_str().unwrap_or("[]")).map_err(err)?;
                if ids.len() > 500 {
                    return Err("연관곡은 500개 이하만 지원합니다.".into());
                }
                let db = service.core.db.lock().map_err(err)?;
                for id in ids {
                    if id == edit.id
                        || !db
                            .query_row(
                                "SELECT EXISTS(SELECT 1 FROM tracks WHERE id=?1)",
                                [id],
                                |r| r.get::<_, bool>(0),
                            )
                            .map_err(err)?
                    {
                        return Err("연관곡을 확인해 주세요.".into());
                    }
                }
            }
            let db = service.core.db.lock().map_err(err)?;
            db.execute(
                "INSERT OR IGNORE INTO user_metadata(track_id) VALUES(?1)",
                [&edit.id],
            )
            .map_err(err)?;
            let sql = if edit.field == "tags" {
                "UPDATE user_metadata SET tags=?1 WHERE track_id=?2"
            } else {
                "UPDATE user_metadata SET relations=?1 WHERE track_id=?2"
            };
            db.execute(
                sql,
                params![edit.value.as_str().unwrap_or_default(), edit.id],
            )
            .map_err(err)?;
            return Ok(());
        }
        let path = Path::new(&row.path);
        let original = std::fs::metadata(path).map_err(err)?;
        let original_stamp = stamp(&original);
        let original_id = identity::file_id(path)?;
        // 외부 도구가 감시기보다 먼저 수정했다면 원본에 쓰지 않는다.
        if original_stamp != row.modified
            || original.len() != row.size
            || original_id != row.identity
        {
            return Err("외부 파일 변경을 반영 중입니다. 잠시 후 다시 저장해 주세요.".into());
        }
        if edit.field == "fileName" {
            let name = edit.value.as_str().ok_or("파일명을 입력해 주세요.")?.trim();
            if name.is_empty()
                || name.chars().any(|v| v < ' ' || "<>:\"/\\|?*".contains(v))
                || name.ends_with(['.', ' '])
            {
                return Err("사용할 수 없는 파일명입니다.".into());
            }
            let target = path.with_file_name(format!(
                "{name}.{}",
                path.extension().unwrap().to_string_lossy()
            ));
            if target.exists() {
                return Err("같은 이름의 파일이 있습니다.".into());
            }
            std::fs::rename(path, &target).map_err(err)?;
            service
                .core
                .db
                .lock()
                .map_err(err)?
                .execute(
                    "UPDATE tracks SET path=?1 WHERE id=?2",
                    params![target.to_string_lossy(), edit.id],
                )
                .map_err(err)?;
        } else {
            let temp = path.with_file_name(format!(".hutch-write-{}.tmp", uuid::Uuid::new_v4()));
            let writing = (|| -> Result<(), String> {
                std::fs::copy(path, &temp).map_err(err)?;
                let hash = audio_hash(path)?;
                write_tag(&temp, &edit.field, &edit.value)?;
                if audio_hash(&temp)? != hash {
                    return Err("오디오 검증 실패: 원본을 유지합니다.".into());
                }
                let read = metadata::read(&temp)?;
                let actual = if edit.field == "cover" {
                    json!(cover(&temp)?)
                } else {
                    serde_json::to_value(&read)
                        .map_err(err)?
                        .get(&edit.field)
                        .cloned()
                        .unwrap_or(Value::Null)
                };
                if actual != edit.value && !(edit.field == "title" && edit.value == json!("")) {
                    return Err(format!(
                        "태그 검증 실패({}): {:?} / {:?}",
                        edit.field, actual, edit.value
                    ));
                }
                std::fs::OpenOptions::new()
                    .write(true)
                    .open(&temp)
                    .map_err(err)?
                    .sync_all()
                    .map_err(err)?;
                let current = std::fs::metadata(path).map_err(err)?;
                if stamp(&current) != original_stamp
                    || current.len() != original.len()
                    || identity::file_id(path)? != original_id
                {
                    return Err("저장 중 외부 파일이 변경되었습니다. 원본을 유지합니다.".into());
                }
                replace(&temp, path)?;
                let fs = metadata::read(path)?;
                let m = std::fs::metadata(path).map_err(err)?;
                // 이번 입력과 무관한 DB 변경은 파일 재조회로 덮어쓰지 않는다.
                let mut desired = serde_json::to_value(&row.metadata).map_err(err)?;
                if edit.field != "cover" {
                    desired[&edit.field] =
                        serde_json::to_value(&fs).map_err(err)?[&edit.field].clone();
                }
                let desired: Metadata = serde_json::from_value(desired).map_err(err)?;
                let (merged, conflict) = metadata::merge(&desired, &row.base, &fs);
                service.core.db.lock().map_err(err)?.execute("UPDATE tracks SET metadata=?1,base=?2,identity=?3,size=?4,modified=?5,conflict=?6,read_error=NULL WHERE id=?7",params![serde_json::to_string(&merged).map_err(err)?,serde_json::to_string(&fs).map_err(err)?,identity::file_id(path)?,m.len(),stamp(&m),if conflict {Some(serde_json::to_string(&fs).map_err(err)?)}else{None},edit.id]).map_err(err)?;
                Ok(())
            })();
            if temp.exists() {
                let _ = std::fs::remove_file(&temp);
            }
            writing?;
        }
        Ok(())
    })();
    {
        let db = service.core.db.lock().map_err(err)?;
        db.execute(
            "UPDATE changes SET state=?1,error=?2 WHERE id=?3",
            params![
                if result.is_ok() {
                    "완료"
                } else {
                    "확인 필요"
                },
                result.as_ref().err().cloned().unwrap_or_default(),
                key
            ],
        )
        .map_err(err)?;
        if result.is_ok() && edit.field != "sourceUrl" && edit.field != "fileName" && !edit.value.is_null() && !edit.value.as_str().is_some_and(|value| value.trim().is_empty()) {
            db.execute("INSERT INTO settings(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",params![format!("recent:{}",edit.field),edit.value.to_string()]).map_err(err)?;
        }
    }
    let _ = service.wake.try_send(());
    result?;
    let mut status = service.status()?;
    status.changed = 1;
    status.phase = "idle".into();
    (service.publish)(status);
    detail(service, &edit.id)
}
#[tauri::command]
pub async fn editor_detail(app: tauri::AppHandle, id: String) -> Result<Detail, String> {
    tauri::async_runtime::spawn_blocking(move || detail(&app.state::<Library>(), &id))
        .await
        .map_err(err)?
}
#[tauri::command]
pub async fn editor_save(app: tauri::AppHandle, edit: Edit) -> Result<Detail, String> {
    tauri::async_runtime::spawn_blocking(move || apply(&app.state::<Library>(), edit, "HUTCH → FS"))
        .await
        .map_err(err)?
}
#[tauri::command]
pub async fn editor_history(app: tauri::AppHandle, id: String) -> Result<Vec<Change>, String> {
    tauri::async_runtime::spawn_blocking(move||{
 let service=app.state::<Library>();let db=service.core.db.lock().map_err(err)?;let mut stmt=db.prepare("SELECT id,commit_id,created,direction,before_json,after_json,state,error FROM changes WHERE track_id=?1 ORDER BY created DESC LIMIT 100").map_err(err)?;
 let rows=stmt.query_map([id],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,u64>(2)?,r.get::<_,String>(3)?,r.get::<_,String>(4)?,r.get::<_,String>(5)?,r.get::<_,String>(6)?,r.get::<_,String>(7)?))).map_err(err)?;
 rows.map(|r|{let(id,commit_id,created,direction,b,a,state,error)=r.map_err(err)?;Ok(Change{id,commit_id,created,direction,before:serde_json::from_str(&b).map_err(err)?,after:serde_json::from_str(&a).map_err(err)?,state,error})}).collect()
 }).await.map_err(err)?
}
fn restore_change(
    service: &Library,
    id: String,
    change_id: String,
    field: String,
) -> Result<Detail, String> {
    let (before,after):(String,String)=service.core.db.lock().map_err(err)?.query_row("SELECT before_json,after_json FROM changes WHERE id=?1 AND track_id=?2 AND state IN ('완료','확인 필요')",params![change_id,id],|r|Ok((r.get(0)?,r.get(1)?))).map_err(err)?;
    let b: Value = serde_json::from_str(&before).map_err(err)?;
    let a: Value = serde_json::from_str(&after).map_err(err)?;
    apply(
        service,
        Edit {
            id,
            field: field.clone(),
            value: b.get(&field).cloned().ok_or("이전 값이 없습니다.")?,
            expected: a.get(&field).cloned().ok_or("변경 값이 없습니다.")?,
            commit_id: uuid::Uuid::new_v4().to_string(),
        },
        "복구 커밋",
    )
}
#[tauri::command]
pub async fn editor_restore(
    app: tauri::AppHandle,
    id: String,
    change_id: String,
    field: String,
) -> Result<Detail, String> {
    tauri::async_runtime::spawn_blocking(move || {
        restore_change(&app.state::<Library>(), id, change_id, field)
    })
    .await
    .map_err(err)?
}
/// 열린 편집 세션의 마지막 성공 변경만 되돌린다. 이미지 본문을 프런트 Undo 스택에 복제하지 않는다.
fn undo_session(service:&Library,id:String,commit_id:String,undone:Vec<String>)->Result<Option<(Detail,String)>,String>{
 use rusqlite::OptionalExtension;
 let candidate:Option<(String,String)>={let db=service.core.db.lock().map_err(err)?;db.query_row("SELECT c.id,j.key FROM changes c,json_each(c.after_json) j WHERE c.track_id=?1 AND c.commit_id=?2 AND c.state='완료' AND c.id NOT IN(SELECT value FROM json_each(?3)) ORDER BY c.created DESC,c.rowid DESC LIMIT 1",params![id,commit_id,serde_json::to_string(&undone).map_err(err)?],|row|Ok((row.get(0)?,row.get(1)?))).optional().map_err(err)?};
 let Some((change_id,field))=candidate else{return Ok(None)};
 let detail=restore_change(service,id,change_id.clone(),field)?;Ok(Some((detail,change_id)))
}
#[tauri::command]
pub async fn editor_undo(app:tauri::AppHandle,id:String,commit_id:String,undone:Vec<String>)->Result<Option<(Detail,String)>,String>{tauri::async_runtime::spawn_blocking(move||undo_session(&app.state::<Library>(),id,commit_id,undone)).await.map_err(err)?}

#[tauri::command]
pub async fn editor_suggestions(
    app: tauri::AppHandle,
    field: String,
    query: String,
) -> Result<Vec<(String, u64)>, String> {
    tauri::async_runtime::spawn_blocking(move||{
 if !["artist","album","albumArtist"].contains(&field.as_str())||query.trim().is_empty(){return Ok(vec![])}
 let service=app.state::<Library>();let db=service.core.db.lock().map_err(err)?;let root=service.core.root()?.unwrap_or_default();
 // 배열의 각 참여자를 추천한다. 기존 DB의 배열은 시작 시 보완한다.
 let path=match field.as_str(){"artist"=>"$.artists","albumArtist"=>"$.albumArtists",_=>"$.album"};
 let sql=if field=="album" {
 "SELECT json_extract(metadata,?1) AS value,COUNT(*) FROM tracks WHERE root=?2 AND missing=0 AND substr(lower(json_extract(metadata,?1)),1,length(?3))=lower(?3) GROUP BY value ORDER BY COUNT(*) DESC,value LIMIT 50"
 }else{
 "SELECT j.value,COUNT(DISTINCT t.id) FROM tracks t,json_each(t.metadata,?1) j WHERE t.root=?2 AND t.missing=0 AND substr(lower(j.value),1,length(?3))=lower(?3) GROUP BY j.value ORDER BY COUNT(DISTINCT t.id) DESC,j.value LIMIT 50"
 };
 let mut stmt=db.prepare(sql).map_err(err)?;
 stmt.query_map(params![path,root,query.trim()],|r|Ok((r.get(0)?,r.get(1)?))).map_err(err)?.collect::<Result<Vec<_>,_>>().map_err(err)
 }).await.map_err(err)?
}
#[tauri::command]
pub fn editor_recent(state: tauri::State<'_, Library>, field: String) -> Result<Value, String> {
    Ok(state
        .core
        .db
        .lock()
        .map_err(err)?
        .query_row(
            "SELECT value FROM settings WHERE key=?1",
            [format!("recent:{field}")],
            |r| r.get::<_, String>(0),
        )
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(Value::Null))
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    pub(crate) fn fixture() -> (PathBuf, Library, String) {
        let temp = std::env::temp_dir().join(format!("hutch-editor-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(temp.join("music")).unwrap();
        let path = temp.join("music/test.mp3");
        let mut command = std::process::Command::new("C:/Portable/ffmpeg/bin/ffmpeg.exe");
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000);
        }
        assert!(
            command
                .args([
                    "-hide_banner",
                    "-loglevel",
                    "error",
                    "-f",
                    "lavfi",
                    "-i",
                    "sine=frequency=440:duration=0.3",
                    "-c:a",
                    "libmp3lame",
                    "-b:a",
                    "192k"
                ])
                .arg(&path)
                .status()
                .unwrap()
                .success()
        );
        let core = Arc::new(Core::open(&temp.join("test.db")).unwrap());
        let root = path.parent().unwrap().to_string_lossy().to_string();
        core.db
            .lock()
            .unwrap()
            .execute(
                "INSERT INTO settings(key,value) VALUES('music_root',?1)",
                [&root],
            )
            .unwrap();
        core.status.lock().unwrap().root = Some(root.clone());
        let m = std::fs::metadata(&path).unwrap();
        let json = serde_json::to_string(&metadata::read(&path).unwrap()).unwrap();
        let id = uuid::Uuid::new_v4().to_string();
        core.db.lock().unwrap().execute("INSERT INTO tracks(id,root,path,identity,size,modified,metadata,base) VALUES(?1,?2,?3,?4,?5,?6,?7,?7)",params![id,root,path.to_string_lossy(),identity::file_id(&path).unwrap(),m.len(),stamp(&m),json]).unwrap();
        let (wake, _rx) = mpsc::sync_channel(1);
        let service = Library {
            core,
            wake,
            watcher: Arc::new(Mutex::new(None)),
            stopped: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            publish: Arc::new(|_| {}),
        };
        (temp, service, id)
    }
    fn edit(service: &Library, id: &str, field: &str, v: Value) -> Detail {
        let row = stored(service, id).unwrap();
        apply(
            service,
            Edit {
                id: id.into(),
                field: field.into(),
                expected: value_from(&row, field).unwrap(),
                value: v,
                commit_id: "test-session".into(),
            },
            "HUTCH → FS",
        )
        .unwrap()
    }
    fn cleanup(temp: PathBuf, service: Library) {
        drop(service);
        assert!(
            temp.starts_with(std::env::temp_dir())
                && temp
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("hutch-editor-")
        );
        std::fs::remove_dir_all(temp).unwrap();
    }
    #[test]
    fn bulk_edit_validates_all_targets_and_keeps_one_commit(){
        let(temp,service,id)=fixture();let first=temp.join("music/test.mp3");let second=temp.join("music/second.mp3");std::fs::copy(&first,&second).unwrap();
        let original=std::fs::read(&first).unwrap();let hash=audio_hash(&first).unwrap();let m=std::fs::metadata(&second).unwrap();let second_id="bulk-second".to_string();
        let json=serde_json::to_string(&metadata::read(&second).unwrap()).unwrap();
        service.core.db.lock().unwrap().execute("INSERT INTO tracks(id,root,path,identity,size,modified,metadata,base)VALUES(?1,?2,?3,?4,?5,?6,?7,?7)",params![second_id,service.core.root().unwrap().unwrap(),second.to_string_lossy(),identity::file_id(&second).unwrap(),m.len(),stamp(&m),json]).unwrap();
        let ids=vec![id.clone(),second_id.clone()];let mut rows=bulk::prepare(&service,ids.clone()).unwrap();
        rows[1].values.insert("artist".into(),json!("stale"));
        let values=json!({"artist":"A; B","album":"Shared","year":2026}).as_object().unwrap().clone();
        assert!(bulk::apply_all(&service,rows,values.clone(),"batch".into(),|_,_|{}).is_err());assert_eq!(std::fs::read(&first).unwrap(),original);
        let rows=bulk::prepare(&service,ids.clone()).unwrap();
        assert!(bulk::apply_all(&service,rows.clone(),json!({"title":"blocked"}).as_object().unwrap().clone(),"batch".into(),|_,_|{}).is_err());
        assert!(bulk::apply_all(&service,rows.clone(),json!({"year":0}).as_object().unwrap().clone(),"batch".into(),|_,_|{}).is_err());
        let progress=std::cell::RefCell::new(vec![]);let result=bulk::apply_all(&service,rows,values,"batch".into(),|done,total|progress.borrow_mut().push((done,total))).unwrap();
        assert_eq!(result.completed,ids);assert!(result.failed.is_empty());assert_eq!(*progress.borrow(),vec![(1,2),(2,2)]);
        for path in [&first,&second]{let fs=metadata::read(path).unwrap();assert_eq!(fs.artist,"A; B");assert_eq!(fs.album,"Shared");assert_eq!(fs.year,Some(2026));assert_eq!(audio_hash(path).unwrap(),hash);}
        let count:i64=service.core.db.lock().unwrap().query_row("SELECT COUNT(*) FROM changes WHERE commit_id='batch' AND state='완료'",[],|r|r.get(0)).unwrap();assert_eq!(count,6);
        let png="data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+jRZkAAAAASUVORK5CYII=";
        let rows=bulk::prepare(&service,ids.clone()).unwrap();
        let result=bulk::apply_all(&service,rows,json!({"cover":png}).as_object().unwrap().clone(),"cover-batch".into(),|_,_|{}).unwrap();assert_eq!(result.completed,ids);assert!(result.failed.is_empty());
        assert_eq!(cover(&first).unwrap(),Some(png.into()));assert_eq!(cover(&second).unwrap(),Some(png.into()));
        let rows=bulk::prepare(&service,ids.clone()).unwrap();assert_eq!(rows[0].cover_preview,Some(png.into()));assert!(rows[1].cover_preview.is_none());assert!(rows[0].values["cover"].as_str().unwrap().starts_with("sha256:"));
        let before=std::fs::read(&first).unwrap();assert!(bulk::apply_all(&service,rows.clone(),json!({"cover":"invalid"}).as_object().unwrap().clone(),"invalid-cover".into(),|_,_|{}).is_err());assert_eq!(before,std::fs::read(&first).unwrap());
        edit(&service,&second_id,"cover",Value::Null);
        assert!(bulk::apply_all(&service,rows,json!({"cover":Value::Null}).as_object().unwrap().clone(),"stale-cover".into(),|_,_|{}).is_err());assert_eq!(cover(&first).unwrap(),Some(png.into()));
        let rows=bulk::prepare(&service,ids.clone()).unwrap();let result=bulk::apply_all(&service,rows,json!({"cover":Value::Null}).as_object().unwrap().clone(),"remove-cover".into(),|_,_|{}).unwrap();assert!(result.failed.is_empty());
        assert!(cover(&first).unwrap().is_none());assert!(cover(&second).unwrap().is_none());assert_eq!(audio_hash(&first).unwrap(),hash);assert_eq!(audio_hash(&second).unwrap(),hash);
        #[cfg(windows)]{
         use std::os::windows::fs::OpenOptionsExt;
         let rows=bulk::prepare(&service,ids).unwrap();let locked=std::fs::OpenOptions::new().read(true).share_mode(0).open(&second).unwrap();
         let result=bulk::apply_all(&service,rows,json!({"description":"partial check"}).as_object().unwrap().clone(),"partial-batch".into(),|_,_|{}).unwrap();
         assert_eq!(result.completed,vec![id.clone()]);assert_eq!(result.failed.len(),1);assert_eq!(result.failed[0].0,second_id);drop(locked);
         assert_eq!(metadata::read(&first).unwrap().description,"partial check");assert_eq!(audio_hash(&first).unwrap(),hash);assert_eq!(audio_hash(&second).unwrap(),hash);
        }
        cleanup(temp,service);
    }
    #[test]
    fn multi_artist_arrays_roundtrip_and_windows_properties() {
        let(temp,service,id)=fixture();let path=temp.join("music/test.mp3");
        let original_hash=audio_hash(&path).unwrap();
        let result=edit(&service,&id,"artist",json!("김창섭; 米津玄師; AC/DC; 김창섭"));
        assert_eq!(result.track.metadata.artist,"김창섭; 米津玄師; AC/DC");
        edit(&service,&id,"albumArtist",json!("Album A; Album B"));
        let audio=lofty::read_from_path(&path).unwrap();
        assert_eq!(audio.primary_tag().unwrap().get_strings(ItemKey::TrackArtist).collect::<Vec<_>>(),vec!["김창섭","米津玄師","AC/DC"]);
        let db=service.core.db.lock().unwrap();
        let json:String=db.query_row("SELECT metadata FROM tracks WHERE id=?1",[&id],|r|r.get(0)).unwrap();
        let json:Value=serde_json::from_str(&json).unwrap();
        assert_eq!(json["artists"],json!(["김창섭","米津玄師","AC/DC"]));
        assert_eq!(json["albumArtists"],json!(["Album A","Album B"]));drop(db);
        #[cfg(windows)] {
            use std::os::windows::process::CommandExt;
            let output=std::process::Command::new("powershell").creation_flags(0x08000000)
             .env("HUTCH_QA_MP3",&path).args(["-NoProfile","-NonInteractive","-Command", "$ErrorActionPreference='Stop'; [Console]::OutputEncoding=[Text.UTF8Encoding]::new($false); $shell=New-Object -ComObject Shell.Application; $item=$shell.Namespace([IO.Path]::GetDirectoryName($env:HUTCH_QA_MP3)).ParseName([IO.Path]::GetFileName($env:HUTCH_QA_MP3)); ConvertTo-Json -Compress -InputObject @($item.ExtendedProperty('System.Music.Artist'))"])
             .output().unwrap();
            assert!(output.status.success(),"{}",String::from_utf8_lossy(&output.stderr));
            let artists:Value=serde_json::from_slice(&output.stdout).unwrap();
            assert_eq!(artists,json!(["김창섭","米津玄師","AC/DC"]),"Windows 파일 속성의 아티스트 배열");
        }
        assert_eq!(original_hash,audio_hash(&path).unwrap());
        cleanup(temp,service);
    }
    #[test]
    fn existing_database_adds_artist_arrays_without_touching_files(){
        let(temp,service,id)=fixture();let path=temp.join("music/test.mp3");let hash=audio_hash(&path).unwrap();
        let mut legacy=serde_json::to_value(stored(&service,&id).unwrap().metadata).unwrap();
        legacy.as_object_mut().unwrap().remove("artists");legacy.as_object_mut().unwrap().remove("albumArtists");legacy["artist"]=json!("A; B");
        service.core.db.lock().unwrap().execute("UPDATE tracks SET metadata=?1,base=?1 WHERE id=?2",params![legacy.to_string(),id]).unwrap();
        let reopened=Core::open(&temp.join("test.db")).unwrap();
        let artists:String=reopened.db.lock().unwrap().query_row("SELECT json_extract(metadata,'$.artists') FROM tracks WHERE id=?1",[id],|r|r.get(0)).unwrap();
        assert_eq!(serde_json::from_str::<Value>(&artists).unwrap(),json!(["A","B"]));
        assert_eq!(hash,audio_hash(&path).unwrap());drop(reopened);cleanup(temp,service);
    }
    #[test]
    fn writes_standard_id3_preserves_audio_and_logs_restore() {
        let (temp, service, id) = fixture();
        let path = temp.join("music/test.mp3");
        let hash = audio_hash(&path).unwrap();
        edit(&service, &id, "artist", json!("Artist A; Artist B"));
        edit(&service, &id, "description", json!("표준 설명"));
        let result = edit(&service, &id, "year", json!(2026));
        assert_eq!(result.track.metadata.year, Some(2026));
        assert_eq!(metadata::read(&path).unwrap().artist, "Artist A; Artist B");
        let f = lofty::read_from_path(&path).unwrap();
        assert_eq!(
            f.primary_tag().unwrap().get_string(ItemKey::Comment),
            Some("표준 설명")
        );
        assert_eq!(hash, audio_hash(&path).unwrap());
        let previous = metadata::read(&path).unwrap();
        let r = apply(
            &service,
            Edit {
                id: id.clone(),
                field: "description".into(),
                expected: json!(previous.description),
                value: json!(""),
                commit_id: "restore-session".into(),
            },
            "복구 커밋",
        )
        .unwrap();
        assert_eq!(r.track.metadata.description, "");
        let count: i64 = service
            .core
            .db
            .lock()
            .unwrap()
            .query_row(
                "SELECT COUNT(*) FROM changes WHERE state='완료'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 4);
        assert_eq!(hash, audio_hash(&path).unwrap());
        cleanup(temp, service);
    }
    #[test]
    fn rejects_external_changes_and_filename_collisions_without_touching_original() {
        let (temp, service, id) = fixture();
        let path = temp.join("music/test.mp3");
        std::fs::copy(&path, temp.join("music/taken.mp3")).unwrap();
        let before = std::fs::read(&path).unwrap();
        assert!(
            apply(
                &service,
                Edit {
                    id: id.clone(),
                    field: "fileName".into(),
                    expected: json!("test"),
                    value: json!("taken"),
                    commit_id: "test".into()
                },
                "HUTCH → FS"
            )
            .is_err()
        );
        assert_eq!(before, std::fs::read(&path).unwrap());
        write_tag(&path, "title", &json!("External edit")).unwrap();
        let external = std::fs::read(&path).unwrap();
        assert!(
            apply(
                &service,
                Edit {
                    id: id.clone(),
                    field: "title".into(),
                    expected: json!("test"),
                    value: json!("Overwrite"),
                    commit_id: "test".into()
                },
                "HUTCH → FS"
            )
            .is_err()
        );
        assert_eq!(external, std::fs::read(&path).unwrap());
        assert!(!std::fs::read_dir(temp.join("music")).unwrap().any(|e| {
            e.unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with(".hutch-write-")
        }));
        cleanup(temp, service);
    }
    #[test]
    fn cover_roundtrip_rename_and_logical_data_keep_track_identity() {
        let (temp, service, id) = fixture();
        let path = temp.join("music/test.mp3");
        let hash = audio_hash(&path).unwrap();
        let png = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+jRZkAAAAASUVORK5CYII=";
        assert!(edit(&service, &id, "cover", json!(png)).cover.is_some());
        assert!(edit(&service, &id, "cover", Value::Null).cover.is_none());
        let renamed = edit(&service, &id, "fileName", json!("renamed"));
        assert_eq!(renamed.track.id, id);
        assert!(temp.join("music/renamed.mp3").exists());
        assert_eq!(hash, audio_hash(&temp.join("music/renamed.mp3")).unwrap());
        let d = apply(
            &service,
            Edit {
                id: id.clone(),
                field: "tags".into(),
                expected: json!(""),
                value: json!("수집;게임"),
                commit_id: "logical".into(),
            },
            "사용자 정의",
        )
        .unwrap();
        assert_eq!(d.tags, "수집;게임");
        cleanup(temp, service);
    }

    #[test]
    #[ignore = "대량 파일 성능 검사는 별도로 실행"]
    fn benchmark_1800_tracks_and_unchanged_reconcile() {
        let (temp, service, id) = fixture();
        let source = temp.join("music/test.mp3");
        let root = source.parent().unwrap().to_string_lossy().to_string();
        {
            let mut db = service.core.db.lock().unwrap();
            let tx = db.transaction().unwrap();
            for i in 1..1800 {
                let path = source.with_file_name(format!("track-{i}.mp3"));
                std::fs::hard_link(&source, &path)
                    .or_else(|_| std::fs::copy(&source, &path).map(|_| ()))
                    .unwrap();
                let m = std::fs::metadata(&path).unwrap();
                let data = serde_json::to_string(&metadata::read(&path).unwrap()).unwrap();
                tx.execute("INSERT INTO tracks(id,root,path,identity,size,modified,metadata,base) VALUES(?1,?2,?3,?4,?5,?6,?7,?7)",params![format!("perf-{i}"),root,path.to_string_lossy(),identity::file_id(&path).unwrap(),m.len(),stamp(&m),data]).unwrap();
            }
            tx.commit().unwrap();
        }
        // 링크/복사 직후의 타임스탬프가 안정된 뒤 최초 정합을 끝내고 무변경 검사를 잰다.
        std::thread::sleep(Duration::from_millis(700));
        service.core.reconcile().unwrap();
        let start = std::time::Instant::now();
        let status = service.core.reconcile().unwrap();
        let scan = start.elapsed().as_millis();
        assert_eq!(status.changed, 0);
        assert_eq!(status.total, 1800);
        let start = std::time::Instant::now();
        for _ in 0..50 {
            detail(&service, &id).unwrap();
        }
        let details = start.elapsed().as_micros() / 50;
        println!(
            "HUTCH_PERF tracks=1800 unchanged_scan_ms={scan} selected_detail_average_us={details}"
        );
        cleanup(temp, service);
    }

    #[test]
    fn undo_session_restores_in_reverse_order_and_rejects_external_edits(){
        let(temp,service,id)=fixture();
        let original=stored(&service,&id).unwrap().metadata.artist;
        edit(&service,&id,"artist",json!("First"));edit(&service,&id,"artist",json!("Second"));
        let(first,key)=undo_session(&service,id.clone(),"test-session".into(),vec![]).unwrap().unwrap();assert_eq!(first.track.metadata.artist,"First");
        let(second,key2)=undo_session(&service,id.clone(),"test-session".into(),vec![key.clone()]).unwrap().unwrap();assert_eq!(second.track.metadata.artist,original);
        assert!(undo_session(&service,id.clone(),"test-session".into(),vec![key,key2]).unwrap().is_none());
        edit(&service,&id,"artist",json!("Own"));
        let mut current=stored(&service,&id).unwrap().metadata;current.artist="External".into();service.core.db.lock().unwrap().execute("UPDATE tracks SET metadata=?1 WHERE id=?2",params![serde_json::to_string(&current).unwrap(),id]).unwrap();
        assert!(undo_session(&service,id.clone(),"test-session".into(),vec![]).is_err());assert_eq!(stored(&service,&id).unwrap().metadata.artist,"External");cleanup(temp,service);
    }

    #[test]
    fn clearing_metadata_keeps_last_nonempty_recent_value() {
        let (temp,service,id)=fixture();
        edit(&service,&id,"artist",json!("Reusable artist"));
        edit(&service,&id,"artist",json!(""));
        let recent:String=service.core.db.lock().unwrap().query_row("SELECT value FROM settings WHERE key='recent:artist'",[],|r|r.get(0)).unwrap();
        assert_eq!(serde_json::from_str::<Value>(&recent).unwrap(),json!("Reusable artist"));
        cleanup(temp,service);
    }

    #[test]
    fn preserves_unrelated_db_edits_and_rejects_stale_restore() {
        let (temp, service, id) = fixture();
        let mut metadata = stored(&service, &id).unwrap().metadata;
        metadata.album = "DB에만 있던 변경".into();
        service
            .core
            .db
            .lock()
            .unwrap()
            .execute(
                "UPDATE tracks SET metadata=?1 WHERE id=?2",
                params![serde_json::to_string(&metadata).unwrap(), id],
            )
            .unwrap();
        let saved = edit(&service, &id, "description", json!("First"));
        assert_eq!(saved.track.metadata.album, "DB에만 있던 변경");
        let key: String = service
            .core
            .db
            .lock()
            .unwrap()
            .query_row(
                "SELECT id FROM changes WHERE track_id=?1 AND state='완료'",
                [&id],
                |r| r.get(0),
            )
            .unwrap();
        let restored =
            restore_change(&service, id.clone(), key.clone(), "description".into()).unwrap();
        assert_eq!(restored.track.metadata.description, "");
        assert_eq!(restored.track.metadata.album, "DB에만 있던 변경");
        assert!(restore_change(&service, id.clone(), key, "description".into()).is_err());
        let count: i64 = service
            .core
            .db
            .lock()
            .unwrap()
            .query_row(
                "SELECT COUNT(*) FROM changes WHERE direction='복구 커밋'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 1);
        cleanup(temp, service);
    }
}

/// 외부 실행 대상은 프런트 경로 대신 DB의 현재 트랙에서 가져온다.
#[tauri::command]
pub fn editor_reveal(app: tauri::AppHandle, id: String) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let row = stored(&app.state::<Library>(), &id)?;
    app.opener().reveal_item_in_dir(row.path).map_err(err)
}
#[tauri::command]
pub fn editor_open_source(app: tauri::AppHandle, id: String) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let row = stored(&app.state::<Library>(), &id)?;
    let url = tauri::Url::parse(&row.metadata.source_url).map_err(err)?;
    if url.scheme() != "https"
        || !matches!(
            url.host_str(),
            Some("youtube.com" | "www.youtube.com" | "music.youtube.com" | "youtu.be")
        )
    {
        return Err("YouTube 링크가 없습니다.".into());
    }
    app.opener()
        .open_url(url.as_str(), None::<&str>)
        .map_err(err)
}

/// 재생할 때 선택 ID만 현재 DB 경로로 조회한다.
#[tauri::command]
pub async fn player_track(app: tauri::AppHandle, id: String) -> Result<Track, String> {
    tauri::async_runtime::spawn_blocking(move || {
        if let Some(item)=id.strip_prefix("draft:"){return super::downloads::editing::preview(&app.state::<Library>(),item)}
        let row = stored(&app.state::<Library>(), &id)?;
        Ok(Track {
            id: row.id,
            file_name: Path::new(&row.path)
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into(),
            path: row.path,
            metadata: row.metadata,
            conflict: row.conflict.is_some(),
            read_error: row.read_error,
        })
    })
    .await
    .map_err(err)?
}
#[tauri::command]
pub async fn player_cover(app: tauri::AppHandle, id: String) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        if let Some(item)=id.strip_prefix("draft:"){return super::downloads::editing::preview_cover(&app.state::<Library>(),item)}
        let row = stored(&app.state::<Library>(), &id)?;
        cover(Path::new(&row.path))
    })
    .await
    .map_err(err)?
}
/// 큐는 ID만 받고 곡 정보는 재생 시 한 곡씩 읽는다.
#[tauri::command]
pub async fn player_queue(app: tauri::AppHandle, query: String, kind: Option<String>, sort: Option<String>) -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(move||{
 let service=app.state::<Library>();let root=service.core.root()?.ok_or("음악 폴더가 연결되지 않았습니다.")?;let db=service.core.db.lock().map_err(err)?;
 let kind=kind.unwrap_or_else(||"all".into());if let Some(sort)=sort {return super::listing::index(&db,&root,&query,&kind,&sort).map(|rows|rows.into_iter().map(|row|row.id).collect())}let mut sql="SELECT t.id FROM tracks t LEFT JOIN track_flags f ON f.track_id=t.id WHERE root=?1 AND missing=0 AND (?3='all' OR (?3='liked' AND f.liked=1) OR (?3='recent' AND f.last_played IS NOT NULL)) AND (?2='' OR instr(lower(metadata),lower(?2))>0 OR instr(lower(path),lower(?2))>0) ORDER BY CASE WHEN ?3='recent' THEN f.last_played END DESC,lower(json_extract(metadata,'$.title')),path LIMIT 50000".to_string();if kind!="recent"{sql=sql.replace("CASE WHEN ?3='recent' THEN f.last_played END DESC,","");}let mut stmt=db.prepare(&sql).map_err(err)?;
 stmt.query_map(params![root,query,kind],|r|r.get(0)).map_err(err)?.collect::<Result<Vec<_>,_>>().map_err(err)
}).await.map_err(err)?
}
