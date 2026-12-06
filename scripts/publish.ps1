param([string]$Repository = 'hari7261/LocalMind')
$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')
if (!(Get-Command gh -ErrorAction SilentlyContinue)) { throw 'Install GitHub CLI and authenticate first.' }
gh auth status
if ($LASTEXITCODE -ne 0) { throw 'Authentication failed.' }
if (Test-Path '.git') { throw 'Already a Git repository; use normal Git commands.' }
gh repo view $Repository
if ($LASTEXITCODE -ne 0) { throw 'Repository not accessible; no changes made.' }
git init -b main
if ($LASTEXITCODE -ne 0) { throw 'Git initialization failed.' }
git add .
if ($LASTEXITCODE -ne 0) { throw 'Staging failed.' }
git commit -m 'feat: initialize offline desktop foundation'
if ($LASTEXITCODE -ne 0) { throw 'Commit failed.' }
git remote add origin "https://github.com/$Repository.git"
if ($LASTEXITCODE -ne 0) { throw 'Remote configuration failed.' }
git push -u origin main
if ($LASTEXITCODE -ne 0) { throw 'Push rejected; existing remote history was not overwritten.' }
