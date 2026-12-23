# Installs with the setup program, checks what it registered, opens a file by its type,
# takes a picture, and removes it all again.
$ErrorActionPreference = "Stop"
Set-Location (Join-Path $PSScriptRoot "../..")
$out = Join-Path (Get-Location) "target/smoke"
New-Item -ItemType Directory -Force $out | Out-Null

function Check($what, $ok) {
    if (-not $ok) { throw "failed: $what" }
    Write-Host "ok: $what"
}

$setup = Get-Item "dist/*-setup.exe"
$p = Start-Process $setup -ArgumentList "/S" -Wait -PassThru
Check "setup finished" ($p.ExitCode -eq 0)
$dir = Join-Path $env:LOCALAPPDATA "Notepad Super Plus"
$exe = Join-Path $dir "notepad-super-plus.exe"
Check "the program is there" (Test-Path $exe)

$classes = "HKCU:\Software\Classes"
$icon = (Get-ItemProperty "$classes\NotepadSuperPlus.md\DefaultIcon").'(default)'
Check "Markdown has its own icon" ((Test-Path $icon) -and $icon.EndsWith("md.ico"))
Check "Rust files are offered" ((Get-Item "$classes\.rs\OpenWithProgids").Property -contains "NotepadSuperPlus.rs")
Check "the context menu has an entry" (Test-Path "$classes\SystemFileAssociations\.json\shell\NotepadSuperPlus\command")
$text = (Get-ItemProperty "Registry::HKEY_CLASSES_ROOT\.txt" -ErrorAction SilentlyContinue).'(default)'
Check "text files keep their owner" ($text -ne "NotepadSuperPlus.txt")

$data = Join-Path $env:APPDATA "app.notepadsuperplus"
New-Item -ItemType Directory -Force $data | Out-Null
Set-Content (Join-Path $data "session.json") '{"viewMode":"split"}'
$demo = (Resolve-Path "packaging/demo.md").Path
$command = (Get-ItemProperty "$classes\NotepadSuperPlus.md\shell\open\command").'(default)'
Check "the command names the program" ($command -eq "`"$exe`" `"%1`"")
$app = Start-Process $exe -ArgumentList "`"$demo`"" -PassThru
$arrived = $false
foreach ($i in 1..100) {
    Start-Sleep -Milliseconds 300
    if ($app.HasExited) { throw "it closed with code $($app.ExitCode)" }
    if (Select-String -Quiet "demo.md" (Join-Path $data "session.json")) { $arrived = $true; break }
}
Start-Sleep 3
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$picture = New-Object System.Drawing.Bitmap $screen.Width, $screen.Height
$graphics = [System.Drawing.Graphics]::FromImage($picture)
$graphics.CopyFromScreen($screen.Location, [System.Drawing.Point]::Empty, $screen.Size)
$picture.Save((Join-Path $out "windows.png"))
Check "the file arrived" $arrived

# A second start hands its file to the first and ends.
$second = Start-Process $exe -ArgumentList "`"$((Resolve-Path README.md).Path)`"" -PassThru
Check "a second start ends" ($second.WaitForExit(15000))
Check "the first is still open" (-not $app.HasExited)
$app.CloseMainWindow() | Out-Null
Check "it closes" ($app.WaitForExit(15000))
Check "it closed well" ($app.ExitCode -eq 0)
Check "the second file arrived" (Select-String -Quiet "README.md" (Join-Path $data "session.json"))

Start-Process (Join-Path $dir "uninstall.exe") -ArgumentList "/S" -Wait
foreach ($i in 1..50) { if (-not (Test-Path $dir)) { break }; Start-Sleep -Milliseconds 200 }
Check "the program is gone" (-not (Test-Path $dir))
Check "the types are gone" (-not (Get-ChildItem $classes | Where-Object { $_.PSChildName -like "NotepadSuperPlus.*" }))
Check "the menu entries are gone" (-not (Test-Path "$classes\SystemFileAssociations\.json\shell\NotepadSuperPlus"))
Check "settings stay" (Test-Path (Join-Path $data "session.json"))
Write-Host "The Windows package works."
