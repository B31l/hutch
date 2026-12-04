# 임시 DB로 검증 창만 실행한다. 실행 중인 개발/실사용 앱은 종료하지 않는다.
$ErrorActionPreference = 'Stop'
$project = Split-Path $PSScriptRoot -Parent
Push-Location $project
try {
  cargo build --locked --manifest-path src-tauri/Cargo.toml --example editor_smoke
  if ($LASTEXITCODE -ne 0) { throw '검증 실행 파일 빌드 실패' }
  $manifestTool = Get-ChildItem 'C:\Program Files (x86)\Windows Kits\10\bin\*\x64\mt.exe' | Sort-Object FullName -Descending | Select-Object -First 1
  if (!$manifestTool) { throw 'Windows SDK의 mt.exe가 필요합니다.' }
  $executable = Join-Path $project 'src-tauri\target\debug\examples\editor_smoke.exe'
  & $manifestTool.FullName -nologo -manifest (Join-Path $project 'src-tauri\examples\editor_smoke.manifest') "-outputresource:$executable;#1"
  if ($LASTEXITCODE -ne 0) { throw '검증 매니페스트 적용 실패' }
  $qaRoot = Join-Path ([IO.Path]::GetTempPath()) ('hutch-editor-native-' + [guid]::NewGuid())
  & $executable $qaRoot
  if ($LASTEXITCODE -ne 0) { throw "창 동작 검증 실패: $qaRoot" }
  Get-Content -LiteralPath (Join-Path $qaRoot 'native-results.json')
} finally { Pop-Location }
