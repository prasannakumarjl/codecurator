# Curator installer for Windows: downloads curator.exe from GitHub Releases, checks it against the release's
# SHA256SUMS.txt, puts it in %LOCALAPPDATA%\curator\bin and adds that folder to your user PATH.
#
#   irm https://prasannakumarjl.github.io/codecurator/install.ps1 | iex
#
# Environment: CURATOR_VERSION (e.g. v0.1.0; default: the newest release),
#              CURATOR_INSTALL_DIR (default: %LOCALAPPDATA%\curator\bin).
& {
  $ErrorActionPreference = 'Stop'
  $ProgressPreference = 'SilentlyContinue'
  [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
  $repo = 'prasannakumarjl/codecurator'

  $version = $env:CURATOR_VERSION
  if (-not $version) {
    # ForEach-Object unrolls the JSON array the same way in Windows PowerShell 5.1 and PowerShell 7.
    $version = Invoke-RestMethod "https://api.github.com/repos/$repo/releases?per_page=1" |
      ForEach-Object { $_ } | ForEach-Object { $_.tag_name } | Select-Object -First 1
    if (-not $version) { throw 'curator: could not find the newest release; set CURATOR_VERSION=v0.1.0' }
  }

  # One Windows build (x64); Windows on Arm runs it through its x64 emulation.
  $name = "curator-$version-x86_64-pc-windows-msvc"
  $base = "https://github.com/$repo/releases/download/$version"
  $dir = if ($env:CURATOR_INSTALL_DIR) { $env:CURATOR_INSTALL_DIR } else { Join-Path $env:LOCALAPPDATA 'curator\bin' }
  $tmp = Join-Path ([IO.Path]::GetTempPath()) ("curator-" + [Guid]::NewGuid())
  New-Item -ItemType Directory -Force -Path $tmp | Out-Null

  try {
    Write-Host "curator: downloading $name"
    Invoke-WebRequest "$base/$name.zip" -OutFile "$tmp\$name.zip" -UseBasicParsing
    Invoke-WebRequest "$base/SHA256SUMS.txt" -OutFile "$tmp\SHA256SUMS.txt" -UseBasicParsing

    $expected = $null
    foreach ($line in Get-Content "$tmp\SHA256SUMS.txt") {
      if ($line -match "^([0-9a-f]{64})\s+\*?$([regex]::Escape("$name.zip"))$") { $expected = $Matches[1]; break }
    }
    $actual = (Get-FileHash "$tmp\$name.zip" -Algorithm SHA256).Hash.ToLower()
    if (-not $expected -or $expected -ne $actual) { throw "curator: checksum mismatch for $name.zip; nothing installed" }

    Expand-Archive "$tmp\$name.zip" -DestinationPath $tmp -Force
    New-Item -ItemType Directory -Force -Path $dir | Out-Null
    Copy-Item "$tmp\$name\curator.exe" (Join-Path $dir 'curator.exe') -Force
  } finally {
    Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue
  }

  $exe = Join-Path $dir 'curator.exe'
  Write-Host "curator: installed $(& $exe --version) to $exe"

  $userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
  if (-not (($userPath -split ';') -contains $dir)) {
    [Environment]::SetEnvironmentVariable('Path', (@($userPath, $dir) | Where-Object { $_ }) -join ';', 'User')
    $env:Path = "$env:Path;$dir"
    Write-Host "curator: added $dir to your PATH (open a new terminal for other windows to see it)"
  }
  Write-Host 'curator: try it: curator check --all'
}
