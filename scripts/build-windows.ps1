$ErrorActionPreference = "Stop"
Set-Location "$PSScriptRoot/.."
if ($env:FRONTEND_BUILT -ne "1") {
  npm ci --prefix frontend
  if ($LASTEXITCODE) { throw 'npm ci failed' }
  npm run build --prefix frontend
  if ($LASTEXITCODE) { throw 'frontend build failed' }
}
python scripts/browser.py windows
if ($LASTEXITCODE) { throw 'Browser setup failed' }
python scripts/cua.py --stage windows
if ($LASTEXITCODE) { throw 'Cua Driver setup failed' }
cargo build --locked --release
if ($LASTEXITCODE) { throw 'cargo build failed' }
New-Item -Type Directory -Force release | Out-Null
$version = python scripts/release.py version
if ($LASTEXITCODE) { throw 'version lookup failed' }
& "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe" "/DAppVer=$version" scripts\WantDesk.iss
if ($LASTEXITCODE) { throw 'installer build failed' }
