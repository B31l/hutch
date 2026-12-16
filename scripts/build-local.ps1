param([switch]$SkipTests,[switch]$Verification,[string]$Version)
$ErrorActionPreference='Stop';. "$PSScriptRoot/profile-backup-core.ps1";$root=[IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'));Push-Location $root
try{
 $config=Get-Content src-tauri/tauri.conf.json -Raw -Encoding UTF8|ConvertFrom-Json;$package=Get-Content package.json -Raw -Encoding UTF8|ConvertFrom-Json
 $cargo=(Select-String -Path src-tauri/Cargo.toml -Pattern '^version = "([^"]+)"').Matches[0].Groups[1].Value
 if($config.version -ne $package.version -or $config.version -ne $cargo){throw 'package.json, Cargo.toml, tauri.conf.json의 버전을 맞추세요.'}
 $selected=if($Verification -and $Version){$Version}else{$config.version}
 if($selected -notmatch '^[0-9]+[.][0-9]+[.][0-9]+$'){throw '0.1.0과 같은 버전을 지정하세요.'}
 $variant=if($Verification){'verification'}else{'production'};$destination=Join-Path $root "local-builds/$variant/$selected"
 if(Test-Path -LiteralPath (Join-Path $destination 'local-release.json')){throw '완료된 설치본이 있습니다. 다음 버전으로 빌드하세요.'}
 if(!$SkipTests){& yarn.cmd run check;if($LASTEXITCODE -ne 0){throw 'TypeScript 검사 실패'};& yarn.cmd run test:rust;if($LASTEXITCODE -ne 0){throw 'Rust 검사 실패'}}
 $args=@('node_modules/@tauri-apps/cli/tauri.js','build','--bundles','nsis','--ci')
 if($Verification){$qa=Get-Content src-tauri/tauri.qa.conf.json -Raw -Encoding UTF8|ConvertFrom-Json;$qa|Add-Member -NotePropertyName version -NotePropertyValue $selected -Force;$temp=Join-Path $env:TEMP ('hutch-qa-'+[guid]::NewGuid().ToString('N')+'.json');[IO.File]::WriteAllText($temp,($qa|ConvertTo-Json -Depth 10),(New-Object Text.UTF8Encoding($false)));$args+=@('--config',$temp)}
 & node @args;if($LASTEXITCODE -ne 0){throw '설치본 빌드 실패'}
 $target=if($env:CARGO_TARGET_DIR){[IO.Path]::GetFullPath($env:CARGO_TARGET_DIR)}else{Join-Path $root 'src-tauri/target'}
 $pattern=if($Verification){"HUTCH Verification_$selected*setup.exe"}else{"HUTCH_$selected*setup.exe"}
 $installer=Get-ChildItem -LiteralPath (Join-Path $target 'release/bundle/nsis') -Filter $pattern|Sort-Object LastWriteTime -Descending|Select-Object -First 1
 if(!$installer){throw '설치 파일을 찾지 못했습니다.'}
 New-Item -ItemType Directory -Force -Path $destination|Out-Null;$copy=Join-Path $destination $installer.Name;Copy-Item -LiteralPath $installer.FullName -Destination $copy;if(Test-Path -LiteralPath ($installer.FullName+'.sig')){Copy-Item -LiteralPath ($installer.FullName+'.sig') -Destination ($copy+'.sig')}
 $manifest=[ordered]@{format=1;identifier=$(if($Verification){'com.hutch.verification'}else{$config.identifier});version=$selected;installer=$installer.Name;sha256=(Get-HutchFileHash -LiteralPath $copy -Algorithm SHA256).Hash.ToLowerInvariant();createdUtc=[DateTime]::UtcNow.ToString('o')}
 [IO.File]::WriteAllText((Join-Path $destination 'local-release.json'),($manifest|ConvertTo-Json),(New-Object Text.UTF8Encoding($false)))
 Write-Output "설치본 준비 완료: $destination"
}finally{Pop-Location}
