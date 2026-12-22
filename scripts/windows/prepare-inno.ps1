$ErrorActionPreference = 'Stop'
$setup = Join-Path $env:RUNNER_TEMP 'innosetup.exe'
$dir = Join-Path $env:RUNNER_TEMP 'innosetup'
Invoke-WebRequest 'https://github.com/jrsoftware/issrc/releases/download/is-6_7_4/innosetup-6.7.4.exe' -OutFile $setup
if ((Get-FileHash $setup -Algorithm SHA256).Hash -ne 'a549929319f9120716677c685535ca4671e4b937b5fdc87e2585f32d8eb30e8c') {
  throw 'Unexpected Inno Setup digest'
}
$argsList = "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP- /CURRENTUSER /DIR=`"$dir`""
$process = Start-Process $setup -ArgumentList $argsList -Wait -PassThru
if ($process.ExitCode -ne 0 -or !(Test-Path "$dir/ISCC.exe")) { throw 'Inno Setup installation failed' }
"ISCC=$dir\ISCC.exe" >> $env:GITHUB_ENV
