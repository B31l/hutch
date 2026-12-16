$ErrorActionPreference='Stop'
$v=(Get-Content (Join-Path $PSScriptRoot '../package.json') -Raw|ConvertFrom-Json).version
$parts=$v.Split('.');$next=$parts[0]+'.'+$parts[1]+'.'+([int]$parts[2]+1)
& "$PSScriptRoot/set-version.ps1" -Version $next
