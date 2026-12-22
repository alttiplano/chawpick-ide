$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:WINDOWS_RUNNER -ne 'github-hosted') {
    throw 'Only run this test on a disposable GitHub-hosted runner'
}

function Invoke-SetupAndWait([string]$File, [string]$LogName) {
    $log = Join-Path $env:RUNNER_TEMP $LogName
    $options = "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP- /LOG=`"$log`""
    $process = Start-Process -FilePath $File -ArgumentList $options -Wait -PassThru
    if ($process.ExitCode -ne 0) {
        if (Test-Path $log) { Get-Content $log -Tail 25 }
        throw "$File exited with code $($process.ExitCode)"
    }
}

$dir = Join-Path $env:LOCALAPPDATA "Programs\$env:APP_ID"
$exe = Join-Path $dir "versions\$env:APP_VERSION\$env:APP_ID.exe"
$link = Join-Path ([Environment]::GetFolderPath('Programs')) "$env:APP_NAME.lnk"
$key = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\$($env:APP_ID)_is1"
if ((Test-Path $dir) -or (Test-Path $link) -or (Test-Path $key)) {
    throw 'Refusing to modify an existing installation'
}

Invoke-SetupAndWait $env:INSTALLER 'install.log'
if ([IO.File]::ReadAllText((Join-Path $dir 'current.txt')) -ne $env:APP_VERSION) {
    throw 'Wrong version selected for native updates'
}
if ((Get-FileHash $exe).Hash -ne (Get-FileHash $env:APP_BINARY).Hash) {
    throw 'Installed program differs from the verified native build'
}
$info = (Get-Item $exe).VersionInfo
if ($info.ProductName -ne $env:APP_NAME -or $info.FileVersion -ne $env:APP_VERSION) {
    throw "Unexpected program resources: $($info.ProductName) $($info.FileVersion)"
}
if ((Get-ItemProperty $key).DisplayVersion -ne $env:APP_VERSION) {
    throw 'Installed version mismatch'
}
if (!(Test-Path $link)) { throw 'Missing Start menu shortcut' }
$shortcut = (New-Object -ComObject WScript.Shell).CreateShortcut($link)
if ($shortcut.TargetPath -ne $exe -or $shortcut.WorkingDirectory -ne $dir) {
    throw 'Incorrect shortcut destination'
}
Write-Host "Verified $exe and $link"
$env:UPGRADE_RUNNER = $env:WINDOWS_RUNNER
python -B -m scripts.release.upgrade
if ($LASTEXITCODE -ne 0) { throw 'Native upgrade failed' }
$newVersion = [IO.File]::ReadAllText((Join-Path $dir 'current.txt'))
$newExe = Join-Path $dir "versions\$newVersion\$env:APP_ID.exe"
$shortcut = (New-Object -ComObject WScript.Shell).CreateShortcut($link)
if ($newVersion -eq $env:APP_VERSION -or $shortcut.TargetPath -ne $newExe -or
    (Get-ItemProperty $key).DisplayVersion -ne $newVersion -or
    (Get-FileHash $newExe).Hash -ne (Get-FileHash $env:APP_BINARY).Hash) {
    throw 'Upgrade did not select the verified replacement'
}
Invoke-SetupAndWait (Join-Path $dir 'unins000.exe') 'uninstall.log'
if ((Test-Path $dir) -or (Test-Path $link) -or (Test-Path $key)) {
    throw 'Uninstall left application files, shortcut or registry metadata'
}
Write-Host 'Verified uninstall'
