# 공식 배포 파일과 같은 릴리스의 SHA256을 확인한 후에만 실행 파일로 채택한다.
param([Parameter(Mandatory=$true)][string]$Target)
$ErrorActionPreference='Stop'
$ProgressPreference='SilentlyContinue'
[Net.ServicePointManager]::SecurityProtocol=[Net.SecurityProtocolType]::Tls12
$headers=@{'User-Agent'='HUTCH'}
$release=Invoke-RestMethod -Uri 'https://api.github.com/repos/yt-dlp/yt-dlp/releases/latest' -Headers $headers
$binary=$release.assets | Where-Object name -eq 'yt-dlp.exe' | Select-Object -First 1
$checks=$release.assets | Where-Object name -eq 'SHA2-256SUMS' | Select-Object -First 1
if(!$binary -or !$checks -or $binary.size -gt 104857600){throw '배포 파일을 확인하지 못했습니다.'}
foreach($asset in @($binary,$checks)){if(!$asset.browser_download_url.StartsWith('https://github.com/yt-dlp/yt-dlp/releases/download/')){throw '공식 배포 주소가 아닙니다.'}}
$directory=[IO.Path]::GetDirectoryName([IO.Path]::GetFullPath($Target))
New-Item -ItemType Directory -Path $directory -Force | Out-Null
$temporary=$Target+'.download'
try{
 Invoke-WebRequest -Uri $binary.browser_download_url -Headers $headers -OutFile $temporary -UseBasicParsing
 $text=(Invoke-WebRequest -Uri $checks.browser_download_url -Headers $headers -UseBasicParsing).Content
 if($text -is [byte[]]){$text=[Text.Encoding]::UTF8.GetString($text)}
 $match=[regex]::Match([string]$text,'(?im)^([a-f0-9]{64})\s+\*?yt-dlp\.exe\s*$')
 if(!$match.Success){throw '검증 해시를 찾지 못했습니다.'}
 $actual=(Get-FileHash -LiteralPath $temporary -Algorithm SHA256).Hash
 if($actual -ne $match.Groups[1].Value){throw 'SHA256 검증에 실패했습니다.'}
 Move-Item -LiteralPath $temporary -Destination $Target
 Write-Output $release.tag_name
}finally{if(Test-Path -LiteralPath $temporary){Remove-Item -LiteralPath $temporary -Force}}
