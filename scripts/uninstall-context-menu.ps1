$ErrorActionPreference = "Stop"

$hkcu = [Microsoft.Win32.Registry]::CurrentUser
$subKeys = @(
    "Software\Classes\*\shell\RustyRAR.Compress",
    "Software\Classes\Directory\shell\RustyRAR.Compress",
    "Software\Classes\Applications\rustyrar-desktop.exe"
)

foreach ($ext in @(".zip", ".rar", ".7z", ".tar", ".gz", ".tgz", ".zst")) {
    # File type of this extension, and its "Open with" offer
    $subKeys += "Software\Classes\RustyRAR$ext"
    try {
        $offer = $hkcu.OpenSubKey("Software\Classes\$ext\OpenWithProgids", $true)
        if ($offer) {
            $offer.DeleteValue("RustyRAR$ext", $false)
            $offer.Dispose()
        }
    } catch { }
    # Current layout: one "RustyRAR" submenu per extension
    $subKeys += "Software\Classes\SystemFileAssociations\$ext\shell\RustyRAR"
    # Older layout: three flat entries per extension
    $subKeys += "Software\Classes\SystemFileAssociations\$ext\shell\RustyRAR.Open"
    $subKeys += "Software\Classes\SystemFileAssociations\$ext\shell\RustyRAR.ExtractHere"
    $subKeys += "Software\Classes\SystemFileAssociations\$ext\shell\RustyRAR.ExtractFolder"
}

# Default apps entry
$subKeys += "Software\RustyRAR\Capabilities"
try {
    $registered = $hkcu.OpenSubKey("Software\RegisteredApplications", $true)
    if ($registered) {
        $registered.DeleteValue("RustyRAR", $false)
        $registered.Dispose()
    }
} catch { }

foreach ($k in $subKeys) {
    $hkcu.DeleteSubKeyTree($k, $false)
}

Write-Host "Removed RustyRAR per-user Explorer context menu entries from HKCU."
