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

# From the start of the program until it can be used, and what it needs once it is idle.
# Both versions say when they are ready by writing the file named in NSP_BENCH_OUT.
function Measure-App($name, $exe) {
    $marker = Join-Path ([IO.Path]::GetTempPath()) "nsp-ready.txt"
    $env:NSP_BENCH_OUT = $marker
    $times = foreach ($i in 1..8) {
        Remove-Item $marker -ErrorAction SilentlyContinue
        $clock = [Diagnostics.Stopwatch]::StartNew()
        $p = Start-Process $exe -PassThru
        while (-not (Test-Path $marker) -and $clock.ElapsedMilliseconds -lt 30000) { Start-Sleep -Milliseconds 2 }
        $clock.ElapsedMilliseconds
        if ($i -eq 8) {
            $script:phases = Get-Content $marker -Raw
            Start-Sleep 4
            # Version 1 runs its page in processes of the web view.
            $all = Get-CimInstance Win32_Process
            $ids = @($p.Id)
            do { $n = $ids.Count; $ids = @($all | Where-Object { $_.ProcessId -in $ids -or $_.ParentProcessId -in $ids } | ForEach-Object ProcessId) } while ($ids.Count -gt $n)
            $script:memory = (Get-Process -Id $ids | Measure-Object PrivateMemorySize64 -Sum).Sum / 1MB
            $script:processes = $ids.Count
        }
        Stop-Process $p -Force
        $p.WaitForExit()
        Start-Sleep -Milliseconds 500
    }
    $env:NSP_BENCH_OUT = $null
    # The first start fills the caches of the system.
    $sorted = $times | Select-Object -Skip 1 | Sort-Object
    $size = (Get-ChildItem (Split-Path $exe) -Recurse -File | Measure-Object Length -Sum).Sum / 1MB
    $line = "{0}: ready in {1} ms (of {2}), {3:n0} MB of memory in {4} processes, {5:n1} MB installed; its own clock: {6}" -f $name, $sorted[3], ($times -join " "), $memory, $processes, $size, $phases
    Write-Host $line
    Add-Content (Join-Path $out "windows-measured.txt") $line
}

function Get-Owner($type) {
    (Get-ItemProperty "Registry::HKEY_CLASSES_ROOT\.$type" -ErrorAction SilentlyContinue).'(default)'
}
$ownerOfText = Get-Owner "txt"

# People come from version 1, so start there: the published installer of 1.0.1.
$old = Join-Path ([IO.Path]::GetTempPath()) "nsp-1.0.1-setup.exe"
$url = "https://github.com/sosakib/NotepadSuperPlus/releases/download/v1.0.1/Notepad.Super.Plus_1.0.1_x64-setup.exe"
Invoke-WebRequest $url -OutFile $old
$hash = (Get-FileHash $old -Algorithm SHA256).Hash
Check "version 1 is the published one" ($hash -eq "7fbef1ea1cde583e6b47a6957da518d0fc9630ece3822086711364e0c6138fd7")
Start-Process $old -ArgumentList "/S" -Wait
$entry = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Notepad Super Plus"
Check "version 1 is installed" ((Get-ItemProperty $entry).DisplayVersion -eq "1.0.1")
$oldDir = (Get-ItemProperty $entry).InstallLocation.Trim('"')
$oldFiles = Get-ChildItem $oldDir -Recurse -File | ForEach-Object FullName
Write-Host "version 1 was in ${oldDir}:" $oldFiles
$oldExe = $oldFiles | Where-Object { $_ -like "*.exe" -and $_ -notlike "*uninstall*" } | Select-Object -First 1
Measure-App "Version 1.0.1" $oldExe

$setup = Get-Item "dist/*-setup.exe"
$p = Start-Process $setup -ArgumentList "/S" -Wait -PassThru
Check "setup finished" ($p.ExitCode -eq 0)
$dir = Join-Path $env:LOCALAPPDATA "Notepad Super Plus"
$exe = Join-Path $dir "notepad-super-plus.exe"
Check "the program is there" (Test-Path $exe)

Check "it took the place of version 1" ((Get-ItemProperty $entry).DisplayVersion -like "2.*")
$kept = @("notepad-super-plus.exe", "uninstall.exe")
$left = $oldFiles | Where-Object { (Test-Path $_) -and ((Split-Path $_ -Leaf) -notin $kept) }
Check "nothing of version 1 is left: $left" (-not $left)

$classes = "HKCU:\Software\Classes"
$icon = (Get-ItemProperty "$classes\NotepadSuperPlus.md\DefaultIcon").'(default)'
Check "Markdown has its own icon" ((Test-Path $icon) -and $icon.EndsWith("md.ico"))
Check "Rust files are offered" ((Get-Item "$classes\.rs\OpenWithProgids").Property -contains "NotepadSuperPlus.rs")
Check "the context menu has an entry" (Test-Path "$classes\SystemFileAssociations\.json\shell\NotepadSuperPlus\command")
Check "text files belong to $ownerOfText again" ($ownerOfText -and (Get-Owner "txt") -eq $ownerOfText)

$data = Join-Path $env:APPDATA "app.notepadsuperplus"
New-Item -ItemType Directory -Force $data | Out-Null
Set-Content (Join-Path $data "session.json") '{"viewMode":"split"}'
$demo = (Resolve-Path "packaging/demo.md").Path
$command = (Get-ItemProperty "$classes\NotepadSuperPlus.md\shell\open\command").'(default)'
Check "the command names the program" ($command -eq "`"$exe`" `"%1`"")
$env:NSP_LOG = "info,eframe=debug,egui_wgpu=debug,wgpu_core=debug"
$log = Join-Path $out "windows-log.txt"
$app = Start-Process $exe -ArgumentList "`"$demo`"" -PassThru -RedirectStandardError $log
$arrived = $false
foreach ($i in 1..100) {
    Start-Sleep -Milliseconds 300
    if ($app.HasExited) { throw "it closed with code $($app.ExitCode)" }
    if (Select-String -Quiet "demo.md" (Join-Path $data "session.json")) { $arrived = $true; break }
}
Start-Sleep 3
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
function Picture($name) {
    $screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $picture = New-Object System.Drawing.Bitmap $screen.Width, $screen.Height
    $graphics = [System.Drawing.Graphics]::FromImage($picture)
    $graphics.CopyFromScreen($screen.Location, [System.Drawing.Point]::Empty, $screen.Size)
    $picture.Save((Join-Path $out $name))
}
Picture "windows.png"
Check "the file arrived" $arrived

# The taskbar asks the window for its icon.
$user32 = Add-Type -PassThru -Name User32 -Namespace Smoke -MemberDefinition @"
[DllImport("user32.dll")]
public static extern IntPtr SendMessageW(IntPtr window, uint message, IntPtr w, IntPtr l);
"@
$app.Refresh()
$icons = 0..2 | ForEach-Object { $user32::SendMessageW($app.MainWindowHandle, 0x7F, [IntPtr]$_, [IntPtr]96) }
Write-Host "icons of the window (small, big, small for the taskbar): $icons"
Start-Sleep 8
Picture "windows-later.png"

# A second start hands its file to the first and ends.
$second = Start-Process $exe -ArgumentList "`"$((Resolve-Path README.md).Path)`"" -PassThru
Check "a second start ends" ($second.WaitForExit(15000))
Check "the first is still open" (-not $app.HasExited)
$app.CloseMainWindow() | Out-Null
Check "it closes" ($app.WaitForExit(15000))
Check "it closed well" ($app.ExitCode -eq 0)
Check "the second file arrived" (Select-String -Quiet "README.md" (Join-Path $data "session.json"))

Remove-Item (Join-Path $data "session.json")
Measure-App "This version" $exe

# Real glass, drawn with Direct3D whatever the machine is.
Set-Content (Join-Path $data "config.toml") 'theme = "liquid-glass"'
$env:NSP_GLASS = "on"
$env:NSP_LOG = "info"
$app = Start-Process $exe -ArgumentList "`"$demo`"" -PassThru -RedirectStandardError (Join-Path $out "windows-glass-log.txt")
Start-Sleep 6
Picture "windows-glass.png"
Check "it runs with real glass" (-not $app.HasExited)
$app.CloseMainWindow() | Out-Null
Check "it closes with real glass" ($app.WaitForExit(15000) -and $app.ExitCode -eq 0)
$env:NSP_GLASS = $null

Start-Process (Join-Path $dir "uninstall.exe") -ArgumentList "/S" -Wait
foreach ($i in 1..50) { if (-not (Test-Path $dir)) { break }; Start-Sleep -Milliseconds 200 }
Check "the program is gone" (-not (Test-Path $dir))
Check "the types are gone" (-not (Get-ChildItem $classes | Where-Object { $_.PSChildName -like "NotepadSuperPlus.*" }))
Check "text files still belong to $ownerOfText" ((Get-Owner "txt") -eq $ownerOfText)
Check "the menu entries are gone" (-not (Test-Path "$classes\SystemFileAssociations\.json\shell\NotepadSuperPlus"))
Check "settings stay" (Test-Path (Join-Path $data "window.ron"))
Write-Host "The Windows package works."
