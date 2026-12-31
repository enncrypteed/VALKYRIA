# Windows-only QA. Builds a disposable per-user product with its own registry
# keys and shortcuts and removes it by its exact product code in finally.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Wix,
    [Parameter(Mandatory)][string]$Work,
    [string]$Client = (Join-Path $PSScriptRoot '../../../Build/Client'),
    [switch]$CheckBundle
)
$ErrorActionPreference = 'Stop'
$root = [IO.Path]::GetFullPath($Work)
$source = [IO.Path]::GetFullPath($Client)
$id = [Guid]::NewGuid().ToString('N')
$name = "VALKYRIA-QA-$id"
$workDir = (New-Item -ItemType Directory -Path (Join-Path $root $name)).FullName
$destination = Join-Path $workDir 'Тест игры'
$product = [Guid]::NewGuid().ToString('B').ToUpperInvariant()
$upgrade = [Guid]::NewGuid().ToString('B').ToUpperInvariant()
$wxs = Join-Path $workDir 'Test.wxs'
$msi = Join-Path $workDir 'Test.msi'
$icon = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '../../branding/launcher.ico'))
$fonts = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '../../crates/valkyria-launcher/ui/fonts'))
$manifest = Get-Content -LiteralPath (Join-Path $PSScriptRoot '../../crates/valkyria-launcher/Cargo.toml') -Raw
if ($manifest -notmatch '(?m)^version\s*=\s*"([0-9]+\.[0-9]+\.[0-9]+)"') {throw 'Launcher version missing'}
$version = $Matches[1]
$template = Get-Content -LiteralPath (Join-Path $PSScriptRoot 'Product.wxs') -Raw
$template = $template.Replace('Name="VALKYRIA"', ('Name="' + $name + '"'))
$template = $template.Replace('Software\VALKYRIA\Installer', ('Software\' + $name + '\Installer'))
$template = $template.Replace('9164014A-8A93-4435-A194-ED71D99ED7F9', $upgrade)
foreach ($guid in [regex]::Matches($template,'Guid="([0-9A-F-]+)"')) {
    $template = $template.Replace($guid.Groups[1].Value, [Guid]::NewGuid().ToString('D').ToUpperInvariant())
}
[IO.File]::WriteAllText($wxs, $template)
& $Wix build $wxs -arch x64 -d "Version=$version" -d "Client=$source" -d "Icon=$icon" -d "Fonts=$fonts" -d "Product=$product" -cc "$root\cabs" -o $msi
if ($LASTEXITCODE) {throw 'Could not compile test MSI'}
function Invoke-SetupCheck([string]$Operation,[string]$Target,[string]$Log,[string[]]$Properties) {
    $logPath = Join-Path $workDir $Log
    $arguments = @($Operation, ('"{0}"' -f $Target),'/qn','/norestart','/L*v',('"{0}"' -f $logPath)) + $Properties
    $proc = Start-Process -FilePath "$env:SystemRoot\System32\msiexec.exe" -WindowStyle Hidden -ArgumentList $arguments -PassThru -Wait
    if ($proc.ExitCode -ne 0) {throw "Windows Installer returned $($proc.ExitCode). See $logPath"}
}
$second = [Guid]::NewGuid().ToString('B').ToUpperInvariant()
$alternate = Join-Path $workDir 'Move.msi'
& $Wix build $wxs -arch x64 -d "Version=$version" -d "Client=$source" -d "Icon=$icon" -d "Fonts=$fonts" -d "Product=$second" -cc "$root\cabs" -o $alternate
if ($LASTEXITCODE) {throw 'Could not compile relocation MSI'}
$registry = "HKCU:\Software\$name\Installer"
$payload = @('VALKYRIA Launcher.exe','valkyria-muninn.exe','LICENSE','LICENSE.ru.txt',
             'geologica-OFL.txt','Inter-OFL.txt','Manrope-OFL.txt','onest-OFL.txt','Unbounded-OFL.txt')
function Get-ExpectedPayloadHash([string]$FileName) {
    $folder = if ($FileName -eq 'Unbounded-OFL.txt') { $fonts } else { $source }
    (Get-FileHash -LiteralPath (Join-Path $folder $FileName)).Hash
}
$location = 'INSTALLFOLDER="{0}"' -f $destination
$desktopDir = [Environment]::GetFolderPath('DesktopDirectory')
$startDir = [Environment]::GetFolderPath('Programs')
try {
    Invoke-SetupCheck '/i' $msi 'install.log' (@($location,'DESKTOPLINK=1','STARTLINK=1'))
    if ((Get-ItemPropertyValue -LiteralPath $registry -Name Product) -ne $product) {throw 'Test registration missing'}
    foreach ($file in $payload) {
        if ((Get-ExpectedPayloadHash $file) -ne
            (Get-FileHash -LiteralPath (Join-Path $destination $file)).Hash) {throw "File differs: $file"}
    }
    Write-Output 'All installed file hashes match.'
    if ($CheckBundle) {
        $check = Start-Process -FilePath (Join-Path $destination 'VALKYRIA Launcher.exe') -ArgumentList '--check-bundle' -WorkingDirectory $workDir -WindowStyle Hidden -PassThru
        if (!$check.WaitForExit(30000)) {
            $check.Kill()
            $check.WaitForExit()
            throw 'Launcher bundle check timed out'
        }
        if ($check.ExitCode -ne 0) {throw "Launcher bundle check failed with code $($check.ExitCode)"}
        Write-Output 'Installed launcher found and verified the game executable.'
    }
    $links = @($desktopDir,$startDir) | ForEach-Object {Join-Path $_ "$name.lnk"}
    $shell = New-Object -ComObject Shell.Application
    foreach ($link in $links) {
        if (!(Test-Path -LiteralPath $link)) {throw "Missing shortcut $link"}
        $item = $shell.NameSpace((Split-Path -Parent $link)).ParseName((Split-Path -Leaf $link))
        $actual = $item.GetLink.Path
        $expected = Join-Path $destination 'VALKYRIA Launcher.exe'
        if ($actual -ne $expected) {throw "Shortcut target mismatch '$actual' wanted '$expected'"}
    }
    Write-Output 'Desktop and Start menu shortcut targets verified.'
    $prefs = New-Item -ItemType Directory -Force -Path (Join-Path $destination '.local')
    $sentinel = Join-Path $prefs.FullName 'qa.txt'
    [IO.File]::WriteAllText($sentinel,$id)
    Invoke-SetupCheck '/i' $msi 'repair.log' (@($location,'DESKTOPLINK=0','STARTLINK=1','REINSTALL=ALL','REINSTALLMODE=amus'))
    if ((Test-Path -LiteralPath $links[0]) -or !(Test-Path -LiteralPath $links[1])) {throw 'Repair did not apply shortcut change'}
    Write-Output 'Repair and shortcut change verified.'
    $original = $destination
    $relocated = Join-Path $workDir 'Moved Тест'
    foreach ($step in @(
        @{Target=$relocated; Code=$second; Package=$alternate; Log='move.log'},
        @{Target=$original; Code=$product; Package=$msi; Log='return.log'}
    )) {
        $location = 'INSTALLFOLDER="{0}"' -f $step.Target
        Invoke-SetupCheck '/i' $step.Package $step.Log @($location,'DESKTOPLINK=1','STARTLINK=1')
        $entry = Get-ItemProperty -LiteralPath $registry
        if ($entry.Product -ne $step.Code -or $entry.Location.TrimEnd('\') -ne $step.Target) {throw 'Wrong relocation registration'}
        foreach ($file in $payload) {
            if (Test-Path -LiteralPath (Join-Path $destination $file)) {throw "Relocation left $file behind"}
            if ((Get-ExpectedPayloadHash $file) -ne
                (Get-FileHash -LiteralPath (Join-Path $step.Target $file)).Hash) {throw "Relocated file differs: $file"}
        }
        foreach ($link in $links) {
            $item = $shell.NameSpace((Split-Path -Parent $link)).ParseName((Split-Path -Leaf $link))
            if ($item.GetLink.Path -ne (Join-Path $step.Target $payload[0])) {throw "Relocated shortcut mismatch: $link"}
        }
        if ([IO.File]::ReadAllText($sentinel) -ne $id) {throw 'Relocation changed user data'}
        $destination = $step.Target
    }
    Write-Output 'Relocation and return verified for both package identities.'
} finally {
    $registered = (Get-ItemProperty -LiteralPath $registry -ErrorAction SilentlyContinue).Product
    if ($registered -in @($product, $second)) { Invoke-SetupCheck '/x' $registered 'uninstall.log' @() }
}
if ((Test-Path -LiteralPath $registry) -and (Get-ItemProperty -LiteralPath $registry).Product) {throw 'Product still registered'}
foreach ($file in $payload) {
    if (Test-Path -LiteralPath (Join-Path $destination $file)) {throw "Uninstall left $file"}
}
foreach ($link in $links) {
    if (Test-Path -LiteralPath $link) {throw "Uninstall left $link"}
}
if ([IO.File]::ReadAllText($sentinel) -ne $id) {throw 'Uninstall changed user data'}
Write-Output 'Uninstall removed the program and preserved the user-data fixture.'
