//! 앱 전용 yt-dlp만 설치/갱신한다. 시스템 Python·다른 앱의 실행 파일은 변경하지 않는다.
use super::*;
pub(super) fn install_at(root: &Path) -> Result<PathBuf, String> {
    use base64::Engine;
    std::fs::create_dir_all(root).map_err(err)?;
    let target = root.join(format!("yt-dlp-{}.exe", uuid::Uuid::new_v4()));
    let encoded =
        base64::engine::general_purpose::STANDARD.encode(target.to_string_lossy().as_bytes());
    let script = format!(
        "& {{ {} }} -Target ([Text.Encoding]::UTF8.GetString([Convert]::FromBase64String('{encoded}')))",
        include_str!("fetch-yt-dlp.ps1")
    );
    let bytes = script
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect::<Vec<_>>();
    let mut command = std::process::Command::new("powershell.exe");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let out = command
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-EncodedCommand",
            &base64::engine::general_purpose::STANDARD.encode(bytes),
        ])
        .output()
        .map_err(err)?;
    if !out.status.success() {
        return Err(
            "yt-dlp 설치에 실패했습니다. 네트워크를 확인하거나 실행 파일을 선택해 주세요.".into(),
        );
    }
    if !target.is_file() {
        return Err("설치 파일을 찾지 못했습니다.".into());
    }
    Ok(target)
}
pub(super) fn ensure(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let service = app.state::<Library>();
    if let Ok(path) = worker::tool(&service, "yt-dlp") {
        if supports_runtime(&path) {
            return Ok(path);
        }
    }
    let path = install_at(&app.path().app_data_dir().map_err(err)?.join("tools"))?;
    store(&service, &path)?;
    Ok(path)
}
fn store(service: &Library, path: &Path) -> Result<(), String> {
    service.core.db.lock().map_err(err)?.execute("INSERT INTO settings(key,value)VALUES('tool:yt-dlp',?1)ON CONFLICT(key)DO UPDATE SET value=excluded.value",[path.to_string_lossy()]).map_err(err)?;
    Ok(())
}
#[tauri::command]
pub async fn download_update_tool(app: tauri::AppHandle) -> Result<transfer::Settings, String> {
    let handle = app.clone();
    let path=tauri::async_runtime::spawn_blocking(move||{let service=handle.state::<Library>();let reading:bool=service.core.db.lock().map_err(err)?.query_row("SELECT EXISTS(SELECT 1 FROM download_blocks WHERE state IN ('reading','reading-playlist'))",[],|r|r.get(0)).map_err(err)?;if reading||handle.state::<Downloads>().active.load(Ordering::SeqCst)>0{return Err("진행 중인 다운로드가 끝난 후 업데이트해 주세요.".into())}install_at(&handle.path().app_data_dir().map_err(err)?.join("tools"))}).await.map_err(err)??;
    transfer::download_settings(app, None, Some(path.to_string_lossy().into()), None).await
}
fn supports_runtime(program: &Path) -> bool {
    use std::sync::OnceLock;
    static CAPABILITIES: OnceLock<Mutex<HashMap<PathBuf, bool>>> = OnceLock::new();
    let cache = CAPABILITIES.get_or_init(Default::default);
    let cached = cache.lock().ok().and_then(|c| c.get(program).copied());
    cached.unwrap_or_else(|| {
        let mut c = std::process::Command::new(program);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x08000000);
        }
        let supported = c
            .arg("--help")
            .output()
            .is_ok_and(|out| String::from_utf8_lossy(&out.stdout).contains("--js-runtimes"));
        if let Ok(mut c) = cache.lock() {
            c.insert(program.into(), supported);
        }
        supported
    })
}
pub(super) fn configure_runtime(
    service: &Library,
    command: &mut std::process::Command,
    program: &Path,
) {
    if supports_runtime(program) {
        if let Ok(node) = worker::tool(service, "node") {
            command.args(["--js-runtimes", &format!("node:{}", node.to_string_lossy())]);
        }
    }
}
