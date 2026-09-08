[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [ValidateNotNullOrEmpty()]
    [string]$CacheDirectory,

    [switch]$Download
)

$ErrorActionPreference = 'Stop'

# These values are pinned to lindera-unidic 6.0.0's build.rs.  Lindera also
# verifies its published MD5, but this provisioning boundary uses SHA-256 and
# the expected byte count before it publishes an archive into the cache.
$archiveName = 'unidic-mecab-2.1.2.tar.gz'
$archiveUri = 'https://Lindera.dev/unidic-mecab-2.1.2.tar.gz'
$archiveSha256 = '24ac75fe4e44d973b55e65847c35fa4aec2db7a41a07b49ca125146db9fc1189'
$archiveBytes = 140515741L
$cacheKey = '6.0.0-fmt2'

function Assert-NativeWindowsPath([string]$Path, [string]$Label) {
    if (-not [System.IO.Path]::IsPathRooted($Path) -or $Path -notmatch '^[A-Za-z]:\\') {
        throw "$Label must be an absolute drive-letter Windows path, for example B:\cache. Received: $Path"
    }
}

function Assert-NoReparsePoint([string]$Path, [string]$Label) {
    $item = Get-Item -LiteralPath $Path -Force -ErrorAction Stop
    if (($item.Attributes -band [System.IO.FileAttributes]::ReparsePoint) -ne 0) {
        throw "$Label must not be a junction, symlink, or other reparse point: $Path"
    }
}

function Ensure-RegularDirectory([string]$Path, [string]$Label) {
    if (Test-Path -LiteralPath $Path) {
        $item = Get-Item -LiteralPath $Path -Force -ErrorAction Stop
        if (-not $item.PSIsContainer) {
            throw "$Label must be a directory, not a file: $Path"
        }
        Assert-NoReparsePoint $Path $Label
        return
    }

    [System.IO.Directory]::CreateDirectory($Path) | Out-Null
    Assert-NoReparsePoint $Path $Label
}

function Assert-Archive([string]$Path) {
    $item = Get-Item -LiteralPath $Path -Force -ErrorAction Stop
    if ($item.PSIsContainer -or (($item.Attributes -band [System.IO.FileAttributes]::ReparsePoint) -ne 0)) {
        throw "Dictionary archive path is not a regular file: $Path"
    }
    if ($item.Length -ne $archiveBytes) {
        throw "Dictionary archive has $($item.Length) bytes; expected $archiveBytes. Refusing to overwrite or use it: $Path"
    }
    $actual = (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($actual -ne $archiveSha256) {
        throw "Dictionary archive SHA-256 mismatch. Expected $archiveSha256, got $actual. Refusing to overwrite or use it: $Path"
    }
}

Assert-NativeWindowsPath $CacheDirectory 'CacheDirectory'
$cacheRoot = [System.IO.Path]::GetFullPath($CacheDirectory)
if ($cacheRoot.TrimEnd('\') -eq ([System.IO.Path]::GetPathRoot($cacheRoot).TrimEnd('\'))) {
    throw "CacheDirectory must name a dedicated directory, not a drive root: $cacheRoot"
}

Ensure-RegularDirectory $cacheRoot 'CacheDirectory'

$versionDirectory = Join-Path $cacheRoot $cacheKey
Ensure-RegularDirectory $versionDirectory 'Dictionary cache directory'

$destination = Join-Path $versionDirectory $archiveName
if (Test-Path -LiteralPath $destination) {
    Assert-Archive $destination
    Write-Output "Verified existing UniDic archive: $destination"
    exit 0
}

if (-not $Download) {
    throw "No UniDic archive exists at $destination. Seed that exact path and rerun, or pass -Download to fetch the pinned primary archive."
}

$stage = Join-Path $versionDirectory ('.{0}.{1}.partial' -f $archiveName, [Guid]::NewGuid().ToString('N'))
try {
    Invoke-WebRequest -Uri $archiveUri -OutFile $stage -ErrorAction Stop
    Assert-Archive $stage

    # File.Move does not replace an existing destination. A concurrent seeder
    # therefore produces an explicit failure instead of a silent replacement.
    [System.IO.File]::Move($stage, $destination)
    Assert-Archive $destination
    Write-Output "Downloaded and verified UniDic archive: $destination"
} finally {
    if (Test-Path -LiteralPath $stage) {
        Remove-Item -LiteralPath $stage -Force
    }
}
