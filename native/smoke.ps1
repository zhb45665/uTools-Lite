param([string]$Image,[string]$Query,[switch]$All,[switch]$Verify,[switch]$Release,[switch]$Notes,[switch]$Vault,[switch]$Paper,[switch]$Translate,[switch]$Search)
$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Drawing
if($Release){
 if($All -or $Verify -or $Query -or $Notes -or $Vault -or $Paper -or $Translate -or $Search){throw '正式版仅支持启动及图片测试'}
 pwsh -NoProfile -File "$PSScriptRoot/local.ps1" build --offline --release --locked
}else{
 pwsh -NoProfile -File "$PSScriptRoot/local.ps1" build --offline --release --features ui-smoke
}
if($LASTEXITCODE){throw '构建失败'}
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class DeskCheck {
 [StructLayout(LayoutKind.Sequential)] public struct Box {public int x,y,r,b;}
 [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h,out Box r);
 [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h,IntPtr dc,uint flags);
 [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h,IntPtr after,int x,int y,int width,int height,uint flags);
 [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
 [DllImport("user32.dll")] public static extern bool ShowWindowAsync(IntPtr h,int mode);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(IntPtr cls,string title);
 [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h,out uint pid);
 [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h,int msg,IntPtr w,IntPtr l);
 [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr mode);
}
'@
[void][DeskCheck]::SetThreadDpiAwarenessContext(-4)
$env:UTOOLS_NATIVE_TEST_DIR=Join-Path $PSScriptRoot "target/check-$([guid]::NewGuid())"
$dir=Join-Path $PSScriptRoot 'target/screens'
New-Item -Force -ItemType Directory $dir | Out-Null
$exe=if(Test-Path "$PSScriptRoot/.tools/bin/rustc.exe"){Get-Item "$PSScriptRoot/target/x86_64-pc-windows-gnu/release/utools-native.exe"}else{Get-Item "$PSScriptRoot/target/release/utools-native.exe"}
$start=@{FilePath=$exe.FullName;PassThru=$true;WindowStyle='Hidden'}
if($Image){$start.ArgumentList='"'+(Resolve-Path -LiteralPath $Image).Path+'"'}
if($Translate){$env:UTOOLS_TRANSLATE_FIXTURE='请把这份文件发给我。'}
if($Search){
 $env:UTOOLS_TEST_SEARCH='1'
 $env:UTOOLS_INITIAL_DOCUMENTS=Join-Path $PSScriptRoot "search-sample-$([guid]::NewGuid())"
 New-Item -ItemType Directory -Path $env:UTOOLS_INITIAL_DOCUMENTS | Out-Null
 Set-Content -LiteralPath (Join-Path $env:UTOOLS_INITIAL_DOCUMENTS '测试合同.md') -Value '签订后付款方式为银行转账，交付时核验。'
}
$p=Start-Process @start
function Save-WindowCapture([string]$name){
 Start-Sleep -Milliseconds 500
 $r=[DeskCheck+Box]::new()
 [void][DeskCheck]::GetWindowRect($h,[ref]$r)
 if($r.r-$r.x -lt 600){throw "窗口异常或已最小化 $name"}
 $bmp=[Drawing.Bitmap]::new(($r.r-$r.x),($r.b-$r.y))
 $g=[Drawing.Graphics]::FromImage($bmp)
 $dc=$g.GetHdc()
 [void][DeskCheck]::PrintWindow($h,$dc,2)
 $g.ReleaseHdc($dc)
 $bmp.Save((Join-Path $dir "$name.png"))
 $g.Dispose()
 $bmp.Dispose()
 Write-Output "$name $($r.r-$r.x)x$($r.b-$r.y)"
}
function Send-ProbeEvent([string]$message){
 $file=Join-Path $env:UTOOLS_NATIVE_TEST_DIR 'probe.txt'
 Set-Content -LiteralPath "$file.tmp" -Value $message -Encoding utf8NoBOM
 Move-Item -LiteralPath "$file.tmp" -Destination $file
 for($i=0;$i -lt 80;$i++){if(!(Test-Path $file)){break};Start-Sleep -Milliseconds 25}
 if(Test-Path $file){throw '窗口没有收到测试输入'}
 Start-Sleep -Milliseconds 390
}
function Send-WindowKey([int]$key){Send-ProbeEvent "key $key"}
function Send-WindowText([string]$text){Send-ProbeEvent "text $text"}
function Send-WindowClick([int]$x,[int]$y){Send-ProbeEvent "click $x $y"}
try{
 for($i=0;$i -lt 100;$i++){
 Start-Sleep -Milliseconds 100
 $p.Refresh()
 if($p.HasExited){throw "启动失败 $($p.ExitCode)"}
 $h=$p.MainWindowHandle
 if($h -and $p.MainWindowTitle -eq 'uTools Lite · Rust'){break}
 }
 if(!$h -or $p.MainWindowTitle -ne 'uTools Lite · Rust'){throw "窗口异常 $($p.MainWindowTitle)"}

 Start-Sleep -Milliseconds 650
 if($Image){Save-WindowCapture 'ocr';return}
 Save-WindowCapture 'home'
 if($Search){
 Send-WindowText '内容:付款方式'
 Start-Sleep -Milliseconds 700
 Save-WindowCapture 'search-content'
 Send-WindowKey 27
 Send-WindowText 'translate ext:rs'
 Start-Sleep -Milliseconds 800
 Save-WindowCapture 'search-sdk'
 Remove-Item -LiteralPath (Join-Path $env:UTOOLS_INITIAL_DOCUMENTS '测试合同.md')
 Remove-Item -LiteralPath $env:UTOOLS_INITIAL_DOCUMENTS
 return
 }
 if($Translate){
 Send-WindowClick 641 462
 Save-WindowCapture 'translate-empty'
 Send-WindowClick 123 233
 Send-WindowText 'The meeting will start at nine tomorrow morning.'
 Send-WindowClick 942 90
 Start-Sleep -Seconds 5
 Save-WindowCapture 'translate-result'
 Send-WindowClick 853 91
 Start-Sleep -Seconds 4
 Save-WindowCapture 'translate-paste'
 Send-WindowClick 861 173
 Start-Sleep -Seconds 4
 $scale=[DeskCheck]::GetDpiForWindow($h)/96
 [void][DeskCheck]::SetWindowPos($h,0,0,0,[int](680*$scale),[int](500*$scale),0x16)
 Save-WindowCapture 'translate-reverse'
 return
 }
 if($Paper){
 Send-WindowClick 340 363
 Send-WindowClick 146 165
 Send-WindowText '123+456'
 Save-WindowCapture 'paper-before'
 Send-WindowClick 743 29
 Save-WindowCapture 'paper-clear'
 Send-WindowClick 743 29
 Save-WindowCapture 'paper-undo'
 Send-WindowClick 743 29
 Send-WindowKey 27
 Send-WindowClick 340 363
 Save-WindowCapture 'paper-reopen'
 return
 }
 if($Vault){
 Send-WindowClick 580 414
 Save-WindowCapture 'vault-start'
 Send-WindowClick 450 370
 Send-WindowText 'DemoOnly-4821'
 Send-WindowClick 450 415
 Send-WindowText 'DemoOnly-4821'
 Send-WindowKey 13
 Start-Sleep -Milliseconds 700
 Save-WindowCapture 'vault-empty'
 Send-WindowClick 265 105
 Save-WindowCapture 'vault-new'
 Send-WindowClick 550 172
 Send-WindowText '示例工作台'
 Send-WindowClick 550 220
 Send-WindowText 'demo@example.org'
 Send-WindowClick 864 266
 Send-WindowClick 550 315
 Send-WindowText 'https://example.org'
 Send-WindowClick 550 360
 Send-WindowText '个人项目'
 Send-WindowClick 916 606
 Start-Sleep -Milliseconds 500
 Send-WindowClick 114 194
 Save-WindowCapture 'vault-detail'
 Send-WindowClick 930 114
 $scale=[DeskCheck]::GetDpiForWindow($h)/96
 [void][DeskCheck]::SetWindowPos($h,0,0,0,[int](680*$scale),[int](500*$scale),0x16)
 Save-WindowCapture 'vault-server'
 Send-WindowClick 188 403
 Save-WindowCapture 'vault-locked'
 return
 }
 if($Query){
 Send-WindowClick 180 40
 Send-WindowText $Query
 Save-WindowCapture 'query'
 Send-WindowKey 13
 Start-Sleep -Milliseconds 1100
 Save-WindowCapture 'result'
 if($Query -eq 'ocr'){
 $scale=[DeskCheck]::GetDpiForWindow($h)/96
 [void][DeskCheck]::SetWindowPos($h,0,0,0,[int](680*$scale),[int](500*$scale),0x16)
 Save-WindowCapture 'compact-ocr'
 }
 }
 if($Notes){
 Send-WindowClick 112 414
 Send-WindowClick 580 270
 Send-WindowText '## 示例标题'
 Send-WindowKey 13
 Send-WindowText '**加粗文字** 和 *斜体*'
 Save-WindowCapture 'edit'
 Send-WindowClick 367 202
 Save-WindowCapture 'preview'
 Send-WindowClick 837 30
 Start-Sleep -Milliseconds 1000
 Save-WindowCapture 'after-detach'
 $child=[DeskCheck]::FindWindow(0,'随手笔记 · uTools Lite')
 [uint32]$owner=0
 [void][DeskCheck]::GetWindowThreadProcessId($child,[ref]$owner)
 if(!$child -or $owner -ne $p.Id){throw '独立窗口未找到'}
 $main=$h
 $h=$child
 Save-WindowCapture 'floating'
 $h=$main
 [void][DeskCheck]::PostMessageW($child,16,0,0)
 Start-Sleep -Milliseconds 500
 Save-WindowCapture 'returned'
 }
 if($All){
 foreach($k in 0..9){
 if($k -ge 6){Send-WindowClick (111+($k-6)*178) 462}else{
 Send-WindowClick (108+($k%3)*238) (363+[math]::Floor($k/3)*51)
 }
 Save-WindowCapture "tool-$k"
 Send-WindowKey 27
 }
 Send-WindowClick 714 37
 Save-WindowCapture 'settings'
 Send-WindowClick 181 132
 Send-WindowKey 27
 Save-WindowCapture 'dark'
 }
 if($Verify){
 Send-WindowClick 108 363
 Send-WindowText '1234.56'
 Save-WindowCapture 'amount'
 Send-WindowKey 27
 Send-WindowClick 682 108
 Send-WindowClick 425 202
 Send-WindowText '整理本周项目进度，确认交付时间'
 Save-WindowCapture 'task-add'
 Send-WindowClick 430 350
 Send-WindowText '核对文档，补充验收说明。'
 Send-WindowClick 900 605
 Save-WindowCapture 'task-list'
 Send-WindowClick 365 214
 Save-WindowCapture 'task-edit'
 $scale=[DeskCheck]::GetDpiForWindow($h)/96
 [void][DeskCheck]::SetWindowPos($h,0,0,0,[int](680*$scale),[int](500*$scale),0x16)
 Save-WindowCapture 'task-compact'
 Send-WindowKey 27
 Save-WindowCapture 'task-home'
 Send-WindowClick 55 183
 Save-WindowCapture 'task-done'
 Send-WindowClick 166 270
 Send-WindowText '确认首页设计稿'
 Send-WindowKey 13
 Send-WindowText '更新接口文档'
 Send-WindowKey 13
 Save-WindowCapture 'task-quick'
 Send-WindowClick 580 363
 Send-WindowClick 167 136
 Send-WindowClick 45 86
 Save-WindowCapture 'formatted'
 }
}finally{if(!$p.HasExited){$p.Refresh();[void][DeskCheck]::ShowWindowAsync($p.MainWindowHandle,9);Start-Sleep -Milliseconds 250;[void]$p.CloseMainWindow();if(!$p.WaitForExit(3000)){throw '测试窗口未正常关闭'}}}
