# Installs a pinned Inno Setup in portable mode and puts the path of its compiler
# into the ISCC environment variable of the following steps.
$ErrorActionPreference = 'Stop'
$version = '6.7.4'
$sha256 = 'A549929319F9120716677C685535CA4671E4B937B5FDC87E2585F32D8EB30E8C'
$url = "https://github.com/jrsoftware/issrc/releases/download/is-$($version.Replace('.', '_'))/innosetup-$version.exe"

$setup = Join-Path $env:RUNNER_TEMP "innosetup-$version.exe"
$dir = Join-Path $env:RUNNER_TEMP 'inno'
Invoke-WebRequest $url -OutFile $setup
$actual = (Get-FileHash $setup -Algorithm SHA256).Hash
if ($actual -ne $sha256) {
    throw "Inno Setup $version has the hash $actual, expected $sha256"
}
$signature = Get-AuthenticodeSignature $setup
if ($signature.Status -ne 'Valid') {
    throw "Inno Setup $version is not validly signed: $($signature.Status)"
}
$process = Start-Process $setup -Wait -PassThru -ArgumentList '/VERYSILENT', '/SUPPRESSMSGBOXES',
    '/NORESTART', '/CURRENTUSER', '/PORTABLE=1', "/DIR=$dir"
if ($process.ExitCode -ne 0) {
    throw "Inno Setup $version setup failed with exit code $($process.ExitCode)"
}
"ISCC=$(Join-Path $dir 'ISCC.exe')" >> $env:GITHUB_ENV
