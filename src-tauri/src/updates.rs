//! GitHub의 서명된 설치본만 받는다. 설치 직전 쓰기를 잠그고 SQLite 백업을 검증한다.
use serde::Serialize;
use std::sync::{atomic::{AtomicBool, Ordering}, Mutex};
use tauri::{Emitter, Manager};
use tauri_plugin_updater::{Update, UpdaterExt};
pub const ENDPOINT: &str = "https://github.com/B31l/hutch/releases/latest/download/latest.json";
static INSTALLING: AtomicBool = AtomicBool::new(false);
pub fn ensure_writable() -> Result<(), String> {
    if INSTALLING.load(Ordering::SeqCst) { Err("업데이트 설치 준비 중입니다. 잠시 후 다시 시도하세요.".into()) } else { Ok(()) }
}
#[derive(Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    current: String, latest: Option<String>, lts: Option<String>, notes: String,
    phase: String, downloaded: u64, total: Option<u64>, error: Option<String>, enabled: bool,
}
#[derive(Default)]
pub struct Updates { status: Mutex<Status>, pending: Mutex<Option<Update>>, busy: AtomicBool }
fn err(e: impl std::fmt::Display) -> String { e.to_string() }
fn enabled(app: &tauri::AppHandle) -> bool { !cfg!(debug_assertions) && app.config().identifier == "com.hutch.app" }
fn change(app: &tauri::AppHandle, f: impl FnOnce(&mut Status)) {
    if let Ok(mut state) = app.state::<Updates>().status.lock() { f(&mut state); let _=app.emit("hutch-update-state", state.clone()); }
}
pub fn initialize(app: &tauri::AppHandle) {
    change(app, |s| { s.current=app.config().version.clone().unwrap_or_default();s.enabled=enabled(app);s.phase=if s.enabled{"idle"}else{"disabled"}.into(); });
    if enabled(app) { let handle=app.clone();tauri::async_runtime::spawn(async move { let _=update_check(handle).await; }); }
}
#[tauri::command]
pub fn update_status(app: tauri::AppHandle) -> Result<Status,String> { app.state::<Updates>().status.lock().map(|s|s.clone()).map_err(err) }
struct Busy<'a>(&'a AtomicBool);
impl Drop for Busy<'_> { fn drop(&mut self) { self.0.store(false,Ordering::SeqCst); } }
#[tauri::command]
pub async fn update_check(app: tauri::AppHandle) -> Result<Status,String> {
    let state=app.state::<Updates>();
    if !enabled(&app) || state.busy.swap(true,Ordering::SeqCst) { return update_status(app.clone()); }
    let _busy=Busy(&state.busy);
    change(&app,|s|{s.phase="checking".into();s.error=None;});
    let result=async {
        // 404는 최초 릴리스 전 상태다. 정상 네트워크 오류와 구분한다.
        let response=reqwest::Client::builder().timeout(std::time::Duration::from_secs(20)).build().map_err(err)?
            .get(ENDPOINT).header("User-Agent","HUTCH-Updater").send().await.map_err(err)?;
        if response.status()==reqwest::StatusCode::NOT_FOUND { return Ok((None,None)); }
        let response=response.error_for_status().map_err(err)?;
        if response.content_length().is_some_and(|n|n>256*1024){return Err("업데이트 정보가 너무 큽니다.".into())}
        let json:serde_json::Value=response.json().await.map_err(err)?;
        let lts=json.get("ltsVersion").and_then(|v|v.as_str()).filter(|v|valid_version(v)).map(String::from);
        let update=app.updater_builder().timeout(std::time::Duration::from_secs(20)).build().map_err(err)?.check().await.map_err(err)?;
        if let Some(ref update)=update { validate_asset(update.download_url.as_str())?; }
        Ok::<_,String>((update,lts))
    }.await;
    match result {
        Ok((update,lts))=>{
            let latest=update.as_ref().map(|u|u.version.clone());let notes=update.as_ref().and_then(|u|u.body.clone()).unwrap_or_default();
            *state.pending.lock().map_err(err)?=update;
            change(&app,|s|{s.phase=if latest.is_some(){"available"}else{"current"}.into();s.latest=latest;s.lts=lts;s.notes=notes;});
        },
        Err(error)=>change(&app,|s|{s.phase="error".into();s.error=Some(format!("업데이트 확인 실패: {error}"));}),
    }
    update_status(app.clone())
}
fn valid_version(v:&str)->bool { let p=v.split('.').collect::<Vec<_>>();p.len()==3&&p.iter().all(|v|!v.is_empty()&&v.bytes().all(|b|b.is_ascii_digit())) }
fn validate_asset(text:&str)->Result<(),String> {
    let url=tauri::Url::parse(text).map_err(err)?;
    if url.scheme()!="https" || url.host_str()!=Some("github.com") || !url.username().is_empty() || url.password().is_some() || !url.path().starts_with("/B31l/hutch/releases/download/") || !url.path().ends_with("-setup.exe") {return Err("허용되지 않은 업데이트 파일입니다.".into())} Ok(())
}
#[tauri::command]
pub async fn update_install(app:tauri::AppHandle)->Result<(),String> {
    if !enabled(&app){return Err("개발·검증 앱에서는 실사용 업데이트를 설치하지 않습니다.".into())}
    let state=app.state::<Updates>();
    if state.busy.swap(true,Ordering::SeqCst){return Err("업데이트 작업 중입니다.".into())}
    let _busy=Busy(&state.busy);
    let result=async {
        let update=state.pending.lock().map_err(err)?.clone().ok_or("새 버전을 먼저 확인하세요.")?;
        validate_asset(update.download_url.as_str())?;
        change(&app,|s|{s.phase="downloading".into();s.downloaded=0;s.total=None;s.error=None;});
        let mut received=0u64;let mut last=std::time::Instant::now();
        let bytes=update.download(|n,total|{received+=n as u64;if last.elapsed().as_millis()>100 {change(&app,|s|{s.downloaded=received;s.total=total;});last=std::time::Instant::now();}},||{}).await.map_err(err)?;
        change(&app,|s|{s.phase="preparing".into();s.downloaded=received;s.total=Some(received);});
        let handle=app.clone();
        tauri::async_runtime::spawn_blocking(move|| {
            INSTALLING.store(true,Ordering::SeqCst);
            let _installing=Busy(&INSTALLING);
            let outcome=crate::library::with_update_backup(&handle,&update.version,||update.install(bytes).map_err(err));
            INSTALLING.store(false,Ordering::SeqCst);outcome
        }).await.map_err(err)??;
        Ok::<_,String>(())
    }.await;
    if let Err(ref e)=result {change(&app,|s|{s.phase="error".into();s.error=Some(e.clone());});}
    result
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn accepts_only_our_https_installers(){assert!(validate_asset("https://github.com/B31l/hutch/releases/download/v0.1.1/HUTCH_0.1.1_x64-setup.exe").is_ok());for u in ["http://github.com/B31l/hutch/releases/download/v1/x-setup.exe","https://github.com/other/repo/releases/download/v1/x-setup.exe","https://github.com.evil.org/B31l/hutch/releases/download/v1/x-setup.exe","file:///tmp/setup.exe"]{assert!(validate_asset(u).is_err());}}
    #[test] fn lts_is_an_explicit_version(){assert!(valid_version("0.1.1"));for v in ["latest","0.1","0.1.1-beta","1..1"]{assert!(!valid_version(v));}}
}
