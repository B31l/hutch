//! 선택한 음악 폴더를 감시하고 변경된 파일만 읽어 SQLite 목록을 갱신한다.
//! 음악 원본에는 쓰지 않으며, 누락 기록·고유 ID·충돌 상태를 보존한다.
pub mod editor;
pub mod downloads;
pub mod listing;
pub mod history;
pub mod entities;
pub mod flags;
mod identity;
mod metadata;
use self::metadata::Metadata;
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use rusqlite::{Connection, params};
use serde::Serialize;
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, mpsc},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tauri::Manager;

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub root: Option<String>,
    pub phase: String,
    pub total: usize,
    pub missing: usize,
    pub conflicts: usize,
    pub pending: usize,
    pub changed: usize,
    pub last_sync: u64,
    pub message: String,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Track {
    pub id: String,
    pub path: String,
    pub file_name: String,
    pub metadata: Metadata,
    pub conflict: bool,
    pub read_error: Option<String>,
}
#[derive(Clone)]
struct Stored {
    id: String,
    path: String,
    identity: String,
    size: u64,
    modified: u64,
    metadata: Metadata,
    base: Metadata,
    conflict: Option<String>,
    missing: bool,
    read_error: Option<String>,
}
struct Seen {
    path: String,
    identity: String,
    size: u64,
    modified: u64,
    metadata: Option<Metadata>,
    error: Option<String>,
}
struct Core {
    db: Mutex<Connection>,
    operation: Mutex<()>,
    status: Mutex<Status>,
}
type Publish = Arc<dyn Fn(Status) + Send + Sync>;
pub struct Library {
    core: Arc<Core>,
    wake: mpsc::SyncSender<()>,
    watcher: Arc<Mutex<Option<RecommendedWatcher>>>,
    stopped: Arc<std::sync::atomic::AtomicBool>,
    publish: Publish,
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
fn stamp(meta: &std::fs::Metadata) -> u64 {
    meta.modified()
        .unwrap_or(UNIX_EPOCH)
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos()
        .min(i64::MAX as u128) as u64
}
fn supported(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|v| v.to_str())
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str(),
        "mp3" | "flac" | "m4a" | "aac" | "ogg" | "opus" | "wav" | "aiff" | "aif"
    )
}
fn plain_path(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    if let Some(v) = text.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{}", v))
    } else {
        PathBuf::from(text.strip_prefix(r"\\?\").unwrap_or(&text))
    }
}
impl Core {
    fn open(path: &Path) -> Result<Self, String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let db = Connection::open(path).map_err(|e| e.to_string())?;
        db.busy_timeout(Duration::from_secs(5))
            .map_err(|e| e.to_string())?;
        let version: i64 = db
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        if version > 3 {
            return Err("새 버전의 DB입니다. 이전 앱으로 열지 않습니다.".into());
        }
        db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL;")
            .map_err(|e| e.to_string())?;
        db.execute_batch(include_str!("schema.sql"))
            .map_err(|e| e.to_string())?;
        // 표시 문자열은 유지하고 실제 다중 아티스트 배열을 기존 DB에도 보완한다. 원본 파일은 수정하지 않는다.
        let rows={let mut stmt=db.prepare("SELECT id,metadata,base FROM tracks WHERE json_type(metadata,'$.artists') IS NULL OR json_type(base,'$.artists') IS NULL").map_err(|e|e.to_string())?;
         stmt.query_map([],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?))).map_err(|e|e.to_string())?.collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())?};
        db.execute_batch("BEGIN IMMEDIATE").map_err(|e|e.to_string())?;
        let migrated=(||->Result<(),String>{for(id,current,base)in rows {
         let with_arrays=|text:&str|->Result<String,String>{
          let mut json:serde_json::Value=serde_json::from_str(text).map_err(|e|e.to_string())?;
          for (field,array) in [("artist","artists"),("albumArtist","albumArtists")] {
           if let Some(text)=json[field].as_str(){let parts=metadata::artists(text);json[array]=serde_json::json!(parts);}
          }
          serde_json::to_string(&json).map_err(|e|e.to_string())
         };
         db.execute("UPDATE tracks SET metadata=?1,base=?2 WHERE id=?3",params![with_arrays(&current)?,with_arrays(&base)?,id]).map_err(|e|e.to_string())?;
        }Ok(())})();
        if let Err(e)=migrated{let _=db.execute_batch("ROLLBACK");return Err(e)}
        db.execute_batch("COMMIT").map_err(|e|e.to_string())?;
        db.execute("UPDATE changes SET state='확인 필요',error='이전 실행의 저장이 중단되었습니다. 현재 파일과 비교 후 복구할 수 있습니다.' WHERE state='기록 중'", []).map_err(|e|e.to_string())?;
        history::prune(&db)?;
        let root = db
            .query_row(
                "SELECT value FROM settings WHERE key='music_root'",
                [],
                |r| r.get::<_, String>(0),
            )
            .ok();
        Ok(Self {
            db: Mutex::new(db),
            operation: Mutex::new(()),
            status: Mutex::new(Status {
                root,
                phase: "idle".into(),
                ..Default::default()
            }),
        })
    }
    fn root(&self) -> Result<Option<String>, String> {
        Ok(self.status.lock().map_err(|e| e.to_string())?.root.clone())
    }
    fn stored(&self, root: &str) -> Result<Vec<Stored>, String> {
        let db = self.db.lock().map_err(|e| e.to_string())?;
        let mut stmt=db.prepare("SELECT id,path,identity,size,modified,metadata,base,conflict,missing,read_error FROM tracks WHERE root=?1").map_err(|e|e.to_string())?;
        let rows = stmt
            .query_map([root], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, u64>(3)?,
                    r.get::<_, u64>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, String>(6)?,
                    r.get::<_, Option<String>>(7)?,
                    r.get::<_, bool>(8)?,
                    r.get::<_, Option<String>>(9)?,
                ))
            })
            .map_err(|e| e.to_string())?;
        rows.map(|row| {
            let (id, path, identity, size, modified, data, base, conflict, missing, read_error) =
                row.map_err(|e| e.to_string())?;
            Ok(Stored {
                id,
                path,
                identity,
                size,
                modified,
                metadata: serde_json::from_str(&data).map_err(|e| e.to_string())?,
                base: serde_json::from_str(&base).map_err(|e| e.to_string())?,
                conflict,
                missing,
                read_error,
            })
        })
        .collect()
    }
    fn inventory(root: &Path, files: &mut Vec<PathBuf>) -> Result<(), String> {
        for entry in std::fs::read_dir(root).map_err(|e| format!("폴더 읽기 실패: {e}"))? {
            let entry = entry.map_err(|e| e.to_string())?;
            let kind = entry.file_type().map_err(|e| e.to_string())?;
            if kind.is_symlink() {
                continue;
            }
            if kind.is_dir() && entry.file_name()==".hutch-downloads" { continue; }
            if kind.is_dir() {
                Self::inventory(&entry.path(), files)?;
            } else if kind.is_file() && supported(&entry.path()) {
                files.push(entry.path());
            }
        }
        Ok(())
    }
    /// 긴 파일 읽기는 DB 잠금 밖에서 수행한다. 목록 요청이 태그 읽기를 기다리지 않게 한다.
    fn reconcile(&self) -> Result<Status, String> {
        let _operation = self.operation.lock().map_err(|e| e.to_string())?;
    crate::updates::ensure_writable()?;
        let Some(root) = self.root()? else {
            return self
                .status
                .lock()
                .map(|s| s.clone())
                .map_err(|e| e.to_string());
        };
        if !Path::new(&root).is_dir() {
            return Err("음악 폴더에 접근할 수 없습니다. 파일 기록은 보존합니다.".into());
        }
        let baseline_changes: i64 = self
            .db
            .lock()
            .map_err(|e| e.to_string())?
            .query_row("SELECT CAST(value AS INTEGER) FROM settings WHERE key='track_revision'", [], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        let known = self.stored(&root)?;
        let by_path: HashMap<&str, &Stored> = known.iter().map(|r| (r.path.as_str(), r)).collect();
        let mut paths = Vec::new();
        Self::inventory(Path::new(&root), &mut paths)?;
        paths.sort();
        let mut observed = Vec::new();
        for path in paths {
            let name = path.to_string_lossy().to_string();
            let Ok(before) = std::fs::metadata(&path) else {
                continue;
            };
            let id = identity::file_id(&path).unwrap_or_else(|_| format!("path:{name}"));
            let size = before.len();
            let modified = stamp(&before);
            let old = by_path.get(name.as_str()).copied().filter(|r| {
                r.path == name
                    && r.identity == id
                    && r.size == size
                    && r.modified == modified
                    && r.read_error.is_none()
            });
            if let Some(old) = old {
                observed.push(Seen {
                    path: name,
                    identity: id,
                    size,
                    modified,
                    metadata: Some(
                        old.conflict
                            .as_ref()
                            .and_then(|v| serde_json::from_str(v).ok())
                            .unwrap_or_else(|| old.base.clone()),
                    ),
                    error: None,
                });
                continue;
            }
            // 복사·태그 쓰기가 진행 중인 파일은 다음 감지/정합 검사에서 다시 읽는다.
            if before
                .modified()
                .ok()
                .and_then(|t| t.elapsed().ok())
                .is_some_and(|age| age < Duration::from_millis(650))
            {
                observed.push(Seen {
                    path: name,
                    identity: id,
                    size,
                    modified,
                    metadata: None,
                    error: Some("파일 작업 완료 대기".into()),
                });
                continue;
            }
            let read = metadata::read(&path);
            let stable = std::fs::metadata(&path)
                .is_ok_and(|after| after.len() == size && stamp(&after) == modified);
            let (data, error) = if !stable {
                (None, Some("파일 작업 완료 대기".into()))
            } else {
                match read {
                    Ok(v) => (Some(v), None),
                    Err(_) => (None, Some("오디오 정보 읽기 실패".into())),
                }
            };
            observed.push(Seen {
                path: name,
                identity: id,
                size,
                modified,
                metadata: data,
                error,
            });
        }
        let mut db = self.db.lock().map_err(|e| e.to_string())?;
        // 폴더가 검사 중 바뀌었다면 이전 검사의 결과를 반영하지 않는다.
        let current = db
            .query_row(
                "SELECT value FROM settings WHERE key='music_root'",
                [],
                |r| r.get::<_, String>(0),
            )
            .ok();
        if current.as_deref() != Some(&root) {
            return self
                .status
                .lock()
                .map(|s| s.clone())
                .map_err(|e| e.to_string());
        }
        let unchanged = known.iter().filter(|r| !r.missing).count() == observed.len()
            && observed.iter().all(|s| {
                by_path.get(s.path.as_str()).is_some_and(|r| {
                    !r.missing
                        && r.path == s.path
                        && r.identity == s.identity
                        && r.size == s.size
                        && r.modified == s.modified
                        && r.read_error == s.error
                        && s.metadata.as_ref().is_some_and(|fs| {
                            r.conflict
                                .as_ref()
                                .and_then(|v| serde_json::from_str::<Metadata>(v).ok())
                                .unwrap_or_else(|| r.base.clone())
                                == *fs
                        })
                })
            });
        if unchanged {
            let status = Status {
                root: Some(root),
                phase: "idle".into(),
                total: observed.len(),
                missing: known.iter().filter(|r| r.missing).count(),
                conflicts: known
                    .iter()
                    .filter(|r| !r.missing && r.conflict.is_some())
                    .count(),
                pending: known
                    .iter()
                    .filter(|r| !r.missing && r.read_error.is_some())
                    .count(),
                changed: 0,
                last_sync: now(),
                message: String::new(),
            };
            *self.status.lock().map_err(|e| e.to_string())? = status.clone();
            return Ok(status);
        }
        let current_changes: i64 = db
            .query_row("SELECT CAST(value AS INTEGER) FROM settings WHERE key='track_revision'", [], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        if current_changes != baseline_changes {
            let mut status = self.status.lock().map_err(|e| e.to_string())?;
            status.phase = "idle".into();
            status.changed = 0;
            return Ok(status.clone());
        }
        let tx = db.transaction().map_err(|e| e.to_string())?;
        // 이름이 서로 바뀐 파일도 UNIQUE 경로 제약에 걸리지 않도록 트랜잭션 안에서만 임시 경로를 사용한다.
        tx.execute(
            "UPDATE tracks SET path='@pending:'||id WHERE root=?1",
            [&root],
        )
        .map_err(|e| e.to_string())?;
        let observed_paths: HashSet<(&str, &str)> = observed
            .iter()
            .map(|r| (r.path.as_str(), r.identity.as_str()))
            .collect();
        let mut by_identity: HashMap<&str, Vec<&Stored>> = HashMap::new();
        for row in &known {
            by_identity.entry(&row.identity).or_default().push(row);
        }
        let mut used = HashSet::new();
        let mut changed = 0;
        let commit = uuid::Uuid::new_v4().to_string();
        for seen in &observed {
            let old = by_path
                .get(seen.path.as_str())
                .copied()
                .filter(|r| !used.contains(&r.id) && r.identity == seen.identity)
                .or_else(|| {
                    by_identity.get(seen.identity.as_str()).and_then(|items| {
                        items.iter().copied().find(|r| {
                            !used.contains(&r.id)
                                && !observed_paths.contains(&(r.path.as_str(), r.identity.as_str()))
                        })
                    })
                })
                .or_else(|| {
                    by_path
                        .get(seen.path.as_str())
                        .copied()
                        .filter(|r| !used.contains(&r.id))
                });
            let id = old
                .map(|r| r.id.clone())
                .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
            used.insert(id.clone());
            let fallback = Metadata {
                title: Path::new(&seen.path)
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into(),
                ..Default::default()
            };
            let fs = seen
                .metadata
                .clone()
                .or_else(|| old.map(|r| r.base.clone()))
                .unwrap_or(fallback);
            let (merged, conflict) = if seen.error.is_some() {
                (
                    old.map(|r| r.metadata.clone()).unwrap_or(fs.clone()),
                    old.is_some_and(|r| r.conflict.is_some()),
                )
            } else if let Some(old) = old {
                metadata::merge(&old.metadata, &old.base, &fs)
            } else {
                (fs.clone(), false)
            };
            let base = if conflict {
                old.map(|r| r.base.clone()).unwrap_or(fs.clone())
            } else {
                fs.clone()
            };
            let conflict_json = if conflict {
                Some(serde_json::to_string(&fs).map_err(|e| e.to_string())?)
            } else {
                None
            };
            if old.is_none_or(|r| {
                r.missing
                    || r.path != seen.path
                    || r.metadata != merged
                    || r.read_error != seen.error
            }) {
                changed += 1;
                if let Some(old) = old {
                    editor::record_fs(&tx, &commit, &id, &old.metadata, &merged)?;
                }
            }
            let modified = if seen.error.is_some() {
                0
            } else {
                seen.modified
            };
            tx.execute("INSERT INTO tracks(id,root,path,identity,size,modified,metadata,base,conflict,missing,read_error) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,0,?10) ON CONFLICT(id) DO UPDATE SET path=excluded.path,identity=excluded.identity,size=excluded.size,modified=excluded.modified,metadata=excluded.metadata,base=excluded.base,conflict=excluded.conflict,missing=0,read_error=excluded.read_error",params![id,root,seen.path,seen.identity,seen.size,modified,serde_json::to_string(&merged).map_err(|e|e.to_string())?,serde_json::to_string(&base).map_err(|e|e.to_string())?,conflict_json,seen.error]).map_err(|e|e.to_string())?;
        }
        for old in &known {
            if !used.contains(&old.id) {
                if !old.missing {
                    changed += 1;
                }
                tx.execute(
                    "UPDATE tracks SET path=?1,missing=1 WHERE id=?2",
                    params![old.path, old.id],
                )
                .map_err(|e| e.to_string())?;
            }
        }
        tx.commit().map_err(|e| e.to_string())?;
        let(total,missing,conflicts,pending):(usize,usize,usize,usize)=db.query_row("SELECT COALESCE(SUM(missing=0),0),COALESCE(SUM(missing=1),0),COALESCE(SUM(conflict IS NOT NULL AND missing=0),0),COALESCE(SUM(read_error IS NOT NULL AND missing=0),0) FROM tracks WHERE root=?1",[&root],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).map_err(|e|e.to_string())?;
        let status = Status {
            root: Some(root),
            phase: "idle".into(),
            total,
            missing,
            conflicts,
            pending,
            changed,
            last_sync: now(),
            message: String::new(),
        };
        *self.status.lock().map_err(|e| e.to_string())? = status.clone();
        Ok(status)
    }
}
impl Library {
    pub fn start(path: &Path, publish: Publish) -> Result<Self, String> {
        let core = Arc::new(Core::open(path)?);
        let (tx, rx) = mpsc::sync_channel(1);
        let service = Self {
            core: core.clone(),
            wake: tx.clone(),
            watcher: Arc::new(Mutex::new(None)),
            stopped: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            publish: publish.clone(),
        };
        if let Err(error) = service.watch() {
            if let Ok(mut s) = core.status.lock() {
                s.phase = "offline".into();
                s.message = error;
            }
        }
        let watcher = service.watcher.clone();
        let stopped = service.stopped.clone();
        let sender = tx.clone();
        std::thread::Builder::new()
            .name("hutch-library".into())
            .spawn(move || {
                let mut retry = 0;
                loop {
                    match rx.recv_timeout(if retry > 0 && retry < 4 {
                        Duration::from_secs(1)
                    } else {
                        Duration::from_secs(30)
                    }) {
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                        Ok(_) => retry = 0,
                        _ => {}
                    }
                    if stopped.load(std::sync::atomic::Ordering::SeqCst) {
                        break;
                    }
                    // 연속 이벤트를 한 번의 검사로 묶는다. 파일 내용은 변경된 항목만 읽는다.
                    let settle = std::time::Instant::now();
                    while settle.elapsed() < Duration::from_secs(2)
                        && rx.recv_timeout(Duration::from_millis(400)).is_ok()
                    {}
                    if stopped.load(std::sync::atomic::Ordering::SeqCst) {
                        break;
                    }
                    if core.root().ok().flatten().is_none() {
                        continue;
                    }
                    let reconnect = core
                        .status
                        .lock()
                        .map(|s| s.phase == "offline")
                        .unwrap_or(false);
                    if reconnect {
                        let _ = Self::configure_watcher(&core, &watcher, &sender);
                    }
                    if let Ok(mut s) = core.status.lock() {
                        s.phase = "scanning".into();
                        s.changed = 0;
                        publish(s.clone());
                    }
                    let result = core.reconcile();
                    let status = match result {
                        Ok(s) => {
                            if s.pending > 0 {
                                retry += 1;
                            } else {
                                retry = 0;
                            }
                            s
                        }
                        Err(error) => {
                            let mut s = core.status.lock().unwrap_or_else(|e| e.into_inner());
                            s.phase = "offline".into();
                            s.message = error;
                            s.changed = 0;
                            s.clone()
                        }
                    };
                    publish(status);
                }
            })
            .map_err(|e| e.to_string())?;
        let _ = service.wake.try_send(());
        Ok(service)
    }
    fn watch(&self) -> Result<(), String> {
        Self::configure_watcher(&self.core, &self.watcher, &self.wake)
    }
    fn configure_watcher(
        core: &Core,
        slot: &Mutex<Option<RecommendedWatcher>>,
        sender: &mpsc::SyncSender<()>,
    ) -> Result<(), String> {
        let mut slot = slot.lock().map_err(|e| e.to_string())?;
        *slot = None;
        if let Some(root) = core.root()? {
            let wake = sender.clone();
            let mut watcher =
                notify::recommended_watcher(move |event: Result<notify::Event, notify::Error>| {
                    let relevant = event
                        .as_ref()
                        .map(|event| {
                            !matches!(event.kind, notify::EventKind::Access(_))
                                && event.paths.iter().any(|p| {
                                    supported(p)
                                        || p.is_dir()
                                        || p.extension().is_none()
                                        || matches!(
                                            event.kind,
                                            notify::EventKind::Remove(_)
                                                | notify::EventKind::Modify(
                                                    notify::event::ModifyKind::Name(_)
                                                )
                                        )
                                })
                        })
                        .unwrap_or(true);
                    if relevant {
                        let _ = wake.try_send(());
                    }
                })
                .map_err(|e| e.to_string())?;
            if Path::new(&root).is_dir() {
                watcher
                    .watch(Path::new(&root), RecursiveMode::Recursive)
                    .map_err(|e| e.to_string())?;
                *slot = Some(watcher);
            }
        }
        Ok(())
    }
    pub fn set_folder(&self, path: Option<PathBuf>) -> Result<Status, String> {
        let root = path
            .map(|p| {
                p.canonicalize()
                    .map(|p| plain_path(&p).to_string_lossy().to_string())
                    .map_err(|e| e.to_string())
            })
            .transpose()?;
        if root.as_ref().is_some_and(|r| !Path::new(r).is_dir()) {
            return Err("폴더를 선택해 주세요.".into());
        }
        let db = self.core.db.lock().map_err(|e| e.to_string())?;
        if let Some(root) = &root {
            db.execute("INSERT INTO settings(key,value) VALUES('music_root',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value",[root]).map_err(|e|e.to_string())?;
        } else {
            db.execute("DELETE FROM settings WHERE key='music_root'", [])
                .map_err(|e| e.to_string())?;
        }
        *self.core.status.lock().map_err(|e| e.to_string())? = Status {
            root,
            phase: "idle".into(),
            ..Default::default()
        };
        drop(db);
        if let Err(error) = self.watch() {
            if let Ok(mut s) = self.core.status.lock() {
                s.phase = "offline".into();
                s.message = error;
            }
        }
        let _ = self.wake.try_send(());
        let status = self.status()?;
        (self.publish)(status.clone());
        Ok(status)
    }
    pub fn status(&self) -> Result<Status, String> {
        self.core
            .status
            .lock()
            .map(|s| s.clone())
            .map_err(|e| e.to_string())
    }
}
impl Drop for Library {
    fn drop(&mut self) {
        self.stopped
            .store(true, std::sync::atomic::Ordering::SeqCst);
        let _ = self.wake.try_send(());
    }
}
#[tauri::command]
pub fn library_status(state: tauri::State<'_, Library>) -> Result<Status, String> {
    state.status()
}
#[tauri::command]
pub fn library_set_folder(
    app: tauri::AppHandle,
    state: tauri::State<'_, Library>,
    path: Option<String>,
) -> Result<Status, String> {
    if let Some(path) = &path {
        let canonical = Path::new(path).canonicalize().map_err(|e| e.to_string())?;
        let profile = app
            .path()
            .app_data_dir()
            .map_err(|e| e.to_string())?
            .canonicalize()
            .map_err(|e| e.to_string())?;
        if canonical.starts_with(&profile) || profile.starts_with(&canonical) {
            return Err("앱 데이터 폴더와 분리된 음악 폴더를 선택해 주세요.".into());
        }
        crate::profile_safety::ensure_distinct_library(&profile,&app.config().identifier,&canonical)?;
        app.asset_protocol_scope()
            .allow_directory(&canonical, true)
            .map_err(|e| e.to_string())?;
    }
    state.set_folder(path.map(PathBuf::from))
}
#[tauri::command]
pub async fn library_tracks(
    app: tauri::AppHandle,
    offset: Option<u32>,
    query: Option<String>,
    kind: Option<String>,
) -> Result<Vec<Track>, String> {
    tauri::async_runtime::spawn_blocking(move||{
  let service=app.state::<Library>();let Some(root)=service.core.root()? else{return Ok(Vec::new());};
  let db=service.core.db.lock().map_err(|e|e.to_string())?;
  let kind=kind.unwrap_or_else(||"all".into());let mut sql="SELECT t.id,t.path,t.metadata,t.conflict,t.read_error FROM tracks t LEFT JOIN track_flags f ON f.track_id=t.id WHERE t.root=?1 AND t.missing=0 AND (?4='all' OR (?4='liked' AND f.liked=1) OR (?4='recent' AND f.last_played IS NOT NULL)) AND (?2='' OR instr(lower(metadata),lower(?2))>0 OR instr(lower(path),lower(?2))>0) ORDER BY CASE WHEN ?4='recent' THEN f.last_played END DESC,lower(json_extract(metadata,'$.title')),path LIMIT 201 OFFSET ?3".to_string();if kind!="recent"{sql=sql.replace("CASE WHEN ?4='recent' THEN f.last_played END DESC,","");}let mut stmt=db.prepare(&sql).map_err(|e|e.to_string())?;
  let rows=stmt.query_map(params![root,query.unwrap_or_default(),offset.unwrap_or(0),kind],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,Option<String>>(3)?,r.get::<_,Option<String>>(4)?))).map_err(|e|e.to_string())?;
  rows.map(|row|{let(id,path,json,conflict,read_error)=row.map_err(|e|e.to_string())?;Ok(Track{id,file_name:Path::new(&path).file_name().unwrap_or_default().to_string_lossy().into(),path,metadata:serde_json::from_str(&json).map_err(|e|e.to_string())?,conflict:conflict.is_some(),read_error})}).collect()
 }).await.map_err(|e|e.to_string())?
}
#[tauri::command]
pub async fn library_accept_file(app: tauri::AppHandle, id: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || history::actions::accept_file(&app.state::<Library>(), &id)).await.map_err(|e|e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    fn wav(path: &Path) {
        let samples = [0u8; 1600];
        let mut v = Vec::new();
        v.extend_from_slice(b"RIFF");
        v.extend_from_slice(&(36u32 + samples.len() as u32).to_le_bytes());
        v.extend_from_slice(b"WAVEfmt ");
        v.extend_from_slice(&16u32.to_le_bytes());
        v.extend_from_slice(&1u16.to_le_bytes());
        v.extend_from_slice(&1u16.to_le_bytes());
        v.extend_from_slice(&8000u32.to_le_bytes());
        v.extend_from_slice(&16000u32.to_le_bytes());
        v.extend_from_slice(&2u16.to_le_bytes());
        v.extend_from_slice(&16u16.to_le_bytes());
        v.extend_from_slice(b"data");
        v.extend_from_slice(&(samples.len() as u32).to_le_bytes());
        v.extend(samples);
        std::fs::write(path, v).unwrap();
    }
    #[test]
    fn scan_preserves_identity_missing_and_original_bytes() {
        let temp = std::env::temp_dir().join(format!("hutch-library-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(temp.join("music")).unwrap();
        let root = temp.join("music");
        wav(&root.join("a.wav"));
        let original = std::fs::read(root.join("a.wav")).unwrap();
        std::thread::sleep(Duration::from_millis(700));
        let core = Core::open(&temp.join("library.db")).unwrap();
        let root = plain_path(&root.canonicalize().unwrap())
            .to_string_lossy()
            .to_string();
        core.db
            .lock()
            .unwrap()
            .execute("INSERT INTO settings VALUES('music_root',?1)", [&root])
            .unwrap();
        core.status.lock().unwrap().root = Some(root.clone());
        assert_eq!(core.reconcile().unwrap().total, 1);
        let id = core.stored(&root).unwrap()[0].id.clone();
        let before: i64 = core
            .db
            .lock()
            .unwrap()
            .query_row("SELECT CAST(value AS INTEGER) FROM settings WHERE key='track_revision'", [], |r| r.get(0))
            .unwrap();
        core.reconcile().unwrap();
        let after: i64 = core
            .db
            .lock()
            .unwrap()
            .query_row("SELECT CAST(value AS INTEGER) FROM settings WHERE key='track_revision'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(before, after, "변경 없는 검사에서 DB를 다시 쓰지 않음");
        std::fs::rename(
            Path::new(&root).join("a.wav"),
            Path::new(&root).join("b.wav"),
        )
        .unwrap();
        core.reconcile().unwrap();
        assert_eq!(core.stored(&root).unwrap()[0].id, id);
        assert_eq!(
            std::fs::read(Path::new(&root).join("b.wav")).unwrap(),
            original
        );
        std::fs::remove_file(Path::new(&root).join("b.wav")).unwrap();
        assert_eq!(core.reconcile().unwrap().missing, 1);
        assert_eq!(core.stored(&root).unwrap()[0].id, id);
        assert!(Path::new(&root).starts_with(&temp));
        std::fs::remove_dir_all(&root).unwrap();
        assert!(core.reconcile().is_err());
        assert_eq!(core.stored(&root).unwrap().len(), 1);
        drop(core);
        assert!(temp.starts_with(std::env::temp_dir()));
        let _ = std::fs::remove_dir_all(temp);
    }
    #[test]
    fn file_conflicts_survive_repeated_scans() {
        let temp = std::env::temp_dir().join(format!("hutch-conflict-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(temp.join("music")).unwrap();
        let root = plain_path(&temp.join("music").canonicalize().unwrap())
            .to_string_lossy()
            .to_string();
        wav(&Path::new(&root).join("a.wav"));
        std::thread::sleep(Duration::from_millis(700));
        let core = Core::open(&temp.join("library.db")).unwrap();
        core.db
            .lock()
            .unwrap()
            .execute("INSERT INTO settings VALUES('music_root',?1)", [&root])
            .unwrap();
        core.status.lock().unwrap().root = Some(root.clone());
        core.reconcile().unwrap();
        let mut row = core.stored(&root).unwrap()[0].clone();
        row.metadata.title = "DB title".into();
        core.db
            .lock()
            .unwrap()
            .execute(
                "UPDATE tracks SET metadata=?1 WHERE id=?2",
                params![serde_json::to_string(&row.metadata).unwrap(), row.id],
            )
            .unwrap();
        std::fs::rename(
            Path::new(&root).join("a.wav"),
            Path::new(&root).join("b.wav"),
        )
        .unwrap();
        assert_eq!(core.reconcile().unwrap().conflicts, 1);
        assert_eq!(core.reconcile().unwrap().conflicts, 1);
        assert_eq!(core.stored(&root).unwrap()[0].metadata.title, "DB title");
        drop(core);
        assert!(temp.starts_with(std::env::temp_dir()));
        let _ = std::fs::remove_dir_all(temp);
    }
    #[test]
    fn watcher_imports_changes_without_a_sync_button() {
        let temp = std::env::temp_dir().join(format!("hutch-watch-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(temp.join("music")).unwrap();
        let service = Library::start(&temp.join("library.db"), Arc::new(|_| {})).unwrap();
        service.set_folder(Some(temp.join("music"))).unwrap();
        wav(&temp.join("music/auto.wav"));
        let start = std::time::Instant::now();
        while start.elapsed() < Duration::from_secs(8) {
            if service.status().unwrap().total == 1 && service.status().unwrap().pending == 0 {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        panic!("감시 후 자동 등록이 완료되지 않음");
    }
}

/// 설치 직전 편집/스캔을 직렬화한다. 다운로드 중이면 종료하지 않고 설치를 거부한다.
pub(crate) fn with_update_backup(app:&tauri::AppHandle, next:&str, install:impl FnOnce()->Result<(),String>)->Result<(),String>{
    let service=app.state::<Library>();
    let _operation=service.core.operation.lock().map_err(|e|e.to_string())?;
    if app.state::<downloads::Downloads>().active.load(std::sync::atomic::Ordering::SeqCst)>0 {return Err("음악 다운로드가 끝난 뒤 업데이트를 설치하세요.".into())}
    let db=service.core.db.lock().map_err(|e|e.to_string())?;
    let pending:i64=db.query_row("SELECT (SELECT COUNT(*) FROM download_blocks WHERE state IN ('queued','queued-playlist','reading','reading-playlist'))+(SELECT COUNT(*) FROM download_items WHERE state IN ('queued','downloading','converting'))",[],|r|r.get(0)).map_err(|e|e.to_string())?;
    if pending>0 {return Err("음악 다운로드가 끝난 뒤 업데이트를 설치하세요.".into())}
    drop(db);
    let root=app.path().app_data_dir().map_err(|e|e.to_string())?;
    if let Some(backup)=crate::profile_safety::prepare(&root,next)? {
        for name in ["cache","images",".hutch-downloads"] { let path=root.join(name);if path.is_dir(){copy_update_tree(&path,&backup.join(name))?;} }
    }
    install()
}
fn copy_update_tree(from:&Path,to:&Path)->Result<(),String>{
    if std::fs::symlink_metadata(from).map_err(|e|e.to_string())?.file_type().is_symlink(){return Err("백업 대상에 링크가 있어 설치를 중단했습니다.".into())}
    std::fs::create_dir_all(to).map_err(|e|e.to_string())?;
    for entry in std::fs::read_dir(from).map_err(|e|e.to_string())?{let entry=entry.map_err(|e|e.to_string())?;let kind=entry.file_type().map_err(|e|e.to_string())?;if kind.is_symlink(){return Err("백업 대상에 링크가 있어 설치를 중단했습니다.".into())}let dst=to.join(entry.file_name());if kind.is_dir(){copy_update_tree(&entry.path(),&dst)?}else{std::fs::copy(entry.path(),&dst).map_err(|e|e.to_string())?;use sha2::{Digest,Sha256};if Sha256::digest(std::fs::read(entry.path()).map_err(|e|e.to_string())?)!=Sha256::digest(std::fs::read(dst).map_err(|e|e.to_string())?){return Err("업데이트 백업 검증 실패".into())}}}Ok(())
}
