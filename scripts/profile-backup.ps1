param([Parameter(Mandatory=$true)][ValidateSet('backup','restore')][string]$Action,[ValidateSet('development','production','verification')][string]$Profile='production',[string]$Snapshot)
$ErrorActionPreference='Stop'
$ids=@{development='com.hutch.app.dev';production='com.hutch.app';verification='com.hutch.verification'}
$identifier=$ids[$Profile];$userRoot=[Environment]::GetFolderPath('UserProfile')
$profileRoot=Join-Path $userRoot "AppData/Roaming/$identifier";$webviewRoot=Join-Path $userRoot "AppData/Local/$identifier"
$binary=if($Profile -eq 'production'){'hutch-app'}elseif($Profile -eq 'verification'){'hutch-verification'}else{'hutch'}
if(Get-Process -Name $binary -ErrorAction SilentlyContinue){throw "백업 대상 $Profile 앱을 종료하세요. 개발 앱과 실사용 앱의 데이터는 별도입니다."}
if(!$Snapshot){if($Action -eq 'restore'){throw '복원할 백업 폴더를 지정하세요.'};$Snapshot=Join-Path (Join-Path $PSScriptRoot '..') ('local-backups/'+$Profile+'-'+(Get-Date -Format 'yyyyMMdd-HHmmss')+'-'+[guid]::NewGuid().ToString('N').Substring(0,8))}
$snapshotRoot=[IO.Path]::GetFullPath($Snapshot)
foreach($targetRoot in @($profileRoot,$webviewRoot)){if($snapshotRoot.Equals($targetRoot,[StringComparison]::OrdinalIgnoreCase)-or $snapshotRoot.StartsWith($targetRoot+[IO.Path]::DirectorySeparatorChar,[StringComparison]::OrdinalIgnoreCase)-or $targetRoot.StartsWith($snapshotRoot+[IO.Path]::DirectorySeparatorChar,[StringComparison]::OrdinalIgnoreCase)){throw '백업 위치는 앱 데이터 폴더와 분리하세요.'}}
. "$PSScriptRoot/profile-backup-core.ps1"
if($Action -eq 'backup'){
 if(!(Test-Path -LiteralPath (Join-Path $profileRoot 'hutch.db'))){throw '아직 생성된 앱 DB가 없습니다.'}
 if(Test-Path -LiteralPath $snapshotRoot){throw '새 백업 폴더를 지정하세요.'}
 $pending=$snapshotRoot+'.pending-'+[guid]::NewGuid().ToString('N');New-Item -ItemType Directory -Force -Path $pending|Out-Null
 New-HutchSnapshot -Root $profileRoot -Destination (Join-Path $pending 'profile') -Identifier $identifier
 $hasWebview=Test-Path -LiteralPath $webviewRoot
 if($hasWebview){New-HutchSnapshot -Root $webviewRoot -Destination (Join-Path $pending 'webview') -Identifier ($identifier+'.webview') -RequireDatabase $false}
 @{format=1;identifier=$identifier;webview=$hasWebview}|ConvertTo-Json|Set-Content -LiteralPath (Join-Path $pending 'bundle.json') -Encoding UTF8
 Move-Item -LiteralPath $pending -Destination $snapshotRoot
 Write-Output "백업 완료: $snapshotRoot"
}else{
 $bundle=Get-Content -LiteralPath (Join-Path $snapshotRoot 'bundle.json') -Raw -Encoding UTF8|ConvertFrom-Json
 if($bundle.format -ne 1 -or $bundle.identifier -ne $identifier){throw '다른 환경의 백업입니다.'}
 $pairs=@(@{root=$profileRoot;source=(Join-Path $snapshotRoot 'profile');id=$identifier;db=$true})
 if($bundle.webview){$pairs+=@{root=$webviewRoot;source=(Join-Path $snapshotRoot 'webview');id=($identifier+'.webview');db=$false}}
 # 두 저장소를 모두 검증·준비한 뒤 교체한다. 실패하면 앞서 옮긴 저장소도 되돌린다.
 foreach($pair in $pairs){$data=Test-HutchSnapshot -Source $pair.source -Identifier $pair.id -RequireDatabase $pair.db;$pair.staged=$pair.root+'.restoring-'+[guid]::NewGuid().ToString('N');Copy-Item -LiteralPath $data -Destination $pair.staged -Recurse;$manifest=Get-Content -LiteralPath (Join-Path $pair.source 'manifest.json') -Raw | ConvertFrom-Json;foreach($entry in $manifest.files){if((Get-HutchFileHash -LiteralPath (Join-Path $pair.staged $entry.path) -Algorithm SHA256).Hash -ne $entry.sha256){throw '복원 준비 중 사본이 변경되었습니다. 현재 데이터를 보존합니다.'}};$pair.preserved=$pair.root+'.before-restore-'+[guid]::NewGuid().ToString('N')}
 $moved=@();try{foreach($pair in $pairs){if(Test-Path -LiteralPath $pair.root){Move-Item -LiteralPath $pair.root -Destination $pair.preserved};$moved+=,$pair;Move-Item -LiteralPath $pair.staged -Destination $pair.root}}
 catch{foreach($pair in @($moved|Sort-Object {$moved.IndexOf($_)} -Descending)){if(Test-Path -LiteralPath $pair.root){Move-Item -LiteralPath $pair.root -Destination ($pair.root+'.failed-restore-'+[guid]::NewGuid().ToString('N'))};if(Test-Path -LiteralPath $pair.preserved){Move-Item -LiteralPath $pair.preserved -Destination $pair.root}};throw}
 Write-Output '복원 완료. 복원 전 데이터도 .before-restore 폴더에 보존했습니다.'
}
