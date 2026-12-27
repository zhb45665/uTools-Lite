$ErrorActionPreference='Stop'
Set-Location $PSScriptRoot
$env:UTOOLS_VAULT_FIXTURE=Join-Path $PSScriptRoot "target/fixture-$([guid]::NewGuid()).json"
node -e 'const v=require("../plugins/password/vault.js"); require("fs").writeFileSync(process.env.UTOOLS_VAULT_FIXTURE,JSON.stringify(v.encryptVault("test-only",{version:2,entries:[{id:"demo",title:"测试",password:"demo-only"}]})))'
if($LASTEXITCODE){throw '生成测试密码库失败'}
pwsh -NoProfile -File ./local.ps1 test --release --offline vault::compatibility
if($LASTEXITCODE){throw 'Rust 读取失败'}
node -e 'const v=require("../plugins/password/vault.js"); const a=v.decryptVault("test-only",JSON.parse(require("fs").readFileSync(process.env.UTOOLS_VAULT_FIXTURE+".rust","utf8"))); require("assert").strictEqual(a.entries[0].password,"demo-only")'
if($LASTEXITCODE){throw '旧版读取失败'}
Write-Output 'PASS Electron vault <-> Rust vault'
$env:UTOOLS_MIGRATION_FIXTURE=Join-Path $PSScriptRoot "target/migration-$([guid]::NewGuid())"
node ./fixtures.cjs
if($LASTEXITCODE){throw '构造旧版测试数据失败'}
$env:APPDATA=$env:UTOOLS_MIGRATION_FIXTURE
Remove-Item Env:UTOOLS_NATIVE_TEST_DIR -ErrorAction SilentlyContinue
pwsh -NoProfile -File ./local.ps1 test --release --offline legacy_test::migration
if($LASTEXITCODE){throw '迁移校验失败'}
