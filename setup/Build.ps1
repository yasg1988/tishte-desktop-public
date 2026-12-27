param([Parameter(Mandatory)][string]$Desktop,[string[]]$UpgradeFrom=@())
$ErrorActionPreference='Stop'
$Desktop=(Resolve-Path -LiteralPath $Desktop).Path
$previous=@($UpgradeFrom|ForEach-Object {(Resolve-Path -LiteralPath $_).Path})
$product=(Get-Item -LiteralPath $Desktop).VersionInfo
if($product.ProductVersion -ne '0.7.1' -or $product.OriginalFilename -ne 'Tishte.exe'){
 throw 'Expected a release Tishte Desktop 0.7.1 executable. Check the Desktop input.'
}
Set-Location (Split-Path $PSScriptRoot)
$csc="$env:windir\Microsoft.NET\Framework\v4.0.30319\csc.exe"
New-Item dist -ItemType Directory -Force|Out-Null
$common=@('/nologo','/utf8output','/target:winexe','/optimize+','/platform:x86','/codepage:65001','/win32icon:assets\tishte.ico','/resource:assets\icon.png,star','/resource:assets\TishteSans-Regular-v1100.ttf,sans','/resource:assets\TishteSerif-Bold-v1100.ttf,serif','/resource:assets\CREDITS.txt,credits')
$walls=0..49|ForEach-Object {"/resource:assets\themes\$_.jpg,wall$_"}
foreach($version in 'Lite','Legacy'){
 & $csc @common @walls "/define:$($version.ToUpperInvariant())" "/out:dist\Tishte-$version.exe" setup\Glass.cs setup\Compact.cs
 if($LASTEXITCODE){throw $version}
}
& $csc @common /reference:System.Management.dll "/resource:$Desktop,Desktop" /resource:dist\Tishte-Lite.exe,Lite /resource:dist\Tishte-Legacy.exe,Legacy /resource:assets\themes\8.jpg,cover /out:dist\Tishte-Setup.exe setup\Glass.cs setup\Setup.cs
if($LASTEXITCODE){throw 'Setup'}
if((Get-Item dist\Tishte-Setup.exe).VersionInfo.ProductVersion -ne $product.ProductVersion){throw 'Setup/Desktop version mismatch'}
foreach($edition in 'Setup','Lite','Legacy'){
 foreach($arg in '--check','--preview'){
  $p=Start-Process -FilePath "$pwd\dist\Tishte-$edition.exe" -ArgumentList $arg -PassThru -WindowStyle Hidden
  if(!$p.WaitForExit(30000) -or $p.ExitCode -ne 0){throw "$edition $arg returned $($p.ExitCode)"}
 }
}
foreach($path in $previous){
 $p=Start-Process -FilePath "$pwd\dist\Tishte-Setup.exe" -ArgumentList '--check-upgrade',('"{0}"' -f $path) -PassThru -WindowStyle Hidden
 if(!$p.WaitForExit(45000) -or $p.ExitCode -ne 0){throw "Upgrade test $path returned $($p.ExitCode)"}
}
Get-ChildItem dist\Tishte-*.exe|Select-Object Name,Length
