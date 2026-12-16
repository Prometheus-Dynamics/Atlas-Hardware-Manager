# Install the Atlas CLI (`atlas.exe`) on Windows with no Administrator elevation required.
#
#   irm https://raw.githubusercontent.com/Prometheus-Dynamics/Atlas-Hardware-Manager/next/install.ps1 | iex
#
# Environment overrides:
#   $env:ATLAS_VERSION      Release tag to install (default: latest release)
#   $env:ATLAS_INSTALL_DIR  Destination directory (default: $env:LOCALAPPDATA\Programs\Atlas\bin)
#   $env:ATLAS_REPO         GitHub owner/repo (default: Prometheus-Dynamics/Atlas-Hardware-Manager)
$ErrorActionPreference = "Stop"

$Repo = if ($env:ATLAS_REPO) { $env:ATLAS_REPO } else { "Prometheus-Dynamics/Atlas-Hardware-Manager" }
$InstallDir = if ($env:ATLAS_INSTALL_DIR) { $env:ATLAS_INSTALL_DIR } else { Join-Path $env:LOCALAPPDATA "Programs\Atlas\bin" }
$Version = $env:ATLAS_VERSION

$Arch = $env:PROCESSOR_ARCHITECTURE
switch ($Arch) {
  "AMD64" { $Triple = "x86_64-pc-windows-msvc" }
  "ARM64" { $Triple = "x86_64-pc-windows-msvc" }
  default { throw "atlas-install: unsupported Windows architecture: $Arch" }
}

if (-not $Version) {
  $Release = Invoke-RestMethod -Uri "https://api.github.com/repos/$Repo/releases/latest" -Headers @{ "User-Agent" = "atlas-install" }
  $Version = $Release.tag_name
  if (-not $Version) {
    throw "atlas-install: could not determine latest release tag from GitHub (set `$env:ATLAS_VERSION)"
  }
}

$CleanVer = $Version.TrimStart("v")
$Archive = "atlas-$CleanVer-$Triple.zip"
$BaseUrl = "https://github.com/$Repo/releases/download/$Version"

$TempDir = Join-Path ([System.IO.Path]::GetTempPath()) ("atlas-install-" + [System.Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $TempDir -Force | Out-Null

try {
  $ArchivePath = Join-Path $TempDir $Archive
  Write-Host "Downloading $Archive ($Version)..."
  Invoke-WebRequest -Uri "$BaseUrl/$Archive" -OutFile $ArchivePath

  try {
    $SumsPath = Join-Path $TempDir "SHA256SUMS.txt"
    Invoke-WebRequest -Uri "$BaseUrl/SHA256SUMS.txt" -OutFile $SumsPath
    $ExpectedLine = Get-Content $SumsPath | Where-Object { $_ -match ([regex]::Escape($Archive) + '$') } | Select-Object -First 1
    if ($ExpectedLine) {
      $Expected = ($ExpectedLine -split '\s+')[0].ToLowerInvariant()
      $Actual = (Get-FileHash -Path $ArchivePath -Algorithm SHA256).Hash.ToLowerInvariant()
      if ($Actual -ne $Expected) {
        throw "atlas-install: SHA-256 mismatch for $Archive (expected $Expected, got $Actual)"
      }
      Write-Host "Verified SHA-256 checksum."
    }
  } catch {
    if ($_.Exception.Message -like "*SHA-256 mismatch*") { throw }
  }

  $ExtractDir = Join-Path $TempDir "extract"
  Expand-Archive -Path $ArchivePath -DestinationPath $ExtractDir -Force
  $Bin = Get-ChildItem -Path $ExtractDir -Filter "atlas.exe" -Recurse | Select-Object -First 1
  if (-not $Bin) {
    throw "atlas-install: archive $Archive did not contain atlas.exe"
  }

  New-Item -ItemType Directory -Path $InstallDir -Force | Out-Null
  Copy-Item -Path $Bin.FullName -Destination (Join-Path $InstallDir "atlas.exe") -Force
  Write-Host "Installed atlas.exe to $InstallDir\atlas.exe"

  $UserPath = [Environment]::GetEnvironmentVariable("Path", "User")
  if (-not $UserPath) { $UserPath = "" }
  $Parts = $UserPath -split ';' | Where-Object { $_ }
  if ($Parts -notcontains $InstallDir) {
    $NewPath = ($Parts + $InstallDir) -join ';'
    [Environment]::SetEnvironmentVariable("Path", $NewPath, "User")
    $env:Path = "$InstallDir;$env:Path"
    Write-Host "Added $InstallDir to your user PATH (restart open terminals to pick it up)."
  }

  Write-Host ""
  Write-Host "For the full Desktop app (MSI / Setup .exe), download from:"
  Write-Host "  https://github.com/$Repo/releases/tag/$Version"
} finally {
  Remove-Item -Path $TempDir -Recurse -Force -ErrorAction SilentlyContinue
}
