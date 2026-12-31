# Build for Windows x64. The archive includes neither the user's build path nor a PDB.
$ErrorActionPreference = 'Stop'
$project = Split-Path -Parent $PSScriptRoot
$target = 'x86_64-pc-windows-msvc'
$oldFlags = $env:CARGO_ENCODED_RUSTFLAGS
Push-Location -LiteralPath $project
try {
    $flags = @(
        "--remap-path-prefix=$env:USERPROFILE=profile"
        "--remap-path-prefix=$project=AgentSweep"
        '-Ctarget-feature=+crt-static'
    )
    $env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]31
    cargo build --locked --workspace --release --target $target
    if ($LASTEXITCODE -ne 0) { throw 'Cargo build failed' }
    if ($env:AGENTSWEEP_SIGN) {
        # A script from the signing service. It receives the executables to sign in place.
        $built = 'agentsweep-desktop.exe', 'agentsweep.exe' | ForEach-Object {
            Join-Path (cargo metadata --no-deps --format-version 1 | ConvertFrom-Json).target_directory "$target\release\$_"
        }
        & $env:AGENTSWEEP_SIGN $built
        foreach ($file in $built) {
            if ((Get-AuthenticodeSignature -LiteralPath $file).Status -ne 'Valid') { throw "Invalid signature: $file" }
        }
    }
    python packaging/bundle.py --target $target
    if ($LASTEXITCODE -ne 0) { throw 'Package verification failed' }
}
finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $oldFlags
    Pop-Location
}
