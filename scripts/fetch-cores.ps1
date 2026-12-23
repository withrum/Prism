<#
.SYNOPSIS
  Fetch latest official Windows x64 sing-box, xray, tun2proxy, and wintun.dll
  into src-tauri/binaries/ with Tauri sidecar target-triple suffixes.
#>
$ErrorActionPreference = "Stop"

$RootDir = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
$BinDir = Join-Path $RootDir "src-tauri\binaries"
New-Item -ItemType Directory -Force -Path $BinDir | Out-Null

$TmpDir = Join-Path ([System.IO.Path]::GetTempPath()) ("prism-cores-" + [guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Force -Path $TmpDir | Out-Null

try {
  function Assert-Sha256 {
    param(
      [string]$Path,
      [string]$Expected,
      [string]$Label
    )
    $Exp = $Expected.Trim().ToLowerInvariant()
    $Actual = (Get-FileHash -Path $Path -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($Actual -ne $Exp) {
      throw "SHA-256 mismatch for $Label (expected $Exp, got $Actual)"
    }
    Write-Host "    SHA-256 verified ($Label)"
  }

  function Get-Sha256FromChecksumText {
    param(
      [string]$Text,
      [string]$AssetName
    )
    $Target = [System.IO.Path]::GetFileName($AssetName).ToLowerInvariant()
    $Singles = @()
    foreach ($Line in ($Text -split "`r?`n")) {
      if ($Line -match '^\s*SHA2?-?256\s*=\s*([0-9a-fA-F]{64})\s*$') {
        return $Matches[1].ToLowerInvariant()
      }
      $Trimmed = $Line.Trim()
      if (-not $Trimmed -or $Trimmed.StartsWith('#')) { continue }
      $Parts = $Trimmed -split '\s+'
      if ($Parts[0] -match '^[0-9a-fA-F]{64}$') {
        if ($Parts.Count -ge 2) {
          $Fname = [System.IO.Path]::GetFileName($Parts[1].TrimStart('*')).ToLowerInvariant()
          if ($Fname -eq $Target) { return $Parts[0].ToLowerInvariant() }
        } else {
          $Singles += $Parts[0].ToLowerInvariant()
        }
      }
    }
    if ($Singles.Count -eq 1) { return $Singles[0] }
    return $null
  }

  function Fetch-GitHubCore {
    param(
      [string]$Label,
      [string]$Repo,
      [string]$Pattern,
      [string[]]$BinaryNames,
      [string]$OutPath
    )
    Write-Host "==> Fetching $Label from $Repo ..."
    $Headers = @{ "User-Agent" = "Prism-Fetch-Cores/0.1"; "Accept" = "application/vnd.github+json" }
    if ($env:GITHUB_TOKEN) {
      $Headers["Authorization"] = "Bearer $($env:GITHUB_TOKEN)"
    }
    $Release = Invoke-RestMethod -Uri "https://api.github.com/repos/$Repo/releases/latest" -Headers $Headers
    $Asset = $Release.assets | Where-Object { $_.name -match $Pattern } | Select-Object -First 1
    if (-not $Asset) {
      throw "No asset matching $Pattern in $($Release.tag_name) of $Repo"
    }
    Write-Host "    Release $($Release.tag_name) -> $($Asset.name)"
    $Archive = Join-Path $TmpDir $Asset.name
    $Extract = Join-Path $TmpDir ("extract-" + [guid]::NewGuid().ToString("N"))
    Invoke-WebRequest -Uri $Asset.browser_download_url -OutFile $Archive -Headers @{ "User-Agent" = "Prism-Fetch-Cores/0.1" }

    $ExpectedSha = $null
    if ($Asset.digest -and ($Asset.digest -match '^sha256:([0-9a-fA-F]{64})$')) {
      $ExpectedSha = $Matches[1].ToLowerInvariant()
    } else {
      $TargetLow = $Asset.name.ToLowerInvariant()
      $CsAsset = $Release.assets | Where-Object {
        $n = $_.name.ToLowerInvariant()
        $n -eq "$TargetLow.dgst" -or $n -eq "$TargetLow.sha256" -or $n -eq "$TargetLow.sha256sum"
      } | Select-Object -First 1
      if (-not $CsAsset) {
        $CsAsset = $Release.assets | Where-Object {
          $n = $_.name.ToLowerInvariant()
          ($n -like "*checksums*.txt") -or ($n -like "*sha256sum*") -or ($n.EndsWith(".sha256"))
        } | Select-Object -First 1
      }
      if ($CsAsset) {
        $CsText = Invoke-RestMethod -Uri $CsAsset.browser_download_url -Headers @{ "User-Agent" = "Prism-Fetch-Cores/0.1" }
        if ($CsText -is [string]) {
          $ExpectedSha = Get-Sha256FromChecksumText -Text $CsText -AssetName $Asset.name
        }
      }
    }
    if ($ExpectedSha) {
      Assert-Sha256 -Path $Archive -Expected $ExpectedSha -Label $Asset.name
    } else {
      Write-Warning "No SHA-256 digest or checksum file published for $($Asset.name)"
    }

    Expand-Archive -Path $Archive -DestinationPath $Extract -Force

    $Found = $null
    foreach ($Name in $BinaryNames) {
      $Found = Get-ChildItem -Path $Extract -Recurse -File -Filter $Name | Select-Object -First 1
      if ($Found) { break }
    }
    if (-not $Found) {
      throw "Could not find $($BinaryNames -join ', ') inside $($Asset.name)"
    }
    Copy-Item -Force $Found.FullName $OutPath
    Write-Host "    Installed -> $OutPath"
    if ($Repo -eq "XTLS/Xray-core") {
      foreach ($Dat in @("geoip.dat", "geosite.dat")) {
        $DatFile = Get-ChildItem -Path $Extract -Recurse -File -Filter $Dat | Select-Object -First 1
        if ($DatFile) {
          Copy-Item -Force $DatFile.FullName (Join-Path $BinDir $Dat)
          Write-Host "    Installed -> $(Join-Path $BinDir $Dat)"
        }
      }
    }
  }

  $SingBoxOut = Join-Path $BinDir "sing-box-x86_64-pc-windows-msvc.exe"
  $XrayOut = Join-Path $BinDir "xray-x86_64-pc-windows-msvc.exe"
  $TunOut = Join-Path $BinDir "tun2proxy-x86_64-pc-windows-msvc.exe"

  Fetch-GitHubCore "sing-box (windows-x64)" "SagerNet/sing-box" "windows-amd64\.zip$" @("sing-box.exe") $SingBoxOut
  Fetch-GitHubCore "xray (windows-x64)" "XTLS/Xray-core" "^Xray-windows-64\.zip$" @("xray.exe") $XrayOut
  Fetch-GitHubCore "tun2proxy (windows-x64)" "tun2proxy/tun2proxy" "x86_64-pc-windows-msvc\.zip$" @("tun2proxy-bin.exe", "tun2proxy.exe") $TunOut

  Write-Host "==> Fetching wintun.dll (0.14.1, amd64)..."
  $WtZip = Join-Path $TmpDir "wintun.zip"
  $WtDir = Join-Path $TmpDir "wintun"
  $WtSha256 = "07c256185d6ee3652e09fa55c0b673e2624b565e02c4b9091c79ca7d2f24ef51"
  Invoke-WebRequest -Uri "https://www.wintun.net/builds/wintun-0.14.1.zip" -OutFile $WtZip
  Assert-Sha256 -Path $WtZip -Expected $WtSha256 -Label "wintun-0.14.1.zip"
  Expand-Archive -Path $WtZip -DestinationPath $WtDir -Force
  Copy-Item -Force (Join-Path $WtDir "wintun\bin\amd64\wintun.dll") (Join-Path $BinDir "wintun.dll")

  Write-Host "==> Verifying Windows binaries..."
  & $SingBoxOut version | Select-Object -First 2
  & $XrayOut version | Select-Object -First 2
  & $TunOut --version | Select-Object -First 2
  Write-Host "==> Done."
}
finally {
  if (Test-Path $TmpDir) {
    Remove-Item -Recurse -Force $TmpDir
  }
}
