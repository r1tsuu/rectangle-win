$ErrorActionPreference = 'Stop'

$Repo = 'r1tsuu/rectangle-win'
$InstallDir = Join-Path $env:LOCALAPPDATA 'rect\bin'
$TargetExe = Join-Path $InstallDir 'rect.exe'

# Stop any running daemon so Windows lets us replace rect.exe cleanly.
if (Test-Path $TargetExe) {
    & $TargetExe stop | Out-Null
    $deadline = (Get-Date).AddSeconds(3)
    while ((Get-Process -Name 'rect' -ErrorAction SilentlyContinue) -and (Get-Date) -lt $deadline) {
        Start-Sleep -Milliseconds 100
    }
}

New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null

$TempDir = Join-Path ([System.IO.Path]::GetTempPath()) ("rect-install-" + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path $TempDir | Out-Null

try {
    $headers = @{ 'User-Agent' = 'rectangle-win-installer' }
    $releases = Invoke-RestMethod -Headers $headers -Uri "https://api.github.com/repos/$Repo/releases?per_page=1"
    $release = $releases | Select-Object -First 1
    if (-not $release) {
        throw "No published releases found for $Repo"
    }

    $exeAsset = $release.assets | Where-Object { $_.name -eq 'rect.exe' } | Select-Object -First 1
    if (-not $exeAsset) {
        throw "Release $($release.tag_name) does not contain rect.exe"
    }
    $sumsAsset = $release.assets | Where-Object { $_.name -eq 'SHA256SUMS.txt' } | Select-Object -First 1

    $DownloadedExe = Join-Path $TempDir 'rect.exe'
    Write-Host "Downloading rect $($release.tag_name)..."
    Invoke-WebRequest -UseBasicParsing -Headers $headers -Uri $exeAsset.browser_download_url -OutFile $DownloadedExe

    if ($sumsAsset) {
        $SumsFile = Join-Path $TempDir 'SHA256SUMS.txt'
        Invoke-WebRequest -UseBasicParsing -Headers $headers -Uri $sumsAsset.browser_download_url -OutFile $SumsFile
        $expectedLine = Get-Content $SumsFile | Where-Object { $_ -match '\srect\.exe$' } | Select-Object -First 1
        if ($expectedLine) {
            $expectedHash = ($expectedLine -split '\s+')[0].ToLowerInvariant()
            $actualHash = (Get-FileHash -Algorithm SHA256 -Path $DownloadedExe).Hash.ToLowerInvariant()
            if ($actualHash -ne $expectedHash) {
                throw "SHA-256 mismatch for rect.exe (expected $expectedHash, got $actualHash)"
            }
        }
    }

    Move-Item -Force -Path $DownloadedExe -Destination $TargetExe
} finally {
    Remove-Item -Recurse -Force -Path $TempDir -ErrorAction SilentlyContinue
}

# Add install dir to User PATH idempotently.
$userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
$segments = @()
if ($userPath) {
    $segments = $userPath -split ';' | Where-Object { $_ -ne '' }
}
if ($segments -notcontains $InstallDir) {
    $newUserPath = ($segments + $InstallDir) -join ';'
    [Environment]::SetEnvironmentVariable('Path', $newUserPath, 'User')
    Write-Host "Added $InstallDir to User PATH"
}
if (($env:Path -split ';') -notcontains $InstallDir) {
    $env:Path = "$InstallDir;$env:Path"
}

& $TargetExe autostart install
if ($LASTEXITCODE -ne 0) {
    throw "rect autostart install failed with exit code $LASTEXITCODE"
}
& $TargetExe start
if ($LASTEXITCODE -ne 0) {
    throw "rect start failed with exit code $LASTEXITCODE"
}

Write-Host "Installed rect $($release.tag_name) to $TargetExe"
