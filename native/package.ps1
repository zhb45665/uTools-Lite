param([switch]$Stage)
$ErrorActionPreference='Stop'
Set-Location $PSScriptRoot
$cache=Join-Path $env:LOCALAPPDATA 'electron-builder/Cache'
$makensis=Join-Path $cache 'nsis/nsis-3.0.4.1/makensis.exe'
$plugins=Join-Path $cache 'nsis/nsis-resources-3.4.1/plugins/x86-unicode'
$rcedit=Join-Path $cache 'winCodeSign/winCodeSign-2.6.0/rcedit-x64.exe'
pwsh -NoProfile -File ./local.ps1 build --release --locked --offline
if($LASTEXITCODE){throw '构建失败'}
$binary=if(Test-Path .tools/bin/rustc.exe){'target/x86_64-pc-windows-gnu/release/utools-native.exe'}else{'target/release/utools-native.exe'}
$dir=New-Item -ItemType Directory -Force target/package
$exe=Join-Path $dir.FullName 'uTools Lite.exe'
Copy-Item -LiteralPath $binary -Destination $exe
Copy-Item -LiteralPath './icon.ico' -Destination "$dir/icon.ico"
& $rcedit $exe --set-icon "$dir/icon.ico" --set-version-string ProductName 'uTools Lite' --set-version-string FileDescription 'uTools Lite' --set-file-version 0.2.8 --set-product-version 0.2.8
if($LASTEXITCODE){throw '写入图标失败'}
if($Stage){
 $dest=New-Item -ItemType Directory -Path "target/stage-$([guid]::NewGuid())"
 $setup=Join-Path $dest.FullName 'stage.exe'
 & $makensis /V2 /INPUTCHARSET UTF8 /DSTAGING "/DPLUGINS=$plugins" "/DOUTPUT=$setup" installer.nsi
}else{
 $setup=Join-Path (Resolve-Path '../release') 'uTools Lite Setup 0.2.8.exe'
 & $makensis /V2 /INPUTCHARSET UTF8 "/DPLUGINS=$plugins" "/DOUTPUT=$setup" installer.nsi
}
if($LASTEXITCODE){throw 'NSIS 打包失败'}
Get-Item -LiteralPath $setup | Select-Object FullName,Length
if($Stage){
 $app=Join-Path $dest.FullName 'isolated/uTools Lite'
 New-Item -ItemType Directory -Path $app | Out-Null
 Set-Content -LiteralPath "$app/uTools Lite.exe" -Value 'legacy'
 Set-Content -LiteralPath "$app/Uninstall uTools Lite.exe" -Value 'legacy'
 $proc=Start-Process $setup -ArgumentList '/S' -Wait -PassThru -WindowStyle Hidden
 if($proc.ExitCode){throw "安装失败 $($proc.ExitCode)"}
 if((Get-FileHash "$app/uTools Lite.exe").Hash -ne (Get-FileHash $exe).Hash){throw '安装内容不符'}
 if((Get-Content "$app.backup-*/uTools Lite.exe") -ne 'legacy'){throw '原程序备份验证失败'}
 $env:UTOOLS_NATIVE_TEST_DIR=Join-Path $dest.FullName 'fixture'
 $p=Start-Process "$app/uTools Lite.exe" -PassThru -WindowStyle Hidden
 try{
 for($n=0;$n -lt 60;$n++){
 Start-Sleep -Milliseconds 150
 $p.Refresh()
 if($p.MainWindowTitle -eq 'uTools Lite · Rust'){break}
 }
 if($p.MainWindowTitle -ne 'uTools Lite · Rust' -or !$p.Responding){throw '安装后启动失败'}
 }finally{
 if(!$p.HasExited){[void]$p.CloseMainWindow();if(!$p.WaitForExit(4000)){throw '程序退出失败'}}
 }
 $u=Start-Process "$app/Uninstall uTools Lite.exe" -ArgumentList '/S' -Wait -PassThru -WindowStyle Hidden
 if($u.ExitCode -or (Test-Path "$app/uTools Lite.exe") -or !(Test-Path "$env:UTOOLS_NATIVE_TEST_DIR/utools-lite.db")){throw '卸载或数据保留验证失败'}
 Write-Output 'PASS upgrade, backup, startup, uninstall and data retention'
}
