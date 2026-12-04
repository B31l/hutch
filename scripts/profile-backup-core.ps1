# Windows PowerShell와 PowerShell 7에서 같은 SHA-256 구현을 사용한다.
function Get-HutchFileHash([Parameter(Mandatory=$true)][string]$LiteralPath,[string]$Algorithm='SHA256'){
    if($Algorithm -ne 'SHA256'){throw 'SHA256만 지원합니다.'}
    $stream=[IO.File]::OpenRead($LiteralPath);$hash=[Security.Cryptography.SHA256]::Create()
    try{[pscustomobject]@{Hash=([BitConverter]::ToString($hash.ComputeHash($stream))).Replace('-','')}}finally{$stream.Dispose();$hash.Dispose()}
}
# 음악 라이브러리의 외부 경로는 따라가지 않는다. 프로필 내부 다운로드 초안은 보존한다.
function Get-HutchSnapshotFiles([string]$Root) {
    $rootItem = Get-Item -LiteralPath $Root
    if ($rootItem.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw '링크 폴더는 백업하지 않습니다.' }
    $items = @(Get-ChildItem -LiteralPath $Root -Force -Recurse)
    if ($items | Where-Object { $_.Attributes -band [IO.FileAttributes]::ReparsePoint }) { throw '프로필 안의 링크를 제거하거나 별도 보관하세요.' }
    return @($items | Where-Object { -not $_.PSIsContainer })
}
function New-HutchSnapshot([string]$Root,[string]$Destination,[string]$Identifier,[bool]$RequireDatabase=$true) {
    if (Test-Path -LiteralPath $Destination) { throw '새 백업 폴더를 지정하세요. 기존 백업은 덮어쓰지 않습니다.' }
    $files = Get-HutchSnapshotFiles $Root
    if ($RequireDatabase -and -not (Test-Path -LiteralPath (Join-Path $Root 'hutch.db'))) { throw '프로필 DB가 없습니다.' }
    $pending = $Destination + '.pending-' + [guid]::NewGuid().ToString('N')
    New-Item -ItemType Directory -Path (Join-Path $pending 'data') | Out-Null
    $entries = @()
    foreach ($file in $files) {
        $relative = $file.FullName.Substring($Root.TrimEnd('\','/').Length + 1)
        # 재설치 가능한 도구와 누적된 백업/복구 사본은 중복 저장하지 않는다.
        if ($relative -match '^(tools|backups)[\\/]' -or $relative -match '^restore-pending.json$') { continue }
        $target = Join-Path (Join-Path $pending 'data') $relative
        New-Item -ItemType Directory -Force -Path ([IO.Path]::GetDirectoryName($target)) | Out-Null
        $before = (Get-HutchFileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash
        Copy-Item -LiteralPath $file.FullName -Destination $target
        $after = (Get-HutchFileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash
        $copied = (Get-HutchFileHash -LiteralPath $target -Algorithm SHA256).Hash
        if ($before -ne $after -or $before -ne $copied) { throw '백업 중 데이터가 변경되었습니다. 앱을 종료하고 다시 실행하세요.' }
        $entries += @{path=$relative;sha256=$copied}
    }
    @{format=1;identifier=$Identifier;createdUtc=[DateTime]::UtcNow.ToString('o');files=@($entries)} | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath (Join-Path $pending 'manifest.json') -Encoding UTF8
    Move-Item -LiteralPath $pending -Destination $Destination
}
function Test-HutchSnapshot([string]$Source,[string]$Identifier,[bool]$RequireDatabase=$true) {
    $manifest = Get-Content -LiteralPath (Join-Path $Source 'manifest.json') -Raw | ConvertFrom-Json
    if ($manifest.format -ne 1 -or $manifest.identifier -ne $Identifier) { throw '다른 환경 또는 지원하지 않는 백업입니다.' }
    $dataRoot = [IO.Path]::GetFullPath((Join-Path $Source 'data'))
    $files = @(Get-HutchSnapshotFiles $dataRoot)
    if ($files.Count -ne @($manifest.files).Count -or ($RequireDatabase -and -not ($manifest.files | Where-Object { $_.path -eq 'hutch.db' }))) { throw '백업 파일 목록이 일치하지 않습니다.' }
    $seen = @{}
    foreach ($entry in $manifest.files) {
        $path = [IO.Path]::GetFullPath((Join-Path $dataRoot $entry.path))
        if (-not $path.StartsWith($dataRoot + [IO.Path]::DirectorySeparatorChar,[StringComparison]::OrdinalIgnoreCase) -or $seen.ContainsKey($path)) { throw '잘못된 백업 경로입니다.' }
        $seen[$path] = $true
        if ((Get-HutchFileHash -LiteralPath $path -Algorithm SHA256).Hash -ne $(if($entry.sha256){$entry.sha256}else{$entry.hash})) { throw '백업 내용이 손상되었습니다. 현재 데이터는 변경하지 않았습니다.' }
    }
    return $dataRoot
}
function Restore-HutchSnapshot([string]$Root,[string]$Source,[string]$Identifier,[bool]$RequireDatabase=$true,[switch]$RestorePreferences) {
    $dataRoot = Test-HutchSnapshot -Source $Source -Identifier $Identifier -RequireDatabase $RequireDatabase
    $staged = $Root + '.restoring-' + [guid]::NewGuid().ToString('N')
    Copy-Item -LiteralPath $dataRoot -Destination $staged -Recurse
    $manifest = Get-Content -LiteralPath (Join-Path $Source 'manifest.json') -Raw | ConvertFrom-Json
    foreach ($entry in $manifest.files) {
        if ((Get-HutchFileHash -LiteralPath (Join-Path $staged $entry.path) -Algorithm SHA256).Hash -ne $(if($entry.sha256){$entry.sha256}else{$entry.hash})) { throw '복원 준비 중 사본이 변경되었습니다. 현재 데이터를 보존합니다.' }
    }
    if ($RestorePreferences) {
        $preferences = Join-Path $staged 'preferences.json'
        $value = Get-Content -LiteralPath $preferences -Raw | ConvertFrom-Json
        foreach ($property in $value.PSObject.Properties) {
            if (-not $property.Name.StartsWith('hutch') -or $property.Value -isnot [string]) { throw '잘못된 환경설정 사본입니다.' }
        }
        Copy-Item -LiteralPath $preferences -Destination (Join-Path $staged 'restored-preferences.json')
    }
    $preserved = $Root + '.before-restore-' + [DateTime]::UtcNow.ToString('yyyyMMddHHmmss') + '-' + [guid]::NewGuid().ToString('N')
    if (Test-Path -LiteralPath $Root) {
        $rootItem = Get-Item -LiteralPath $Root
        if ($rootItem.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw '링크 폴더로 복원할 수 없습니다.' }
        Move-Item -LiteralPath $Root -Destination $preserved
    }
    try { Move-Item -LiteralPath $staged -Destination $Root }
    catch { if (Test-Path -LiteralPath $preserved) { Move-Item -LiteralPath $preserved -Destination $Root }; throw }
    Write-Output "복원 완료. 복원 전 데이터: $preserved"
}
