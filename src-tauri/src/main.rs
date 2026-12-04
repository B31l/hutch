//! Windows 실행 파일의 시작점. 실제 앱 구성은 lib.rs에 맡긴다.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    hutch_lib::run();
}
