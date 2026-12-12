# RigSweep installer: irm https://rigsweep.com/install.ps1 | iex
#
# Downloads the latest RigSweep installer from GitHub Releases (github.com/yobotn/rigsweep),
# checks its SHA-256 against the hash GitHub reports for that file, and runs it.
# The installer itself asks for admin rights and shows its usual screens. Nothing else is changed.
# Read it first if you like: https://rigsweep.com/install.ps1

& {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue' # Windows PowerShell 5.1 downloads far slower with the progress bar
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

    if ($env:OS -ne 'Windows_NT') { throw 'RigSweep runs on Windows 10 and 11 only.' }
    if (-not [Environment]::Is64BitOperatingSystem) { throw 'RigSweep needs 64-bit Windows.' }

    $headers = @{ 'User-Agent' = 'rigsweep-install'; 'Accept' = 'application/vnd.github+json' }
    $release = Invoke-RestMethod -Uri 'https://api.github.com/repos/yobotn/rigsweep/releases/latest' -Headers $headers
    $asset = $release.assets | Where-Object { $_.name -match '^RigSweep_[\d.]+_x64-setup\.exe$' } | Select-Object -First 1
    if (-not $asset) { throw "No installer found in release $($release.tag_name)." }

    # the hash GitHub computed for the uploaded file; the .sha256 file next to it if that is missing
    $expected = $null
    if ($asset.digest -match '^sha256:([0-9a-fA-F]{64})$') { $expected = $Matches[1] }
    if (-not $expected) {
        $sumAsset = $release.assets | Where-Object { $_.name -eq "$($asset.name).sha256" } | Select-Object -First 1
        if ($sumAsset) { $expected = ((Invoke-RestMethod -Uri $sumAsset.browser_download_url -Headers $headers) -split '\s+')[0] }
    }
    if ($expected -notmatch '^[0-9a-fA-F]{64}$') { throw 'Could not get the installer''s SHA-256 hash, so it was not run.' }

    $dir = Join-Path ([IO.Path]::GetTempPath()) ('rigsweep-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $dir | Out-Null
    $exe = Join-Path $dir $asset.name
    Write-Host "Downloading RigSweep $($release.tag_name.TrimStart('v')) ($([math]::Round($asset.size / 1MB, 1)) MB)..."
    Invoke-WebRequest -Uri $asset.browser_download_url -OutFile $exe -UseBasicParsing -Headers @{ 'User-Agent' = 'rigsweep-install' }

    if (-not (Test-Path $exe)) {
        throw "The download is gone: antivirus may have removed it. See https://rigsweep.com/#faq (antivirus false positives)."
    }
    $actual = (Get-FileHash -Path $exe -Algorithm SHA256).Hash
    if ($actual -ne $expected.ToUpperInvariant()) {
        Remove-Item -Recurse -Force $dir
        throw "SHA-256 mismatch (expected $expected, got $actual). The installer was deleted and not run."
    }
    Write-Host "SHA-256 OK. Starting the installer (it asks for admin rights)..."
    $p = Start-Process -FilePath $exe -Wait -PassThru
    Remove-Item -Recurse -Force $dir -ErrorAction SilentlyContinue
    if ($p.ExitCode -ne 0) { throw "The installer ended with code $($p.ExitCode)." }
    Write-Host 'RigSweep is installed. Open it from the Start menu.'
}
