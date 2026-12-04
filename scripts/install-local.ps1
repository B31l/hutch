param([string]$Installer,[switch]$Verification)
$ErrorActionPreference='Stop';. "$PSScriptRoot/profile-backup-core.ps1";$root=[IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'));$variant=if($Verification){'verification'}else{'production'}
if(!$Installer){$manifestFile=Get-ChildItem -LiteralPath (Join-Path $root "local-builds/$variant") -Filter 'local-release.json' -Recurse|Sort-Object LastWriteTime -Descending|Select-Object -First 1;if(!$manifestFile){throw '먼저 yarn local:build로 설치본을 만드세요.'};$manifestPath=$manifestFile.FullName}else{$Installer=(Resolve-Path -LiteralPath $Installer).Path;$manifestPath=Join-Path ([IO.Path]::GetDirectoryName($Installer)) 'local-release.json'}
$manifest=Get-Content -LiteralPath $manifestPath -Raw -Encoding UTF8|ConvertFrom-Json;$id=if($Verification){'com.hutch.verification'}else{'com.hutch.app'};$binary=if($Verification){'hutch-verification'}else{'hutch-app'};$product=if($Verification){'HUTCH Verification'}else{'HUTCH'}
if($manifest.format -ne 1 -or $manifest.identifier -ne $id){throw '올바른 환경의 설치본을 선택하세요.'}
$Installer=Join-Path ([IO.Path]::GetDirectoryName($manifestPath)) $manifest.installer
if((Get-HutchFileHash -LiteralPath $Installer -Algorithm SHA256).Hash.ToLowerInvariant() -ne $manifest.sha256){throw '설치 파일 체크섬이 다릅니다.'}
if(Get-Process -Name $binary -ErrorAction SilentlyContinue){throw '실사용 앱을 종료한 뒤 설치하세요. 개발 앱은 계속 사용해도 됩니다.'}
$installed=Get-ItemProperty -LiteralPath "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\$product" -ErrorAction SilentlyContinue
if($installed.DisplayVersion -and [version]$manifest.version -lt [version]$installed.DisplayVersion){throw '이전 버전으로 덮어 설치하지 않습니다. 문제가 생기면 백업과 함께 복구하세요.'}
$profile=if($Verification){'verification'}else{'production'};$data=Join-Path ([Environment]::GetFolderPath('UserProfile')) "AppData/Roaming/$id"
if(Test-Path -LiteralPath (Join-Path $data 'hutch.db')){& "$PSScriptRoot/profile-backup.ps1" -Action backup -Profile $profile}
$directory=if($installed.InstallLocation){([string]$installed.InstallLocation).Trim('"')}else{Join-Path ([Environment]::GetFolderPath('UserProfile')) "AppData/Local/$product"}
$flags='/P';if($installed.DisplayVersion){$flags+=' /UPDATE'};if($Verification){$flags+=' /NS'};$process=Start-Process -FilePath $Installer -ArgumentList ($flags+' /D='+$directory) -Wait -PassThru -WindowStyle Hidden
if($process.ExitCode -ne 0){throw "설치 실패: $($process.ExitCode). 이전 데이터와 백업은 보존했습니다."}
Write-Output "설치 완료: $directory"
