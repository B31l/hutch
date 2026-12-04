//! 버전이 달라지면 DB를 열어 수정하기 전에 일관된 사본을 남긴다. 음악 폴더는 건드리지 않는다.
use rusqlite::{Connection, DatabaseName, OpenFlags};
use std::{
    io::Write,
    path::{Path, PathBuf},
};
#[derive(serde::Serialize, serde::Deserialize)]
struct Version {
    version: String,
}
fn error(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn version(text: &str) -> Result<(u64, u64, u64), String> {
    let values = text
        .split('.')
        .map(|v| v.parse::<u64>().map_err(error))
        .collect::<Result<Vec<_>, _>>()?;
    if values.len() != 3 {
        return Err("버전 형식이 올바르지 않습니다.".into());
    }
    Ok((values[0], values[1], values[2]))
}
pub fn prepare(root: &Path, current: &str) -> Result<Option<PathBuf>, String> {
    let current_version = version(current)?;
    let marker = root.join("profile-version.json");
    let previous = if marker.exists() {
        Some(
            serde_json::from_slice::<Version>(&std::fs::read(&marker).map_err(error)?)
                .map_err(error)?
                .version,
        )
    } else {
        None
    };
    if let Some(previous) = &previous {
        if version(previous)? > current_version {
            return Err(format!(
                "이 데이터는 {previous}에서 사용했습니다. 더 이전 버전 {current}으로 열지 않습니다."
            ));
        }
        if previous == current {
            return Ok(None);
        }
    }
    let path = root.join("hutch.db");
    if !path.exists() {
        return Ok(None);
    }
    let source =
        Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(error)?;
    let check: String = source
        .query_row("PRAGMA quick_check", [], |r| r.get(0))
        .map_err(error)?;
    if check != "ok" {
        return Err("DB 검사에 실패했습니다. 기존 데이터를 변경하지 않습니다.".into());
    }
    let name = format!("before-{}-{}", current, uuid::Uuid::new_v4());
    let destination = root.join("backups").join(name);
    std::fs::create_dir_all(&destination).map_err(error)?;
    let pending = destination.join("hutch.db.pending");
    source
        .backup(DatabaseName::Main, &pending, None)
        .map_err(error)?;
    let copy =
        Connection::open_with_flags(&pending, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(error)?;
    let check: String = copy
        .query_row("PRAGMA quick_check", [], |r| r.get(0))
        .map_err(error)?;
    if check != "ok" {
        return Err("DB 백업 검증에 실패했습니다. 앱을 시작하지 않습니다.".into());
    }
    drop(copy);
    drop(source);
    std::fs::rename(&pending, destination.join("hutch.db")).map_err(error)?;
    for name in ["profile-version.json", "player-window.json"] {
        let file = root.join(name);
        if file.is_file() {
            std::fs::copy(file, destination.join(name)).map_err(error)?;
        }
    }
    std::fs::write(
        destination.join("backup.json"),
        serde_json::to_vec_pretty(
            &serde_json::json!({"format":1,"from":previous,"to":current,"kind":"sqlite-startup"}),
        )
        .map_err(error)?,
    )
    .map_err(error)?;
    Ok(Some(destination))
}
pub fn commit(root: &Path, current: &str) -> Result<(), String> {
    let pending = root.join("profile-version.pending");
    let mut file = std::fs::File::create(&pending).map_err(error)?;
    file.write_all(
        &serde_json::to_vec(&Version {
            version: current.into(),
        })
        .map_err(error)?,
    )
    .map_err(error)?;
    file.sync_all().map_err(error)?;
    drop(file);
    std::fs::rename(pending, root.join("profile-version.json")).map_err(error)
}

/// 별도 DB라도 같은 음악 폴더를 편집하면 서로 영향을 준다. 연결 시 중첩 폴더도 거부한다.
pub fn ensure_distinct_library(
    profile: &Path,
    identifier: &str,
    selected: &Path,
) -> Result<(), String> {
    use rusqlite::OptionalExtension;
    let other = match identifier {
        "com.hutch.app.dev" => "com.hutch.app",
        "com.hutch.app" => "com.hutch.app.dev",
        _ => return Ok(()),
    };
    let parent = profile
        .parent()
        .ok_or("앱 데이터 경로를 확인하지 못했습니다.")?;
    let path = parent.join(other).join("hutch.db");
    if !path.exists() {
        return Ok(());
    }
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(error)?;
    let folder: Option<String> = db
        .query_row(
            "SELECT value FROM settings WHERE key='music_root'",
            [],
            |r| r.get(0),
        )
        .optional()
        .map_err(error)?;
    if let Some(folder) = folder {
        if let Ok(other) = Path::new(&folder).canonicalize() {
            if overlaps(&selected.canonicalize().map_err(error)?, &other) {
                return Err("개발용과 실사용 음악 폴더는 분리해 주세요. 다른 환경에서 연결한 폴더와 겹칩니다.".into());
            }
        }
    }
    Ok(())
}
fn overlaps(a: &Path, b: &Path) -> bool {
    let a = a.to_string_lossy().to_lowercase();
    let b = b.to_string_lossy().to_lowercase();
    let separator = std::path::MAIN_SEPARATOR;
    a == b
        || a.starts_with(&(b.clone() + &separator.to_string()))
        || b.starts_with(&(a + &separator.to_string()))
}
#[cfg(test)]
mod tests {
    use super::*;
    fn root() -> PathBuf {
        let p = std::env::temp_dir().join(format!("hutch-profile-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&p).unwrap();
        p
    }
    #[test]
    fn upgrade_snapshot_contains_wal_and_image_data() {
        let root = root();
        let source = Connection::open(root.join("hutch.db")).unwrap();
        source.execute_batch("PRAGMA journal_mode=WAL;CREATE TABLE covers(id TEXT,data BLOB);INSERT INTO covers VALUES('cover',X'010203');").unwrap();
        commit(&root, "0.1.0").unwrap();
        let saved = prepare(&root, "0.1.1").unwrap().unwrap();
        let copy = Connection::open(saved.join("hutch.db")).unwrap();
        assert_eq!(
            copy.query_row("SELECT data FROM covers", [], |r| r.get::<_, Vec<u8>>(0))
                .unwrap(),
            vec![1, 2, 3]
        );
        assert_eq!(
            source
                .query_row("SELECT count(*) FROM covers", [], |r| r.get::<_, u32>(0))
                .unwrap(),
            1
        );
        drop(copy);
        drop(source);
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn same_version_skips_and_downgrade_is_blocked() {
        let root = root();
        commit(&root, "0.2.0").unwrap();
        assert!(prepare(&root, "0.2.0").unwrap().is_none());
        assert!(prepare(&root, "0.1.9").is_err());
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn invalid_database_is_not_overwritten() {
        let root = root();
        let path = root.join("hutch.db");
        std::fs::write(&path, b"invalid database").unwrap();
        assert!(prepare(&root, "0.1.0").is_err());
        assert_eq!(std::fs::read(path).unwrap(), b"invalid database");
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn rejects_shared_music_folders_without_changing_other_profile() {
        let root = root();
        let dev = root.join("com.hutch.app.dev");
        let production = root.join("com.hutch.app");
        std::fs::create_dir_all(&dev).unwrap();
        std::fs::create_dir_all(&production).unwrap();
        let music = root.join("music");
        std::fs::create_dir_all(music.join("album")).unwrap();
        let db = Connection::open(production.join("hutch.db")).unwrap();
        db.execute_batch("CREATE TABLE settings(key TEXT PRIMARY KEY,value TEXT);")
            .unwrap();
        db.execute(
            "INSERT INTO settings VALUES('music_root',?1)",
            [music.to_str().unwrap()],
        )
        .unwrap();
        assert!(ensure_distinct_library(&dev, "com.hutch.app.dev", &music).is_err());
        assert!(ensure_distinct_library(&dev, "com.hutch.app.dev", &music.join("album")).is_err());
        let separate = root.join("test-music");
        std::fs::create_dir(&separate).unwrap();
        assert!(ensure_distinct_library(&dev, "com.hutch.app.dev", &separate).is_ok());
        drop(db);
        std::fs::remove_dir_all(root).unwrap();
    }
}
