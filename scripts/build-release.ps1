param([switch]$SkipTests)
$ErrorActionPreference='Stop'
$root=[IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
$key=Join-Path $root '.secrets/updater.key'
if(!(Test-Path -LiteralPath $key)){throw '업데이트 서명키가 없습니다. 기존 서명키를 복원하세요. 새 키로 교체하면 설치된 앱이 업데이트를 거부합니다.'}
$oldKey=$env:TAURI_SIGNING_PRIVATE_KEY;$oldPassword=$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD
try{
 $env:TAURI_SIGNING_PRIVATE_KEY=$key;$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD=''
 & "$PSScriptRoot/build-local.ps1" -SkipTests:$SkipTests
 if($LASTEXITCODE -and $LASTEXITCODE -ne 0){throw '서명 빌드 실패'}
 $config=Get-Content (Join-Path $root 'src-tauri/tauri.conf.json') -Raw -Encoding UTF8|ConvertFrom-Json
 $dest=Join-Path $root ('local-builds/production/'+$config.version)
 $manifest=Get-Content (Join-Path $dest 'local-release.json') -Raw -Encoding UTF8|ConvertFrom-Json
 $installer=Join-Path $dest $manifest.installer
 if(!(Test-Path -LiteralPath ($installer+'.sig'))){throw '서명 파일이 없습니다. 빌드 결과를 확인하세요.'}
 Write-Output "서명된 릴리스 준비: $dest"
}finally{$env:TAURI_SIGNING_PRIVATE_KEY=$oldKey;$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD=$oldPassword}
