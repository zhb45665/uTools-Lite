$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
if (Test-Path .tools/bin/rustc.exe) {
    $env:CARGO_HOME = "$PSScriptRoot\.tools\cargo"
    $env:RUSTUP_HOME = "$PSScriptRoot\.tools\rustup"
    if ($args[0] -eq 'fmt') {
        & .tools/bin/rustfmt.exe --edition 2021 src/main.rs examples/scale.rs
        exit $LASTEXITCODE
    }
    $env:Path = "$PSScriptRoot\.tools\bin;$PSScriptRoot\.tools\lib\rustlib\x86_64-pc-windows-gnu\bin\self-contained;$env:Path"
    $llvm="$PSScriptRoot\.tools\llvm-mingw-20250613-ucrt-x86_64\bin"
    if(Test-Path "$llvm\clang.exe"){
        $env:CC_x86_64_pc_windows_gnu="$llvm\clang.exe"
        $env:AR_x86_64_pc_windows_gnu="$llvm\llvm-ar.exe"
        # Keep Rust’s bundled GNU linker first.
    }
    $env:CARGO_BUILD_TARGET = "x86_64-pc-windows-gnu"
    $env:Path = "$env:Path;$PSScriptRoot\.tools\mingw64\bin"
}
& cargo @args
exit $LASTEXITCODE
