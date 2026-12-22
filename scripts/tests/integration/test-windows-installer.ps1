$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:WINDOWS_RUNNER -ne 'github-hosted') {
    throw 'Only run this test on a disposable GitHub-hosted runner'
}

function Invoke-SetupAndWait([string]$File, [string]$LogName, [string]$Extra = '') {
    $log = Join-Path $env:RUNNER_TEMP $LogName
    $options = "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP- $Extra /LOG=`"$log`""
    $process = Start-Process -FilePath $File -ArgumentList $options -Wait -PassThru
    if ($process.ExitCode -ne 0) {
        if (Test-Path $log) { Get-Content $log -Tail 25 }
        throw "$File exited with code $($process.ExitCode)"
    }
}

function Assert-Shortcuts([string]$Exe) {
    $shell = New-Object -ComObject WScript.Shell
    if (!(Test-Path $link) -or (Test-Path $desktop) -ne $custom) {
        throw 'Unexpected Start menu or desktop shortcut selection'
    }
    foreach ($path in @($link, $desktop)) {
        if (Test-Path $path) {
            $shortcut = $shell.CreateShortcut($path)
            if ($shortcut.TargetPath -ne $Exe -or $shortcut.WorkingDirectory -ne $dir) {
                throw "Incorrect shortcut destination for $path"
            }
        }
    }
    if (Get-Process -Name $env:APP_ID -ErrorAction SilentlyContinue) {
        throw 'Silent setup launched the editor'
    }
}

$link = Join-Path ([Environment]::GetFolderPath('Programs')) "$env:APP_NAME.lnk"
$desktop = Join-Path ([Environment]::GetFolderPath('DesktopDirectory')) "$env:APP_NAME.lnk"
$key = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\$($env:APP_ID)_is1"
# Building the next version reuses the Cargo output directory.
$originalHash = (Get-FileHash $env:APP_BINARY).Hash
foreach ($mode in @('default', 'custom', 'recovery')) {
    $custom = $mode -ne 'default'
    if ($mode -eq 'recovery') { $env:TEST_FAILED_LAUNCH = '1' }
    $dir = Join-Path $env:LOCALAPPDATA "Programs\$env:APP_ID"
    $extra = ''
    if ($custom) {
        $dir = Join-Path $env:RUNNER_TEMP "xyz test\$env:APP_ID"
        $extra = "/DIR=`"$dir`" /TASKS=desktopicon"
    }
    $exe = Join-Path $dir "versions\$env:APP_VERSION\$env:APP_ID.exe"
    if ((Test-Path $dir) -or (Test-Path $link) -or (Test-Path $desktop) -or (Test-Path $key)) {
        throw 'Refusing to modify an existing installation'
    }
    Invoke-SetupAndWait $env:INSTALLER 'install.log' $extra
    $env:TEST_INSTALL_ROOT = $dir
    if ([IO.File]::ReadAllText((Join-Path $dir 'current.txt')) -ne $env:APP_VERSION) {
        throw 'Wrong version selected for native updates'
    }
    if ((Get-FileHash $exe).Hash -ne $originalHash) {
        throw 'Installed program differs from the verified native build'
    }
    $info = (Get-Item $exe).VersionInfo
    if ($info.ProductName -ne $env:APP_NAME -or $info.FileVersion -ne $env:APP_VERSION) {
        throw "Unexpected program resources: $($info.ProductName) $($info.FileVersion)"
    }
    if ((Get-ItemProperty $key).DisplayVersion -ne $env:APP_VERSION) {
        throw 'Installed version mismatch'
    }
    Assert-Shortcuts $exe
    Write-Host "Verified $exe and $link"
    $env:UPGRADE_RUNNER = $env:WINDOWS_RUNNER
    python -B -m scripts.release.upgrade
    if ($LASTEXITCODE -ne 0) { throw 'Native upgrade failed' }
    $newVersion = [IO.File]::ReadAllText((Join-Path $dir 'current.txt'))
    $newExe = Join-Path $dir "versions\$newVersion\$env:APP_ID.exe"
    Assert-Shortcuts $newExe
    if ($mode -eq 'recovery') {
        if ($newVersion -ne $env:APP_VERSION -or (Get-ItemProperty $key).DisplayVersion -ne $env:APP_VERSION -or
            (Get-FileHash $newExe).Hash -ne $originalHash) {
            throw 'Recovery did not restore the previous installation'
        }
    } elseif ($newVersion -eq $env:APP_VERSION -or
        (Get-ItemProperty $key).DisplayVersion -ne $newVersion -or
        (Get-FileHash $newExe).Hash -ne (Get-FileHash $env:APP_BINARY).Hash) {
        throw 'Upgrade did not select the verified replacement'
    }
    Invoke-SetupAndWait (Join-Path $dir 'unins000.exe') 'uninstall.log'
    if ((Test-Path $dir) -or (Test-Path $link) -or (Test-Path $desktop) -or (Test-Path $key)) {
        throw 'Uninstall left application files, shortcut or registry metadata'
    }
    Write-Host 'Verified uninstall'
}
