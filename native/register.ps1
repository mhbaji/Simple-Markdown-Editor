# Daftarkan Simple Editor Markdown agar muncul di "Buka dengan" dan Default apps.
# Hanya untuk akun Windows ini (HKCU), tidak butuh Administrator.
#   Pasang : powershell -ExecutionPolicy Bypass -File register.ps1
#   Lepas  : powershell -ExecutionPolicy Bypass -File register.ps1 -Remove
param(
    [string]$Exe = (Join-Path $PSScriptRoot 'target\release\simple-md.exe'),
    [switch]$Remove
)
$ErrorActionPreference = 'Stop'

$exts = '.md', '.markdown', '.txt', '.log', '.json', '.csv', '.tsv', '.svg', '.html', '.htm',
        '.xml', '.yaml', '.yml', '.toml', '.ini', '.py', '.ino', '.js', '.ts', '.rs', '.c', '.cpp', '.h'
$appName = 'Simple Editor Markdown'
$progId = 'SimpleEditorMarkdown.File'
$dir = Join-Path $env:LOCALAPPDATA 'Programs\SimpleEditorMarkdown'
$target = Join-Path $dir 'simple-md.exe'
$hkcu = [Microsoft.Win32.Registry]::CurrentUser
$shortcut = Join-Path ([Environment]::GetFolderPath('Programs')) "$appName.lnk"

function Set-Key($path, $name, $value) {
    $key = $hkcu.CreateSubKey($path)   # tidak menghapus isi yang sudah ada
    $key.SetValue($name, $value)
    $key.Close()
}

if ($Remove) {
    foreach ($ext in $exts) {
        $key = $hkcu.OpenSubKey("Software\Classes\$ext\OpenWithProgids", $true)
        if ($key) { $key.DeleteValue($progId, $false); $key.Close() }
    }
    $hkcu.DeleteSubKeyTree("Software\Classes\$progId", $false)
    $hkcu.DeleteSubKeyTree('Software\Classes\Applications\simple-md.exe', $false)
    $hkcu.DeleteSubKeyTree('Software\SimpleEditorMarkdown', $false)
    $key = $hkcu.OpenSubKey('Software\RegisteredApplications', $true)
    if ($key) { $key.DeleteValue($appName, $false); $key.Close() }
    if (Test-Path $shortcut) { Remove-Item $shortcut }
    Write-Host "Pendaftaran dilepas. File program di $dir bisa dihapus manual."
    return
}

if (-not (Test-Path $Exe)) {
    throw "Tidak menemukan $Exe. Jalankan 'cargo build --release' dulu, atau beri -Exe <lokasi simple-md.exe>."
}
New-Item -ItemType Directory -Force $dir | Out-Null
try {
    Copy-Item $Exe $target -Force
} catch {
    throw "Gagal menyalin. Tutup dulu semua jendela $appName, lalu jalankan skrip ini lagi."
}
$command = "`"$target`" `"%1`""

Set-Key "Software\Classes\$progId" '' "Dokumen $appName"
Set-Key "Software\Classes\$progId\DefaultIcon" '' "$target,0"
Set-Key "Software\Classes\$progId\shell\open\command" '' $command
Set-Key 'Software\Classes\Applications\simple-md.exe' 'FriendlyAppName' $appName
Set-Key 'Software\Classes\Applications\simple-md.exe\shell\open\command' '' $command
Set-Key 'Software\SimpleEditorMarkdown\Capabilities' 'ApplicationName' $appName
Set-Key 'Software\SimpleEditorMarkdown\Capabilities' 'ApplicationDescription' 'Editor teks ringan'
foreach ($ext in $exts) {
    Set-Key "Software\Classes\$ext\OpenWithProgids" $progId ''
    Set-Key 'Software\Classes\Applications\simple-md.exe\SupportedTypes' $ext ''
    Set-Key 'Software\SimpleEditorMarkdown\Capabilities\FileAssociations' $ext $progId
}
Set-Key 'Software\RegisteredApplications' $appName 'Software\SimpleEditorMarkdown\Capabilities'

# Pintasan di Start Menu.
$link = (New-Object -ComObject WScript.Shell).CreateShortcut($shortcut)
$link.TargetPath = $target
$link.WorkingDirectory = $env:USERPROFILE
$link.Description = 'Editor teks ringan'
$link.Save()

Write-Host "Terpasang di $target"
Write-Host "Pintasan Start Menu: $shortcut"
Write-Host "Sekarang pilih sendiri sebagai default di Settings > Apps > Default apps > $appName."
