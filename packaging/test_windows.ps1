# A short profile alias can look like another user to the inventory scanner.
$ErrorActionPreference = 'Stop'
if ($env:RUNNER_TEMP) {
    $env:TMP = $env:TEMP = (Get-Item -LiteralPath $env:RUNNER_TEMP).FullName
}

# Elevated runners sometimes assign new files to Administrators. Use the runner
# as default owner in this test process only. Existing permissions stay intact.
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
if ($identity.Owner -ne $identity.User) {
    Write-Host 'Using the runner account as owner for test fixtures.'
    Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
using System.Security.Principal;
public static class FixtureOwner {
    [DllImport("advapi32.dll", SetLastError = true)]
    private static extern bool SetTokenInformation(IntPtr token, int infoClass,
        ref IntPtr owner, int size);

    public static void UseCurrentUser() {
        using (var user = WindowsIdentity.GetCurrent(TokenAccessLevels.Query | TokenAccessLevels.AdjustDefault)) {
            var sid = new byte[user.User.BinaryLength];
            user.User.GetBinaryForm(sid, 0);
            var handle = GCHandle.Alloc(sid, GCHandleType.Pinned);
            try {
                var owner = handle.AddrOfPinnedObject();
                const int TokenOwner = 4;
                if (!SetTokenInformation(user.Token, TokenOwner, ref owner, IntPtr.Size))
                    throw new System.ComponentModel.Win32Exception(Marshal.GetLastWin32Error());
            } finally {
                handle.Free();
            }
        }
    }
}
"@
    [FixtureOwner]::UseCurrentUser()
}
$probe = [IO.Path]::GetTempFileName()
try {
    if ((Get-Acl -LiteralPath $probe).GetOwner([Security.Principal.SecurityIdentifier]) -ne $identity.User) {
        throw 'Windows did not create a user-owned test file.'
    }
} finally {
    Remove-Item -LiteralPath $probe
}
cargo test --workspace --locked
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

# Drive the real window with synthetic data, from scan to purge.
cargo build -p desktop -p cli --locked
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
python packaging/test_desktop.py
exit $LASTEXITCODE
