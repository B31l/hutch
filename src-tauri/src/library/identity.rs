//! 파일 경로와 별개인 운영체제 파일 ID. 같은 볼륨에서 이름·위치를 바꿔도 유지된다.
use std::{fs::File, path::Path};
#[cfg(windows)]
pub fn file_id(path: &Path) -> Result<String, String> {
    use std::os::windows::io::AsRawHandle;
    #[repr(C)]
    #[derive(Default)]
    struct Info {
        attributes: u32,
        creation: [u32; 2],
        access: [u32; 2],
        write: [u32; 2],
        volume: u32,
        size_high: u32,
        size_low: u32,
        links: u32,
        index_high: u32,
        index_low: u32,
    }
    #[link(name = "Kernel32")]
    unsafe extern "system" {
        fn GetFileInformationByHandle(handle: *mut std::ffi::c_void, info: *mut Info) -> i32;
    }
    let file = File::open(path).map_err(|e| e.to_string())?;
    let mut info = Info::default();
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    Ok(format!(
        "{}:{}:{}:{}:{}",
        info.volume, info.index_high, info.index_low, info.creation[1], info.creation[0]
    ))
}
#[cfg(unix)]
pub fn file_id(path: &Path) -> Result<String, String> {
    use std::os::unix::fs::MetadataExt;
    let m = File::open(path)
        .and_then(|f| f.metadata())
        .map_err(|e| e.to_string())?;
    Ok(format!("{}:{}", m.dev(), m.ino()))
}
#[cfg(not(any(windows, unix)))]
pub fn file_id(path: &Path) -> Result<String, String> {
    Ok(path.to_string_lossy().into())
}
