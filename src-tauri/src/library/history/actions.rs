//! 복구·충돌 해결은 서버에 보관한 검토본을 한 번만 적용한다. 파일 교체는 기존 안전 쓰기를 재사용한다.
use super::*;
use crate::library::editor;
use rusqlite::OptionalExtension;
use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{io::Read, sync::OnceLock};
const FIELDS: [&str; 12] = [
    "title",
    "artist",
    "sourceUrl",
    "description",
    "album",
    "albumArtist",
    "year",
    "trackNumber",
    "cover",
    "fileName",
    "tags",
    "relations",
];
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewRow {
    track_id: String,
    file_name: String,
    before: Value,
    after: Value,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    token: String,
    rows: Vec<PreviewRow>,
}
struct Target {
    id: String,
    fingerprint: String,
    values: serde_json::Map<String, Value>,
}
struct Plan {
    created: u64,
    direction: String,
    targets: Vec<Target>,
    conflict: bool,
}
static PLANS: OnceLock<Mutex<HashMap<String, Plan>>> = OnceLock::new();
fn plans() -> &'static Mutex<HashMap<String, Plan>> {
    PLANS.get_or_init(Default::default)
}
fn fingerprint(service: &Library, id: &str) -> Result<String, String> {
    let row = editor::stored(service, id)?;
    let mut file = std::fs::File::open(&row.path).map_err(err)?;
    let mut hash = Sha256::new();
    let mut buf = [0; 65536];
    loop {
        let n = file.read(&mut buf).map_err(err)?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    let logical: (String, String) = service
        .core
        .db
        .lock()
        .map_err(err)?
        .query_row(
            "SELECT tags,relations FROM user_metadata WHERE track_id=?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional().map_err(err)?.unwrap_or_default();
    hash.update(
        json!([
            row.path,
            row.identity,
            row.size,
            row.modified,
            row.metadata,
            row.base,
            row.conflict,
            logical
        ])
        .to_string(),
    );
    Ok(format!("{:x}", hash.finalize()))
}
fn current(service: &Library, id: &str, field: &str) -> Result<Value, String> {
    if field == "tags" || field == "relations" {
        let sql = if field == "tags" {
            "SELECT tags FROM user_metadata WHERE track_id=?1"
        } else {
            "SELECT relations FROM user_metadata WHERE track_id=?1"
        };
        return Ok(json!(
            service
                .core
                .db
                .lock()
                .map_err(err)?
                .query_row(sql, [id], |r| r.get::<_, String>(0))
                .optional()
                .map_err(err)?
                .unwrap_or_default()
        ));
    }
    editor::value_from(&editor::stored(service, id)?, field)
}
fn cache(
    service: &Library,
    targets: Vec<(String, serde_json::Map<String, Value>)>,
    direction: &str,
    conflict: bool,
) -> Result<Preview, String> {
    let mut rows = Vec::new();
    let mut saved = Vec::new();
    for (id, values) in targets {
        let row = editor::stored(service, &id)?;
        if row.conflict.is_some() && !conflict {
            return Err("미해결 충돌을 먼저 해결해 주세요.".into());
        }
        let fingerprint = fingerprint(service, &id)?;
        let mut before = serde_json::Map::new();
        let mut after = serde_json::Map::new();
        for (field, value) in values {
            if !FIELDS.contains(&field.as_str()) {
                continue;
            }
            let old = current(service, &id, &field)?;
            if old != value {
                before.insert(field.clone(), old);
                after.insert(field, value);
            }
        }
        if !after.is_empty() || conflict {
            rows.push(PreviewRow {
                track_id: id.clone(),
                file_name: name(&row.path),
                before: super::values(&Value::Object(before).to_string())?,
                after: super::values(&Value::Object(after.clone()).to_string())?,
            });
            saved.push(Target {
                id,
                fingerprint,
                values: after,
            });
        }
    }
    if saved.is_empty() {
        return Err("적용할 변경이 없습니다.".into());
    }
    let token = uuid::Uuid::new_v4().to_string();
    let mut store = plans().lock().map_err(err)?;
    store.retain(|_, p| now().saturating_sub(p.created) < 900_000);
    store.clear();
    store.insert(
        token.clone(),
        Plan {
            created: now(),
            direction: direction.into(),
            targets: saved,
            conflict,
        },
    );
    Ok(Preview { token, rows })
}
#[cfg(test)]
fn prepare_restore(
    service: &Library,
    commit: &str,
    change: Option<&str>,
    field: Option<&str>,
) -> Result<Preview, String> {
    prepare_restore_track(service, commit, change, field, None)
}
fn prepare_restore_track(
    service: &Library,
    commit: &str,
    change: Option<&str>,
    field: Option<&str>,
    track: Option<&str>,
) -> Result<Preview, String> {
    let _operation = service.core.operation.lock().map_err(err)?;
    crate::updates::ensure_writable()?;
    let records = {
        let db = service.core.db.lock().map_err(err)?;
        let mut stmt=db.prepare("SELECT id,track_id,before_json FROM changes WHERE commit_id=?1 AND state IN ('완료','확인 필요') ORDER BY created,rowid").map_err(err)?;
        stmt.query_map([commit], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })
        .map_err(err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(err)?
    };
    let mut grouped: std::collections::BTreeMap<String, serde_json::Map<String, Value>> =
        Default::default();
    for (key, id, text) in records {
        if track.is_some_and(|v| v != id) {
            continue;
        }
        if change.is_some_and(|v| v != key) {
            continue;
        }
        let before: Value = serde_json::from_str(&text).map_err(err)?;
        if let Some(map) = before.as_object() {
            for (k, v) in map {
                if FIELDS.contains(&k.as_str()) && field.is_none_or(|f| f == k) {
                    grouped
                        .entry(id.clone())
                        .or_default()
                        .entry(k.clone())
                        .or_insert(v.clone());
                }
            }
        }
    }
    cache(service, grouped.into_iter().collect(), "복구 커밋", false)
}
fn prepare_conflict(
    service: &Library,
    id: &str,
    choices: HashMap<String, String>,
) -> Result<Preview, String> {
    let _operation = service.core.operation.lock().map_err(err)?;
    crate::updates::ensure_writable()?;
    let row = editor::stored(service, id)?;
    let text = row.conflict.as_ref().ok_or("이미 해결된 충돌입니다.")?;
    let file: Value = serde_json::from_str(text).map_err(err)?;
    let db = serde_json::to_value(&row.metadata).map_err(err)?;
    let actual = serde_json::to_value(metadata::read(Path::new(&row.path))?).map_err(err)?;
    if actual != file {
        return Err("파일이 다시 변경되었습니다. 새로고침 후 검토해 주세요.".into());
    }
    let mut target = serde_json::Map::new();
    for key in FIELDS.iter().take(8) {
        let source = match choices.get(*key).map(String::as_str).unwrap_or("file") {
            "file" => &file,
            "db" => &db,
            _ => return Err("선택값을 확인해 주세요.".into()),
        };
        target.insert((*key).into(), source[*key].clone());
    }
    cache(service, vec![(id.into(), target)], "충돌 해결", true)
}
fn resolve(service: &Library, target: &Target, commit: &str) -> Result<(), String> {
    let row = editor::stored(service, &target.id)?;
    if row.conflict.is_none() {
        return Err("이미 해결된 충돌입니다.".into());
    }
    let path = Path::new(&row.path);
    let fs = metadata::read(path)?;
    let before = serde_json::to_value(&row.metadata).map_err(err)?;
    let mut desired = before.clone();
    for (k, v) in &target.values {
        desired[k] = v.clone();
    }
    let desired_meta: Metadata = serde_json::from_value(desired.clone()).map_err(err)?;
    let file = serde_json::to_value(&fs).map_err(err)?;
    let writes: Vec<_> = FIELDS
        .iter()
        .take(8)
        .filter(|k| file[**k] != desired[**k])
        .collect();
    if !writes.is_empty()
        && !path
            .extension()
            .is_some_and(|v| v.eq_ignore_ascii_case("mp3"))
    {
        return Err("파일 기록은 MP3만 지원합니다. 파일값을 선택해 주세요.".into());
    }
    let key = editor::log(
        &*service.core.db.lock().map_err(err)?,
        commit,
        &target.id,
        "충돌 해결",
        &before,
        &desired,
        "기록 중",
    )?;
    let temp = path.with_file_name(format!(".hutch-resolve-{}.tmp", uuid::Uuid::new_v4()));
    let result = (|| -> Result<(), String> {
        if !writes.is_empty() {
            std::fs::copy(path, &temp).map_err(err)?;
            let hash = editor::audio_hash(path)?;
            for field in writes {
                editor::write_tag(&temp, field, &desired[*field])?;
            }
            if editor::audio_hash(&temp)? != hash || metadata::read(&temp)? != desired_meta {
                return Err("파일 검증 실패: 원본을 유지합니다.".into());
            }
            std::fs::OpenOptions::new()
                .write(true)
                .open(&temp)
                .map_err(err)?
                .sync_all()
                .map_err(err)?;
            if fingerprint(service, &target.id)? != target.fingerprint {
                return Err("검토 후 데이터가 변경되었습니다.".into());
            }
            editor::replace(&temp, path)?;
        }
        let read = metadata::read(path)?;
        let m = std::fs::metadata(path).map_err(err)?;
        service.core.db.lock().map_err(err)?.execute("UPDATE tracks SET metadata=?1,base=?1,conflict=NULL,read_error=NULL,identity=?2,size=?3,modified=?4 WHERE id=?5",params![serde_json::to_string(&read).map_err(err)?,identity::file_id(path)?,m.len(),stamp(&m),target.id]).map_err(err)?;
        Ok(())
    })();
    if temp.exists() {
        let _ = std::fs::remove_file(temp);
    }
    service
        .core
        .db
        .lock()
        .map_err(err)?
        .execute(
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
    result
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Applied {
    commit_id: String,
    done: usize,
    total: usize,
    error: String,
}
fn execute(
    service: &Library,
    token: &str,
    progress: impl Fn(usize, usize),
) -> Result<Applied, String> {
    let plan = plans()
        .lock()
        .map_err(err)?
        .remove(token)
        .ok_or("검토가 만료되었습니다. 다시 검토해 주세요.")?;
    if now().saturating_sub(plan.created) > 900_000 {
        return Err("검토가 만료되었습니다.".into());
    }
    let _operation = service.core.operation.lock().map_err(err)?;
    crate::updates::ensure_writable()?;
    for target in &plan.targets {
        if fingerprint(service, &target.id)? != target.fingerprint {
            return Err("검토 후 파일 또는 DB가 변경되었습니다. 다시 검토해 주세요.".into());
        }
    }
    let commit = uuid::Uuid::new_v4().to_string();
    let mut done = 0;
    let mut failure = String::new();
    let total = plan.targets.len();
    progress(0, total);
    for target in plan.targets {
        let result = (|| -> Result<(), String> {
            if fingerprint(service, &target.id)? != target.fingerprint {
                return Err("적용 중 외부 변경을 감지했습니다.".into());
            }
            if plan.conflict {
                return resolve(service, &target, &commit);
            }
            for (field, value) in &target.values {
                let expected = current(service, &target.id, field)?;
                editor::apply_locked(
                    service,
                    editor::Edit {
                        id: target.id.clone(),
                        field: field.clone(),
                        value: value.clone(),
                        expected,
                        commit_id: commit.clone(),
                    },
                    &plan.direction,
                )?;
            }
            Ok(())
        })();
        if let Err(e) = result {
            failure = format!(
                "{}: {}",
                editor::stored(service, &target.id).map(|row|name(&row.path)).unwrap_or_else(|_|target.id.clone()),
                e
            );
            break;
        }
        done += 1;
        progress(done, total);
    }
    prune(&*service.core.db.lock().map_err(err)?)?;
    let _ = service.wake.try_send(());
    let mut status = service.status()?;
    status.changed = if failure.is_empty(){done}else{done+1};
    status.phase = "idle".into();
    (service.publish)(status);
    Ok(Applied {
        commit_id: commit,
        done,
        total,
        error: failure,
    })
}
#[tauri::command]
pub async fn history_prepare_restore(
    app: tauri::AppHandle,
    commit_id: String,
    change_id: Option<String>,
    field: Option<String>,
    track_id: Option<String>,
) -> Result<Preview, String> {
    tauri::async_runtime::spawn_blocking(move || {
        prepare_restore_track(
            &app.state::<Library>(),
            &commit_id,
            change_id.as_deref(),
            field.as_deref(),
            track_id.as_deref(),
        )
    })
    .await
    .map_err(err)?
}
#[tauri::command]
pub async fn history_prepare_conflict(
    app: tauri::AppHandle,
    id: String,
    choices: HashMap<String, String>,
) -> Result<Preview, String> {
    tauri::async_runtime::spawn_blocking(move || {
        prepare_conflict(&app.state::<Library>(), &id, choices)
    })
    .await
    .map_err(err)?
}
#[tauri::command]
pub async fn history_apply(app: tauri::AppHandle, token: String) -> Result<Applied, String> {
    tauri::async_runtime::spawn_blocking(move || {
        use tauri::Emitter;
        execute(&app.state::<Library>(), &token, |done, total| {
            let _ = app.emit("hutch-history-progress", json!({"done":done,"total":total}));
        })
    })
    .await
    .map_err(err)?
}

#[cfg(test)]
mod tests {
    use super::*;
    fn edit(service: &Library, id: &str, field: &str, value: Value, commit: &str) {
        editor::apply_locked(
            service,
            editor::Edit {
                id: id.into(),
                field: field.into(),
                expected: current(service, id, field).unwrap(),
                value,
                commit_id: commit.into(),
            },
            "테스트 편집",
        )
        .unwrap();
    }
    fn clean(dir: PathBuf, service: Library) {
        drop(service);
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn restore_uses_earliest_before_and_overwrites_later_edits() {
        let (dir, service, id) = editor::tests::fixture();
        let hash =
            editor::audio_hash(Path::new(&editor::stored(&service, &id).unwrap().path)).unwrap();
        let original = current(&service, &id, "title").unwrap();
        edit(&service, &id, "title", json!("첫 변경"), "batch");
        edit(&service, &id, "title", json!("두 번째 변경"), "batch");
        edit(&service, &id, "artist", json!("A; B"), "batch");
        edit(&service, &id, "title", json!("이후 변경"), "later");
        let p = prepare_restore(&service, "batch", None, None).unwrap();
        assert_eq!(p.rows.len(), 1);
        assert_eq!(p.rows[0].before["title"], "이후 변경");
        assert_eq!(p.rows[0].after["title"], original);
        let token = p.token;
        let result = execute(&service, &token, |_, _| {}).unwrap();
        assert!(result.error.is_empty());
        assert_eq!(result.done, 1);
        assert_eq!(current(&service, &id, "title").unwrap(), original);
        assert_eq!(current(&service, &id, "artist").unwrap(), json!(""));
        assert!(execute(&service, &token, |_, _| {}).is_err());
        assert_eq!(
            editor::audio_hash(Path::new(&editor::stored(&service, &id).unwrap().path)).unwrap(),
            hash
        );
        let p = prepare_restore(&service, &result.commit_id, None, None).unwrap();
        execute(&service, &p.token, |_, _| {}).unwrap();
        assert_eq!(current(&service, &id, "title").unwrap(), json!("이후 변경"));
        clean(dir, service);
    }
    #[test]
    fn review_rejects_file_and_db_changes_without_writing() {
        let (dir, service, id) = editor::tests::fixture();
        edit(&service, &id, "title", json!("변경"), "batch");
        let p = prepare_restore(&service, "batch", None, None).unwrap();
        edit(&service, &id, "album", json!("검토 후 변경"), "later");
        assert!(
            execute(&service, &p.token, |_, _| {})
                .unwrap_err()
                .contains("검토 후")
        );
        assert_eq!(current(&service, &id, "title").unwrap(), json!("변경"));
        let p = prepare_restore(&service, "batch", None, None).unwrap();
        let row = editor::stored(&service, &id).unwrap();
        editor::write_tag(Path::new(&row.path), "description", &json!("외부 변경")).unwrap();
        assert!(execute(&service, &p.token, |_, _| {}).is_err());
        assert_eq!(
            metadata::read(Path::new(&row.path)).unwrap().description,
            "외부 변경"
        );
        clean(dir, service);
    }
    fn make_conflict(service: &Library, id: &str) {
        let row = editor::stored(service, id).unwrap();
        editor::write_tag(Path::new(&row.path), "title", &json!("파일 제목")).unwrap();
        editor::write_tag(Path::new(&row.path), "artist", &json!("파일 가수")).unwrap();
        let file = metadata::read(Path::new(&row.path)).unwrap();
        let mut db = file.clone();
        db.title = "HUTCH 제목".into();
        db.artist = "HUTCH 가수".into();
        let m = std::fs::metadata(&row.path).unwrap();
        service
            .core
            .db
            .lock()
            .unwrap()
            .execute(
                "UPDATE tracks SET metadata=?1,conflict=?2,size=?3,modified=?4 WHERE id=?5",
                params![
                    serde_json::to_string(&db).unwrap(),
                    serde_json::to_string(&file).unwrap(),
                    m.len(),
                    stamp(&m),
                    id
                ],
            )
            .unwrap();
    }
    #[test]
    fn conflict_defaults_to_file_and_allows_per_field_db_choice() {
        let (dir, service, id) = editor::tests::fixture();
        make_conflict(&service, &id);
        let row = editor::stored(&service, &id).unwrap();
        let bytes = std::fs::read(&row.path).unwrap();
        let p = prepare_conflict(&service, &id, HashMap::new()).unwrap();
        let result = execute(&service, &p.token, |_, _| {}).unwrap();
        assert!(result.error.is_empty());
        assert_eq!(std::fs::read(&row.path).unwrap(), bytes);
        assert!(editor::stored(&service, &id).unwrap().conflict.is_none());
        assert_eq!(current(&service, &id, "title").unwrap(), json!("파일 제목"));
        make_conflict(&service, &id);
        let hash = editor::audio_hash(Path::new(&row.path)).unwrap();
        let p = prepare_conflict(
            &service,
            &id,
            HashMap::from([("title".into(), "db".into())]),
        )
        .unwrap();
        let result = execute(&service, &p.token, |_, _| {}).unwrap();
        assert!(result.error.is_empty(), "{}", result.error);
        let fs = metadata::read(Path::new(&row.path)).unwrap();
        assert_eq!(fs.title, "HUTCH 제목");
        assert_eq!(fs.artist, "파일 가수");
        assert_eq!(editor::audio_hash(Path::new(&row.path)).unwrap(), hash);
        assert!(editor::stored(&service, &id).unwrap().conflict.is_none());
        clean(dir, service);
    }
    #[test]
    fn individual_restore_does_not_overwrite_other_fields() {
        let (dir, service, id) = editor::tests::fixture();
        edit(&service, &id, "artist", json!("가수"), "batch");
        edit(&service, &id, "album", json!("앨범"), "batch");
        let key: String = service
            .core
            .db
            .lock()
            .unwrap()
            .query_row(
                "SELECT id FROM changes WHERE json_type(before_json,'$.artist') IS NOT NULL",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let p = prepare_restore(&service, "batch", Some(&key), Some("artist")).unwrap();
        assert_eq!(p.rows[0].after.as_object().unwrap().len(), 1);
        execute(&service, &p.token, |_, _| {}).unwrap();
        assert_eq!(current(&service, &id, "artist").unwrap(), json!(""));
        assert_eq!(current(&service, &id, "album").unwrap(), json!("앨범"));
        clean(dir, service);
    }
    #[test]
    fn bulk_preflight_and_midflight_external_change() {
        let (dir, service, id) = editor::tests::fixture();
        let original = editor::stored(&service, &id).unwrap();
        let second = Path::new(&original.path).with_file_name("second.mp3");
        std::fs::copy(&original.path, &second).unwrap();
        let m = std::fs::metadata(&second).unwrap();
        let other = "zz-second";
        service.core.db.lock().unwrap().execute("INSERT INTO tracks(id,root,path,identity,size,modified,metadata,base) SELECT ?1,root,?2,?3,?4,?5,metadata,base FROM tracks WHERE id=?6",params![other,second.to_string_lossy(),identity::file_id(&second).unwrap(),m.len(),stamp(&m),id]).unwrap();
        edit(&service, &id, "artist", json!("변경"), "batch");
        edit(&service, other, "artist", json!("변경"), "batch");
        let p = prepare_restore(&service, "batch", None, None).unwrap();
        edit(&service, other, "album", json!("검토 후"), "later");
        assert!(execute(&service, &p.token, |_, _| {}).is_err());
        assert_eq!(current(&service, &id, "artist").unwrap(), json!("변경"));
        let p = prepare_restore(&service, "batch", None, None).unwrap();
        let second_id = p.rows[1].track_id.clone();
        let second_path = editor::stored(&service, &second_id).unwrap().path;
        let r = execute(&service, &p.token, |done, _| {
            if done == 1 {
                editor::write_tag(
                    Path::new(&second_path),
                    "description",
                    &json!("중간 외부 수정"),
                )
                .unwrap();
            }
        })
        .unwrap();
        assert_eq!(r.done, 1);
        assert!(!r.error.is_empty());
        assert_eq!(
            metadata::read(Path::new(&second_path)).unwrap().description,
            "중간 외부 수정"
        );
        assert_eq!(
            commits(&service.core.db.lock().unwrap()).unwrap()[0].commit_id,
            r.commit_id
        );
        clean(dir, service);
    }
    #[test]
    fn retention_counts_commits_not_songs() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("../schema.sql")).unwrap();
        for batch in 0..105 {
            for song in 0..3 {
                db.execute("INSERT INTO changes(id,commit_id,track_id,created,direction,before_json,after_json,state) VALUES(?1,?2,?3,?4,'편집','{\"cover\":\"old image\"}','{}','완료')",params![format!("{batch}-{song}"),format!("batch-{batch}"),format!("song-{song}"),batch]).unwrap();
            }
        }
        prune(&db).unwrap();
        assert_eq!(
            db.query_row("SELECT COUNT(DISTINCT commit_id) FROM changes", [], |r| r
                .get::<_, i64>(
                0
            ))
            .unwrap(),
            100
        );
        assert_eq!(
            db.query_row("SELECT COUNT(*) FROM changes", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            300
        );
        assert_eq!(
            db.query_row(
                "SELECT COUNT(*) FROM changes WHERE commit_id='batch-0'",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
            0
        );
    }
}

/// 목록의 파일값 사용도 같은 검증·이력 경로를 통과한다.
pub(crate) fn accept_file(service: &Library, id: &str) -> Result<(), String> {
    let p = prepare_conflict(service, id, HashMap::new())?;
    let result = execute(service, &p.token, |_, _| {})?;
    if result.error.is_empty() {
        Ok(())
    } else {
        Err(result.error)
    }
}

#[cfg(test)]
mod recovery_tests {
    use super::*;
    #[test]
    fn cover_filename_and_logical_fields_restore_with_audio_unchanged() {
        let (dir, service, id) = editor::tests::fixture();
        let original = editor::stored(&service, &id).unwrap();
        let audio = editor::audio_hash(Path::new(&original.path)).unwrap();
        let png = json!(
            "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+jRZkAAAAASUVORK5CYII="
        );
        for (field, value) in [
            ("cover", png),
            ("fileName", json!("renamed")),
            ("tags", json!("복구 태그")),
        ] {
            let expected = current(&service, &id, field).unwrap();
            editor::apply_locked(
                &service,
                editor::Edit {
                    id: id.clone(),
                    field: field.into(),
                    value,
                    expected,
                    commit_id: "cover-batch".into(),
                },
                "테스트 편집",
            )
            .unwrap();
        }
        let p = prepare_restore(&service, "cover-batch", None, None).unwrap();
        assert_eq!(p.rows[0].before["cover"], "커버 이미지");
        let result = execute(&service, &p.token, |_, _| {}).unwrap();
        assert!(result.error.is_empty(), "{}", result.error);
        let row = editor::stored(&service, &id).unwrap();
        assert_eq!(Path::new(&row.path), Path::new(&original.path));
        assert!(editor::cover(Path::new(&row.path)).unwrap().is_none());
        assert_eq!(current(&service, &id, "tags").unwrap(), json!(""));
        assert_eq!(editor::audio_hash(Path::new(&row.path)).unwrap(), audio);
        drop(service);
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn stale_conflict_cannot_replace_new_file() {
        let (dir, service, id) = editor::tests::fixture();
        let row = editor::stored(&service, &id).unwrap();
        let mut fs = row.metadata.clone();
        fs.title = "충돌 파일".into();
        editor::write_tag(Path::new(&row.path), "title", &json!(fs.title)).unwrap();
        service
            .core
            .db
            .lock()
            .unwrap()
            .execute(
                "UPDATE tracks SET conflict=?1 WHERE id=?2",
                params![
                    serde_json::to_string(&metadata::read(Path::new(&row.path)).unwrap()).unwrap(),
                    id
                ],
            )
            .unwrap();
        let p = prepare_conflict(&service, &id, HashMap::new()).unwrap();
        editor::write_tag(Path::new(&row.path), "artist", &json!("새 외부 가수")).unwrap();
        assert!(execute(&service, &p.token, |_, _| {}).is_err());
        assert!(prepare_conflict(&service, &id, HashMap::new()).is_err());
        assert_eq!(
            metadata::read(Path::new(&row.path)).unwrap().artist,
            "새 외부 가수"
        );
        drop(service);
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn startup_marks_interruption_and_enforces_retention() {
        let path =
            std::env::temp_dir().join(format!("hutch-history-startup-{}.db", uuid::Uuid::new_v4()));
        let core = Core::open(&path).unwrap();
        {
            let db = core.db.lock().unwrap();
            for i in 0..102 {
                db.execute("INSERT INTO changes(id,commit_id,track_id,created,direction,before_json,after_json,state) VALUES(?1,?1,'track',?2,'편집','{}','{}','기록 중')",params![i.to_string(),i]).unwrap();
            }
        }
        drop(core);
        let core = Core::open(&path).unwrap();
        {
            let db = core.db.lock().unwrap();
            assert_eq!(
                db.query_row("SELECT COUNT(DISTINCT commit_id) FROM changes", [], |r| r
                    .get::<_, i64>(
                    0
                ))
                .unwrap(),
                100
            );
            assert_eq!(
                db.query_row(
                    "SELECT COUNT(*) FROM changes WHERE state='기록 중'",
                    [],
                    |r| r.get::<_, i64>(0)
                )
                .unwrap(),
                0
            );
        }
        drop(core);
        std::fs::remove_file(path).unwrap();
    }
}
