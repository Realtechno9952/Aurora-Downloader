# Aurora Downloader 2.0.0 beta 5.5 - the helper that lets the browser extension (Firefox or Chromium) run yt-dlp on this computer.
# The browser starts it through host.bat and talks to it over standard input/output (native messaging).
# Runs in Windows PowerShell 5.1 and PowerShell 7. Keep this file ASCII-only.
$ErrorActionPreference = 'Stop'
$script:Version    = '2.0.0.55'
$script:HostDir    = $PSScriptRoot
$script:isWin      = ($env:OS -eq 'Windows_NT')
$script:exeSuffix  = ''
if ($script:isWin) { $script:exeSuffix = '.exe' }
$script:tools      = $null
$script:inStream   = [Console]::OpenStandardInput()
$script:outStream  = [Console]::OpenStandardOutput()
$script:pipeBroken = $false
$script:lenBuf     = New-Object byte[] 4
$script:inTask     = $null

# ============================== messaging ==============================
function Send-Msg($obj) {
    if ($script:pipeBroken) { return }
    try {
        $bytes = [Text.Encoding]::UTF8.GetBytes(($obj | ConvertTo-Json -Compress -Depth 6))
        $script:outStream.Write([BitConverter]::GetBytes([int]$bytes.Length), 0, 4)
        $script:outStream.Write($bytes, 0, $bytes.Length)
        $script:outStream.Flush()
    } catch { $script:pipeBroken = $true }
}

function Read-Bytes([byte[]]$buf, [int]$offset, [int]$count) {
    $got = 0
    while ($got -lt $count) {
        $r = $script:inStream.Read($buf, $offset + $got, $count - $got)
        if ($r -le 0) { return $false }
        $got += $r
    }
    return $true
}

function Read-Body([byte[]]$lenBuf) {
    $len = [BitConverter]::ToInt32($lenBuf, 0)
    if ($len -le 0 -or $len -gt 1048576) { return $null }
    $buf = New-Object byte[] $len
    if (-not (Read-Bytes $buf 0 $len)) { return $null }
    return ([Text.Encoding]::UTF8.GetString($buf) | ConvertFrom-Json)
}

function Read-Msg {
    $b = New-Object byte[] 4
    if (-not (Read-Bytes $b 0 4)) { return $null }
    return (Read-Body $b)
}

# While yt-dlp runs we also watch stdin, so the browser can cancel or disconnect.
function Start-StdinWatch {
    if ($null -eq $script:inTask) { $script:inTask = $script:inStream.ReadAsync($script:lenBuf, 0, 4) }
}

# ============================== files and folders ==============================
# Test-Path throws on a drive that does not exist; these never do.
function Test-File([string]$p) {
    try { return [bool](Test-Path -LiteralPath $p -PathType Leaf -ErrorAction SilentlyContinue) } catch { return $false }
}
function Test-Dir([string]$p) {
    try { return [bool](Test-Path -LiteralPath $p -PathType Container -ErrorAction SilentlyContinue) } catch { return $false }
}

function Get-LocalAppData {
    if ($env:LOCALAPPDATA) { return $env:LOCALAPPDATA }
    try { $d = [Environment]::GetFolderPath('LocalApplicationData'); if ($d) { return $d } } catch {}
    if ($env:USERPROFILE) { return [IO.Path]::Combine($env:USERPROFILE, 'AppData', 'Local') }
    return $null
}

function Get-WinGetDir([string]$leaf) {
    $local = Get-LocalAppData
    if (-not $local) { return $null }
    return [IO.Path]::Combine($local, 'Microsoft', 'WinGet', $leaf)
}

# PATH as Windows has it stored now. A Firefox that was already running when a tool got installed
# still has the old PATH, so we read the stored one too.
function Get-FreshPathDirs {
    $dirs = @()
    if ($script:isWin) {
        foreach ($t in 'Machine', 'User') {
            $v = $null
            try { $v = [Environment]::GetEnvironmentVariable('Path', $t) } catch {}
            if ($v) { $dirs += ([Environment]::ExpandEnvironmentVariables($v) -split ';') }
        }
    }
    return @($dirs | Where-Object { $_ -and $_.Trim() })
}

function Find-InDirs([string]$file, $dirs) {
    foreach ($d in @($dirs)) {
        try {
            $p = [IO.Path]::Combine([string]$d, $file)
            if (Test-File $p) { return $p }
        } catch {}
    }
    return $null
}

# Where to look, in order: the helper's own "bin" folder (drop yt-dlp.exe and ffmpeg.exe there if you
# installed them by hand), this process's PATH, the stored Windows PATH, WinGet's links, WinGet's packages.
function Find-Tool([string]$name, [string[]]$packageGlobs, [string[]]$extraDirs) {
    $file = $name + $script:exeSuffix
    $p = Find-InDirs $file @([IO.Path]::Combine($script:HostDir, 'bin'))
    if ($p) { return $p }
    $c = Get-Command $name -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($c) { return $c.Source }
    $p = Find-InDirs $file (Get-FreshPathDirs)
    if ($p) { return $p }
    $p = Find-InDirs $file @($extraDirs)
    if ($p) { return $p }
    $links = Get-WinGetDir 'Links'
    if ($links) {
        $p = Find-InDirs $file @($links)
        if ($p) { return $p }
    }
    $pkgRoot = Get-WinGetDir 'Packages'
    if ($pkgRoot -and (Test-Dir $pkgRoot)) {
        foreach ($g in $packageGlobs) {
            foreach ($dir in @(Get-ChildItem -LiteralPath $pkgRoot -Directory -Filter $g -ErrorAction SilentlyContinue)) {
                $f = Get-ChildItem -LiteralPath $dir.FullName -Filter $file -Recurse -Depth 3 -ErrorAction SilentlyContinue | Select-Object -First 1
                if ($f) { return $f.FullName }
            }
        }
    }
    return $null
}

function Get-Tools {
    if ($script:tools) { return $script:tools }
    $y = Find-Tool 'yt-dlp' @('yt-dlp.yt-dlp_*') @()
    $f = Find-Tool 'ffmpeg' @('yt-dlp.FFmpeg_*', '*FFmpeg*') @()
    $d = Find-Tool 'deno' @('DenoLand.Deno_*') @()
    $ffDir = $null
    if ($f) { $ffDir = ([IO.Path]::GetDirectoryName($f)).TrimEnd('\', '/') }
    $dnDir = $null
    if ($d) { $dnDir = [IO.Path]::GetDirectoryName($d) }
    $script:tools = @{ ytdlp = $y; ffmpegDir = $ffDir; denoDir = $dnDir }
    return $script:tools
}

function Find-Winget {
    $apps = $null
    $local = Get-LocalAppData
    if ($local) { $apps = [IO.Path]::Combine($local, 'Microsoft', 'WindowsApps') }
    return (Find-Tool 'winget' @() @($apps))
}

function Get-SearchNote {
    $local = Get-LocalAppData
    if (-not $local) { $local = '(LOCALAPPDATA is not set)' }
    $bin = [IO.Path]::Combine($script:HostDir, 'bin')
    return "Looked in $bin, PATH, the saved Windows PATH, $local\Microsoft\WinGet\Links and $local\Microsoft\WinGet\Packages. None of them had yt-dlp."
}

function Get-DownloadsDir {
    $d = $null
    if ($script:isWin) {
        try {
            $k = Get-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders' -ErrorAction Stop
            $raw = $k.'{374DE290-123F-4565-9164-39C4925E467B}'
            if ($raw) { $d = [Environment]::ExpandEnvironmentVariables([string]$raw) }
        } catch {}
    }
    if ((-not $d) -or (-not (Test-Dir $d))) {
        $base = $env:USERPROFILE
        if (-not $base) { $base = $env:HOME }
        $d = [IO.Path]::Combine($base, 'Downloads')
    }
    if (-not (Test-Dir $d)) { [void](New-Item -ItemType Directory -Path $d -Force) }
    return $d.TrimEnd('\', '/')
}

function Get-OutDir([string]$folder) {
    if (-not $folder) { return (Get-DownloadsDir) }
    if ($folder.Contains('"')) { throw 'The download folder path has a character that is not allowed.' }
    try {
        if (-not [IO.Path]::IsPathRooted($folder)) { throw 'The download folder must be a full path such as D:\Videos.' }
        $full = [IO.Path]::GetFullPath($folder).TrimEnd('\', '/')
        if ($full.Length -le 2) { throw 'Choose a folder, not a whole drive.' }
        if (-not (Test-Dir $full)) { [void](New-Item -ItemType Directory -Path $full -Force) }
        return $full
    } catch {
        throw ("Can't use that download folder: " + $_.Exception.Message)
    }
}

function Test-TargetUrl([string]$u) {
    if ($u.Length -gt 2000 -or $u -cnotmatch '^https?://[^\s"<>]+$') { throw "That doesn't look like a link I can download from." }
    return $u
}

# ============================== running programs ==============================
function Start-Tool([string]$exe, [string]$argString) {
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $exe
    $psi.Arguments = $argString
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    # Never let a child share our stdin/stdout: that is the channel Firefox talks to us on.
    $psi.RedirectStandardInput = $true
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.StandardOutputEncoding = [Text.Encoding]::UTF8
    $psi.StandardErrorEncoding = [Text.Encoding]::UTF8
    $psi.EnvironmentVariables['PYTHONIOENCODING'] = 'utf-8'
    $psi.EnvironmentVariables['PYTHONUTF8'] = '1'

    # Give yt-dlp a PATH that reaches ffmpeg and deno (deno solves YouTube's JavaScript challenges).
    $tools = Get-Tools
    $parts = New-Object System.Collections.ArrayList
    # Aurora Engine goes first, so yt-dlp finds it when it looks for "aria2c" (see Get-EngineDir).
    if ($script:enginePathDir -and (Test-Dir $script:enginePathDir)) { [void]$parts.Add($script:enginePathDir) }
    foreach ($d in @($tools.ffmpegDir, $tools.denoDir, (Get-WinGetDir 'Links'))) {
        if ($d -and (Test-Dir $d)) { [void]$parts.Add($d) }
    }
    if ($env:PATH) { [void]$parts.Add($env:PATH) }
    foreach ($d in (Get-FreshPathDirs)) { [void]$parts.Add($d) }
    $psi.EnvironmentVariables['PATH'] = ($parts -join [string][IO.Path]::PathSeparator)

    $p = [System.Diagnostics.Process]::Start($psi)
    $p.StandardInput.Close()
    return $p
}

function Stop-Tree($p) {
    try {
        if ($script:isWin) {
            $k = New-Object System.Diagnostics.ProcessStartInfo 'taskkill.exe', "/PID $($p.Id) /T /F"
            $k.UseShellExecute = $false
            $k.CreateNoWindow = $true
            $k.RedirectStandardOutput = $true
            $k.RedirectStandardError = $true
            $kp = [System.Diagnostics.Process]::Start($k)
            [void]$kp.StandardOutput.ReadToEnd()
            $kp.WaitForExit()
        } else {
            $p.Kill()
        }
    } catch {}
}

# Run something short and collect its output.
function Invoke-Quick([string]$exe, [string]$argString, [int]$timeoutMs = 60000) {
    $p = Start-Tool $exe $argString
    $o = $p.StandardOutput.ReadToEndAsync()
    $e = $p.StandardError.ReadToEndAsync()
    if (-not $p.WaitForExit($timeoutMs)) { Stop-Tree $p }
    [void]$o.Wait(3000)
    [void]$e.Wait(3000)
    $out = ''
    if ($o.IsCompleted) { $out = [string]$o.Result }
    $err = ''
    if ($e.IsCompleted) { $err = [string]$e.Result }
    return @{ code = $p.ExitCode; out = $out; err = $err }
}

# Run something long (yt-dlp, winget): forward its output lines to Firefox, and stop it if Firefox
# sends "cancel" or disconnects.
function Invoke-Streamed([string]$exe, [string]$argString) {
    $p = Start-Tool $exe $argString
    $cancelled = $false
    $finalPath = ''
    $already = $false
    $files = 0
    $err = ''
    $tail = New-Object System.Collections.Generic.List[string]
    try {
        $outTask = $p.StandardOutput.ReadLineAsync()
        $errTask = $p.StandardError.ReadToEndAsync()
        Start-StdinWatch
        $sw = [System.Diagnostics.Stopwatch]::StartNew()
        $lastProgress = -1000
        while ($true) {
            if ($outTask.Wait(100)) {
                $line = $outTask.Result
                if ($null -eq $line) { break }
                if ($line.StartsWith('FILEPATH|')) {
                    $finalPath = $line.Substring(9)
                    $files++
                } else {
                    if ($line -match 'has already been downloaded|already present|already exists') { $already = $true }
                    $isProgress = ($line -match '^\[download\]\s+[\d.]+%')
                    if ((-not $isProgress) -and ($line.Trim().Length -gt 2)) { $tail.Add($line.Trim()); if ($tail.Count -gt 12) { $tail.RemoveAt(0) } }
                    $now = $sw.ElapsedMilliseconds
                    if ((-not $isProgress) -or (($now - $lastProgress) -ge 250) -or ($line -match '\s100(\.0+)?%')) {
                        if ($isProgress) { $lastProgress = $now }
                        Send-Msg @{ type = 'log'; line = $line }
                    }
                }
                $outTask = $p.StandardOutput.ReadLineAsync()
            }
            if ($script:pipeBroken) { $cancelled = $true; Stop-Tree $p; break }
            if ($script:inTask.IsCompleted) {
                $n = 0
                try { $n = [int]$script:inTask.Result } catch { $n = 0 }
                $script:inTask = $null
                # n = 0 means Firefox closed the connection (quit, reload, disabled): stop what we are doing.
                if ($n -le 0) { $cancelled = $true; Stop-Tree $p; break }
                if (($n -lt 4) -and (-not (Read-Bytes $script:lenBuf $n (4 - $n)))) { $cancelled = $true; Stop-Tree $p; break }
                $m = Read-Body $script:lenBuf
                if ($m -and $m.action -eq 'cancel') { $cancelled = $true; Stop-Tree $p; break }
                Start-StdinWatch
            }
        }
        if (-not $p.WaitForExit(15000)) { Stop-Tree $p }
        $p.WaitForExit()
        if ($errTask.Wait(3000)) { $err = [string]$errTask.Result }
    } finally {
        if (-not $p.HasExited) { Stop-Tree $p }
    }
    return @{ code = $p.ExitCode; err = $err; out = ($tail -join "`n"); cancelled = $cancelled; finalPath = $finalPath; already = $already; files = $files }
}

# Turn yt-dlp's error text into something a person can act on.
function Get-Friendly([string]$errText, [bool]$usedLogin) {
    $lines = @($errText -split "`r?`n" | Where-Object { $_.Trim() })
    $last = $lines | Where-Object { $_ -match '^ERROR' } | Select-Object -Last 1
    if (-not $last) { $last = $lines | Select-Object -Last 1 }
    if (-not $last) { $last = 'yt-dlp stopped without saying why.' }
    $hint = $null
    if ($errText -match '(?i)not a bot') {
        if ($usedLogin) { $hint = "YouTube still wants proof you're not a bot, even with your browser login. Make sure you're signed in to YouTube in that browser, or wait a while / switch network." }
        else { $hint = "YouTube wants proof you're not a bot on this connection. Turn on Settings > Use my browser login and try again, or wait a while / switch network." }
    } elseif ($errText -match '(?i)cookie database|dpapi|decrypt|cookies? from (chrome|edge|brave|chromium|vivaldi|opera)') {
        $hint = "yt-dlp could not read the login cookies from that browser. Chrome, Edge and Brave lock or encrypt them in a way yt-dlp often cannot open (close the browser and try again, or choose Firefox under Settings > Take login from)."
    } elseif ($errText -match '(?i)\b429\b|too many requests') {
        $hint = 'YouTube is limiting this connection. Wait a while, or switch network (a phone hotspot works), then try again.'
    } elseif ($errText -match '(?i)ffmpeg.*(not found|not installed)|ffprobe.*not found') {
        $hint = "ffmpeg wasn't found. Install it with: winget install yt-dlp.yt-dlp"
    } elseif ($errText -match '(?i)requested format is not available') {
        $hint = "That resolution or file type isn't offered for this video. Try Best, or another resolution."
    } elseif ($errText -match '(?i)unsupported url|no video could be found|no video formats found') {
        $hint = "yt-dlp can't find a video it can download on this page."
    } elseif ($errText -match '(?i)private video|confirm your age|members-only|video unavailable|not available') {
        $hint = "YouTube won't let this video be downloaded without signing in, or it isn't available."
    }
    $text = if ($hint) { $hint } else { [string]$last }
    return @{ message = $text; detail = [string]$last }
}

# ============================== winget ==============================
# One row of "winget list": ... <id> <installed> [<available>] <source>. Only ids and versions are read,
# so it works in any Windows language.
function Read-WingetRow([string]$line, [string]$id) {
    $tok = @($line -split '\s+' | Where-Object { $_ })
    $i = -1
    for ($k = 0; $k -lt $tok.Count; $k++) { if ($tok[$k] -ieq $id) { $i = $k; break } }
    if ($i -lt 0 -or ($i + 1) -ge $tok.Count) { return $null }
    $rest = New-Object System.Collections.Generic.List[string]
    for ($k = $i + 1; $k -lt $tok.Count; $k++) { if ($tok[$k] -ne '<' -and $tok[$k] -ne '>') { $rest.Add($tok[$k]) } }
    if ($rest.Count -gt 0 -and $rest[$rest.Count - 1] -match '^(winget|msstore)$') { $rest.RemoveAt($rest.Count - 1) }
    if ($rest.Count -eq 0) { return $null }
    $avail = ''
    if ($rest.Count -ge 2) { $avail = $rest[1] }
    return @{ installed = $rest[0]; available = $avail }
}

# What winget itself says about yt-dlp and ffmpeg. This is the truth for "is there an update", because
# winget is also what installs the update. Returns $null if winget can't be used.
function Get-WingetState {
    $wg = Find-Winget
    if (-not $wg) { return $null }
    $r = $null
    try { $r = Invoke-Quick $wg 'list --source winget --accept-source-agreements --disable-interactivity' 120000 } catch { return $null }
    if (-not $r.out) { return $null }
    $state = @{ ytdlp = $null; ffmpeg = $null }
    foreach ($line in ($r.out -split "`r`n|`n|`r")) {
        $row = Read-WingetRow $line 'yt-dlp.yt-dlp'
        if ($row) { $state.ytdlp = $row }
        $row = Read-WingetRow $line 'yt-dlp.FFmpeg'
        if ($row) { $state.ffmpeg = $row }
    }
    return $state
}

# ============================== small formatters ==============================
function Format-Clock([double]$sec) {
    $ts = [TimeSpan]::FromSeconds($sec)
    return ('{0}:{1:00}:{2:00}' -f [int][math]::Floor($ts.TotalHours), $ts.Minutes, $ts.Seconds)
}
function Format-ClockLabel([double]$sec) {
    $ts = [TimeSpan]::FromSeconds($sec)
    return ('{0}h{1:00}m{2:00}s' -f [int][math]::Floor($ts.TotalHours), $ts.Minutes, $ts.Seconds)
}

# ============================== actions ==============================
function Invoke-Ping {
    Send-Msg @{ type = 'ping'; ok = $true; version = $script:Version; powershell = $PSVersionTable.PSVersion.ToString(); os = [string][Environment]::OSVersion.VersionString; hostDir = $script:HostDir }
}

function Invoke-Check {
    $t = Get-Tools
    if (-not $t.ytdlp) {
        Send-Msg @{ type = 'check'; ok = $false; message = 'yt-dlp was not found.'; detail = (Get-SearchNote) }
        return
    }
    Send-Msg @{ type = 'check'; ok = $true; ytdlp = [string]$t.ytdlp; ffmpeg = [bool]$t.ffmpegDir; deno = [bool]$t.denoDir; engine = [bool](Get-EngineExe) }
}

# Aurora Engine is a separate, faster downloader (host\bin\aurora-engine.exe). yt-dlp already knows how to hand a
# download to aria2c, and Aurora Engine understands aria2c's command line. So we give yt-dlp a folder in which
# "aria2c" is Aurora Engine, and yt-dlp keeps doing everything else (merging, subtitles, SponsorBlock, cookies...).
$script:enginePathDir = $null

function Get-EngineExe {
    $name = 'aurora-engine'
    if ($script:isWin) { $name = $name + '.exe' }
    $exe = [IO.Path]::Combine($script:HostDir, 'bin', $name)
    if (Test-File $exe) { return $exe }
    return $null
}

function Get-EngineDir {
    $exe = Get-EngineExe
    if (-not $exe) { return $null }
    $shimName = 'aria2c'
    if ($script:isWin) { $shimName = $shimName + '.exe' }
    $dir = [IO.Path]::Combine($script:HostDir, 'bin', 'shim')
    $shim = [IO.Path]::Combine($dir, $shimName)
    try {
        New-Item -ItemType Directory -Force -Path $dir | Out-Null
        $source = Get-Item -LiteralPath $exe
        $copy = $null
        if (Test-File $shim) { $copy = Get-Item -LiteralPath $shim }
        if ((-not $copy) -or $copy.Length -ne $source.Length -or $copy.LastWriteTimeUtc -lt $source.LastWriteTimeUtc) {
            Copy-Item -LiteralPath $exe -Destination $shim -Force
        }
        return $dir
    } catch {
        return $null
    }
}

# Aurora Engine keeps a half-finished download in "<name>.aurora-part" (and "<name>.aurora") so it can be
# continued later. If a download is abandoned, those files would sit there for ever, so files nobody has
# touched for two days are cleared out whenever a new download starts.
function Remove-StaleEngineFiles([string]$dir) {
    try {
        $old = (Get-Date).AddDays(-2)
        Get-ChildItem -LiteralPath $dir -File -Filter '*.aurora*' -ErrorAction SilentlyContinue |
            Where-Object { ($_.Name -like '*.aurora-part' -or $_.Name -like '*.aurora') -and $_.LastWriteTime -lt $old } |
            Remove-Item -Force -ErrorAction SilentlyContinue
    } catch { }
}

# After Aurora Engine failed and yt-dlp finished the job anyway, the engine's unfinished files for this video are
# of no use any more. They start with the finished file's name, so those are removed straight away.
function Remove-EngineLeftovers([string]$finished) {
    try {
        $dir = Split-Path -Parent $finished
        $stem = [IO.Path]::GetFileNameWithoutExtension($finished) + '.'
        Get-ChildItem -LiteralPath $dir -File -ErrorAction SilentlyContinue |
            Where-Object { $_.Name.StartsWith($stem, [StringComparison]::OrdinalIgnoreCase) -and ($_.Name -like '*.aurora' -or $_.Name -like '*.aurora-part') } |
            Remove-Item -Force -ErrorAction SilentlyContinue
    } catch { }
}

# Only YouTube goes through the engine. (AURORA_ENGINE_ANY is for testing with other addresses.)
function Test-UseEngine([string]$url) {
    if ($env:AURORA_ENGINE_ANY) { return $true }
    return ($url -match '^https?://([a-z0-9-]+\.)*(youtube\.com|youtu\.be|youtube-nocookie\.com)/')
}

# Cookies sent by the extension (Chrome-based browsers) are written to a temporary file that only exists
# while yt-dlp is running.
$script:tempFiles = New-Object System.Collections.Generic.List[string]

# Only the current Windows user may open this folder, so nobody else on the PC can read a cookie file in it.
function Lock-Folder([string]$dir) {
    if (-not $script:isWin) { return }
    try {
        $me = [Security.Principal.WindowsIdentity]::GetCurrent().User
        $rule = New-Object Security.AccessControl.FileSystemAccessRule($me, 'FullControl', 'ContainerInherit,ObjectInherit', 'None', 'Allow')
        $acl = Get-Acl -LiteralPath $dir
        $acl.SetAccessRuleProtection($true, $false)   # stop inheriting permissions from the Temp folder
        $acl.AddAccessRule($rule)
        Set-Acl -LiteralPath $dir -AclObject $acl
    } catch {
        # If this fails the folder keeps the normal Temp permissions, which already belong to this user.
    }
}

function New-CookieFile([string]$text) {
    if ($text.Length -gt 2000000) { throw 'The cookie list is too big.' }
    $dir = Join-Path ([IO.Path]::GetTempPath()) 'aurora-downloader'
    New-Item -ItemType Directory -Force -Path $dir | Out-Null
    Lock-Folder $dir
    # Clear out anything an earlier run left behind (for example if the browser was closed mid-download).
    Get-ChildItem -LiteralPath $dir -Filter 'cookies-*.txt' -ErrorAction SilentlyContinue |
        Where-Object { $_.LastWriteTime -lt (Get-Date).AddHours(-1) } |
        Remove-Item -Force -ErrorAction SilentlyContinue
    $path = Join-Path $dir ('cookies-' + [guid]::NewGuid().ToString('N') + '.txt')
    [IO.File]::WriteAllText($path, $text, (New-Object Text.UTF8Encoding $false))
    $script:tempFiles.Add($path)
    return $path
}

function Remove-TempFiles {
    foreach ($f in $script:tempFiles) {
        try {
            # Blank the file before deleting it, so the cookies are not left readable on the disk (best effort).
            $size = (Get-Item -LiteralPath $f -ErrorAction Stop).Length
            [IO.File]::WriteAllBytes($f, (New-Object byte[] $size))
        } catch { }
        Remove-Item -LiteralPath $f -Force -ErrorAction SilentlyContinue
    }
    $script:tempFiles.Clear()
}

function Invoke-Download($msg) {
    try { Invoke-DownloadCore $msg } finally { Remove-TempFiles; $script:enginePathDir = $null }
}

function Invoke-DownloadCore($msg) {
    $url = Test-TargetUrl ([string]$msg.url)
    $height = 0
    if ((-not [int]::TryParse([string]$msg.height, [ref]$height)) -or $height -lt 0 -or $height -gt 4320) {
        throw 'Unsupported resolution.'
    }
    $tools = Get-Tools
    $exe = $tools.ytdlp
    if (-not $exe) {
        Send-Msg @{ type = 'done'; ok = $false; message = 'yt-dlp was not found.'; detail = (Get-SearchNote) }
        return
    }
    $ffArg = ''
    if ($tools.ffmpegDir) { $ffArg = "--ffmpeg-location `"$($tools.ffmpegDir)`"" }

    $dl = Get-OutDir ([string]$msg.folder)
    Remove-StaleEngineFiles $dl
    $where = 'your Downloads folder'
    if ($msg.folder) { $where = 'your download folder' }

    $ext = [string]$msg.ext
    if (@('mkv', 'mp4', 'webm', 'mp3', 'm4a', 'opus', 'flac') -notcontains $ext) { $ext = 'mkv' }
    $isAudio = (@('mp3', 'm4a', 'opus', 'flac') -contains $ext)
    $playlist = [bool]$msg.playlist
    $plMax = 0
    if ($playlist) {
        [void][int]::TryParse([string]$msg.playlistMax, [ref]$plMax)
        if ($plMax -lt 0 -or $plMax -gt 1000) { $plMax = 100 }
    }
    $subLangs = [string]$msg.subLangs
    if (-not $subLangs) { $subLangs = 'en' }
    if ($subLangs -notmatch '^[A-Za-z0-9*_.,-]{1,60}$') { throw 'Bad subtitle language setting.' }

    # just a section of the video
    $clipArg = ''
    $clipLabel = ''
    if ($msg.clip -and -not $playlist) {
        try { $cs = [double]$msg.clip.start; $ce = [double]$msg.clip.end } catch { throw 'Bad clip times.' }
        if ($cs -lt 0 -or $ce -le $cs -or $ce -gt 86400) { throw 'Bad clip times.' }
        $cs = [math]::Floor($cs)
        $ce = [math]::Ceiling($ce)
        $clipArg = '--download-sections "*' + (Format-Clock $cs) + '-' + (Format-Clock $ce) + '"'
        if ($msg.clipAccurate) { $clipArg = $clipArg + ' --force-keyframes-at-cuts' }
        $clipLabel = (Format-ClockLabel $cs) + '-' + (Format-ClockLabel $ce)
    }

    # Audio quality tiers. YouTube offers ~48k AAC, ~128k AAC, ~50-160k Opus (and 256k AAC on some videos).
    # "<=?" means "at most this, or not reported", so sites that don't report a value still work.
    $audio = [string]$msg.audio
    if (@('low', 'medium', 'high', 'super') -notcontains $audio) { $audio = 'high' }
    switch ($audio) {
        'low'    { $aSel = 'ba[abr<=?70]' }
        'medium' { $aSel = 'ba[abr<=?130]' }
        'high'   { $aSel = 'ba[abr<=?170]' }
        default  { $aSel = 'ba' }
    }

    $all = New-Object System.Collections.Generic.List[string]
    $all.Add('--newline --no-colors --no-quiet --encoding utf-8 --trim-filenames 200')
    if ($playlist) {
        $all.Add('--yes-playlist')
        if ($plMax -gt 0) { $all.Add("--playlist-end $plMax") }
    } else {
        $all.Add('--no-playlist')
    }

    if ($isAudio) {
        if ($aSel -eq 'ba') { $fmt = 'ba/b' } else { $fmt = "$aSel/ba/b" }
        $all.Add("-f `"$fmt`" -x --audio-format $ext --audio-quality 0")
    } else {
        if ($height -gt 0) { $v = "bv*[height<=?$height]"; $hf = "[height<=?$height]" } else { $v = 'bv*'; $hf = '' }
        if ($ext -eq 'webm') {
            if ($height -gt 0) { $vw = "bv*[height<=?$height][ext=webm]" } else { $vw = 'bv*[ext=webm]' }
            $aw = $aSel -replace '^ba', 'ba[ext=webm]'
            $fmt = "$vw+$aw/$vw+ba[ext=webm]/$v+ba/b$hf"
        } elseif ($aSel -eq 'ba') {
            $fmt = "$v+ba/b$hf"
        } else {
            $fmt = "$v+$aSel/$v+ba/b$hf"
        }
        $all.Add("-f `"$fmt`"")
        if ($ext -eq 'mp4') { $all.Add('-S "res,vcodec:h264,acodec:aac"') }
        if ($ext -eq 'webm') {
            # Merge only: yt-dlp falls back to mkv if the codecs don't fit WebM, whereas a forced remux would fail.
            $all.Add("--merge-output-format $ext")
        } else {
            $all.Add("--merge-output-format $ext --remux-video $ext")
        }
    }
    if ($ffArg) { $all.Add($ffArg) }
    $login = [bool]$msg.login
    if ($login) {
        $cookieBrowser = [string]$msg.browser
        if ($msg.cookies) {
            # The extension read the cookies itself (Chrome-based browsers keep theirs locked away from yt-dlp).
            $all.Add('--cookies "' + (New-CookieFile ([string]$msg.cookies)) + '"')
        } elseif ($cookieBrowser -match '^(firefox|chrome|edge|brave|chromium|vivaldi|opera)$') {
            $all.Add('--cookies-from-browser ' + $cookieBrowser)
        } elseif (-not $cookieBrowser) {
            $all.Add('--cookies-from-browser firefox')   # older versions of the extension did not say
        }
    }
    # Pages yt-dlp has no special support for sometimes check where the request came from.
    if ($msg.referer) { $all.Add('--referer "' + (Test-TargetUrl ([string]$msg.referer)) + '"') }

    # what gets embedded in the file
    if (([bool]$msg.thumb) -and ($ext -ne 'webm')) { $all.Add('--embed-thumbnail') }
    if ($msg.meta) {
        $all.Add('--embed-metadata')
        if (-not $msg.desc) { $all.Add('--parse-metadata ":(?P<meta_description>)" --parse-metadata ":(?P<meta_comment>)"') }
    }
    if ($msg.chapters) { $all.Add('--embed-chapters') }
    if ($msg.infoJson -and $ext -eq 'mkv') { $all.Add('--embed-info-json') }
    if ($msg.sponsor) { $all.Add('--sponsorblock-mark all') }
    if ($clipArg) { $all.Add($clipArg) }

    if ($playlist) { $tpl = '%(playlist_title)s/%(playlist_index)s - %(title)s' } else { $tpl = '%(title)s' }
    if ($clipLabel) { $tpl = $tpl + ' (clip ' + $clipLabel + ')' }
    if ($msg.idInName) { $tpl = $tpl + ' [%(id)s]' }
    $tpl = $tpl + '.%(ext)s'
    $all.Add("-P `"$dl`" -o `"$tpl`"")
    $all.Add('--print "after_move:FILEPATH|%(filepath)s"')
    $base = $all -join ' '

    $subArgs = "--write-subs --write-auto-subs --sub-langs `"$subLangs`" --sleep-subtitles 2 --embed-subs"
    $withSubs = ([bool]$msg.subs) -and (-not $isAudio)

    # YouTube downloads can go through Aurora Engine, a faster downloader. yt-dlp still does everything else.
    $engineDir = $null
    if ($msg.engine -and (Test-UseEngine $url)) { $engineDir = Get-EngineDir }

    $note = ''
    $r = $null
    $engineFailed = $false
    foreach ($attempt in 1, 2) {
        $usingEngine = ($attempt -eq 1) -and [bool]$engineDir
        $cmd = $base
        $script:enginePathDir = $null
        if ($usingEngine) {
            $cmd = $base + ' --downloader http:aria2c'
            $script:enginePathDir = $engineDir
        }

        if ($withSubs) {
            $r = Invoke-Streamed $exe "$cmd $subArgs `"$url`""
            if ((-not $r.cancelled) -and $r.code -ne 0 -and $r.err -match '(?i)subtitle') {
                Send-Msg @{ type = 'log'; line = 'Captions were blocked by YouTube. Downloading without captions...' }
                $note = ' (YouTube blocked the captions)'
                $r = Invoke-Streamed $exe "$cmd `"$url`""
            }
        } else {
            $r = Invoke-Streamed $exe "$cmd `"$url`""
        }

        # If Aurora Engine could not do it, give yt-dlp's own downloader another go.
        if ($usingEngine -and (-not $r.cancelled) -and $r.code -ne 0 -and $r.err -match '(?i)aurora-engine|aria2c') {
            Send-Msg @{ type = 'log'; line = "Aurora Engine couldn't finish this one. Trying yt-dlp's own downloader..." }
            $engineFailed = $true
            continue
        }
        break
    }

    if ($engineFailed -and $r.code -eq 0 -and $r.finalPath) { Remove-EngineLeftovers $r.finalPath }

    if ($r.cancelled) {
        Send-Msg @{ type = 'done'; ok = $false; cancelled = $true; message = 'Download cancelled.' }
    } elseif ($r.code -eq 0) {
        if ($playlist) { $text = "Saved $($r.files) video(s) to $where." }
        elseif ($r.already) { $text = "A file with this title is already in $where." }
        else { $text = "Saved to $where." }
        Send-Msg @{ type = 'done'; ok = $true; message = ($text + $note); filePath = [string]$r.finalPath }
    } else {
        $f = Get-Friendly $r.err $login
        Send-Msg @{ type = 'done'; ok = $false; message = $f.message; detail = $f.detail }
    }
}

function Invoke-Thumbnail($msg) {
    $url = Test-TargetUrl ([string]$msg.url)
    $fmt = [string]$msg.format
    if (@('png', 'jpg', 'jpeg', 'webp', 'jxl') -notcontains $fmt) { $fmt = 'png' }
    $tools = Get-Tools
    if (-not $tools.ytdlp) {
        Send-Msg @{ type = 'thumbnail'; ok = $false; message = 'yt-dlp was not found.' }
        return
    }
    $dl = Get-OutDir ([string]$msg.folder)
    $conv = $fmt
    if ($fmt -eq 'jpeg') { $conv = 'jpg' } elseif ($fmt -eq 'jxl') { $conv = 'png' }
    $all = New-Object System.Collections.Generic.List[string]
    $all.Add("--no-playlist --skip-download --write-thumbnail --convert-thumbnails $conv --newline --no-colors --encoding utf-8 --trim-filenames 200")
    if ($tools.ffmpegDir) { $all.Add("--ffmpeg-location `"$($tools.ffmpegDir)`"") }
    $all.Add("-P `"$dl`" -o `"%(title)s.%(ext)s`" `"$url`"")
    $t0 = (Get-Date).AddSeconds(-3)
    $r = Invoke-Streamed $tools.ytdlp ($all -join ' ')
    if ($r.cancelled) {
        Send-Msg @{ type = 'thumbnail'; ok = $false; message = 'Cancelled.' }
        return
    }
    if ($r.code -ne 0) {
        $f = Get-Friendly $r.err $false
        Send-Msg @{ type = 'thumbnail'; ok = $false; message = $f.message; detail = $f.detail }
        return
    }
    $imgExt = @('.png', '.jpg', '.jpeg', '.webp')
    $cand = @(Get-ChildItem -LiteralPath $dl -File -ErrorAction SilentlyContinue | Where-Object { $imgExt -contains $_.Extension.ToLower() } | Sort-Object LastWriteTime -Descending)
    $fresh = @($cand | Where-Object { $_.LastWriteTime -gt $t0 })
    $file = $null
    if ($fresh.Count -gt 0) { $file = $fresh[0] } elseif ($r.already -and $cand.Count -gt 0) { $file = $cand[0] }
    if (-not $file) {
        Send-Msg @{ type = 'thumbnail'; ok = $false; message = "yt-dlp finished, but I couldn't find the saved thumbnail." }
        return
    }
    $path = $file.FullName
    $text = 'Saved.'
    if ($fmt -eq 'jpeg') {
        $dest = [IO.Path]::ChangeExtension($path, '.jpeg')
        Move-Item -LiteralPath $path -Destination $dest -Force
        $path = $dest
    } elseif ($fmt -eq 'jxl') {
        $ffm = $null
        if ($tools.ffmpegDir) { $ffm = [IO.Path]::Combine($tools.ffmpegDir, 'ffmpeg' + $script:exeSuffix) }
        $hasJxl = $false
        if ($ffm -and (Test-File $ffm)) { $hasJxl = ((Invoke-Quick $ffm '-hide_banner -encoders' 30000).out -match 'libjxl') }
        $dest = [IO.Path]::ChangeExtension($path, '.jxl')
        if ($hasJxl) {
            [void](Invoke-Quick $ffm "-y -loglevel error -i `"$path`" -c:v libjxl -distance 1 `"$dest`"" 120000)
        }
        if ($hasJxl -and (Test-File $dest)) {
            Remove-Item -LiteralPath $path -Force
            $path = $dest
        } else {
            $text = "Saved as PNG, because this ffmpeg can't write JPEG XL."
        }
    }
    Send-Msg @{ type = 'thumbnail'; ok = $true; name = [IO.Path]::GetFileName($path); filePath = $path; message = $text }
}

function Invoke-Versions {
    $t = Get-Tools
    $y = ''
    if ($t.ytdlp) {
        try { $y = (Invoke-Quick $t.ytdlp '--version' 30000).out.Trim() } catch {}
        $y = ($y -split "`r?`n")[0]
    }
    $f = ''
    if ($t.ffmpegDir) {
        $ffm = [IO.Path]::Combine($t.ffmpegDir, 'ffmpeg' + $script:exeSuffix)
        if (Test-File $ffm) {
            try {
                $o = (Invoke-Quick $ffm '-version' 30000).out
                if ($o -match '(?m)^ffmpeg version (\S+)') { $f = $Matches[1] }
            } catch {}
        }
    }
    $state = Get-WingetState
    $wgOut = $null
    if ($state) { $wgOut = @{ ytdlp = $state.ytdlp; ffmpeg = $state.ffmpeg } }
    Send-Msg @{ type = 'versions'; ok = $true; ytdlp = [string]$y; ffmpeg = [string]$f; winget = [bool](Find-Winget); wg = $wgOut }
}

# The last few readable lines of a tool's output, joined into one line. Skips blank lines and the
# spinner characters winget prints while it works.
function Get-LastLines([string]$text, [int]$count) {
    $lines = $text -split "`n" | Where-Object { $_ -match '[A-Za-z]{3}' }
    return (@($lines | Select-Object -Last $count) -join ' ')
}

function Invoke-Update($msg) {
    $target = [string]$msg.target
    $packages = @{ ytdlp = 'yt-dlp.yt-dlp'; ffmpeg = 'yt-dlp.FFmpeg'; deno = 'DenoLand.Deno' }
    if (-not $packages.ContainsKey($target)) { throw 'Unknown update target.' }
    $id = $packages[$target]
    # Deno is usually not installed yet, so it is installed rather than upgraded.
    $verb = 'upgrade'
    if ($target -eq 'deno') { $verb = 'install' }
    $t = Get-Tools
    $wg = Find-Winget
    if ($wg -and ($msg.managed -or $target -ne 'ytdlp')) {
        Send-Msg @{ type = 'log'; line = "Asking winget to $verb..." }
        $r = Invoke-Streamed $wg "$verb --id $id --exact --source winget --silent --accept-source-agreements --accept-package-agreements --disable-interactivity"
        $wingetSaid = Get-LastLines $r.out 2
        # winget's record can be out of step with the real yt-dlp.exe. If it refuses, try yt-dlp's own updater.
        if ($target -eq 'ytdlp' -and $t.ytdlp -and (-not $r.cancelled) -and $r.code -ne 0 -and $r.code -ne -1978335189 -and $r.code -ne -1978335135) {
            Send-Msg @{ type = 'log'; line = "winget could not do it (code $($r.code)). Trying yt-dlp's own updater..." }
            $r = Invoke-Streamed $t.ytdlp '-U'
            if ($r.code -ne 0) { $r.out = [string]$r.out + ' (winget said: ' + $wingetSaid + ')' }
        }
    } elseif ($target -eq 'ytdlp' -and $t.ytdlp) {
        Send-Msg @{ type = 'log'; line = 'Using the built-in yt-dlp updater...' }
        $r = Invoke-Streamed $t.ytdlp '-U'
    } else {
        Send-Msg @{ type = 'done'; ok = $false; message = "winget wasn't found. Do it yourself with: winget $verb --id $id" }
        return
    }
    $script:tools = $null
    if ($r.cancelled) {
        Send-Msg @{ type = 'done'; ok = $false; message = 'The update was interrupted.' }
    } elseif ($r.code -eq 0) {
        $doneText = 'Updated.'
        if ($target -eq 'deno') { $doneText = 'Deno installed.' }
        Send-Msg @{ type = 'done'; ok = $true; message = $doneText }
    } elseif ($r.code -eq -1978335189 -or $r.code -eq -1978335135) {
        # winget: no applicable upgrade found
        Send-Msg @{ type = 'done'; ok = $true; message = 'Already up to date.' }
    } else {
        $f = Get-Friendly $r.err $false
        $said = Get-LastLines $r.out 2
        if ($said.Length -gt 160) { $said = $said.Substring($said.Length - 160) }
        $msgText = "The update didn't finish (code $($r.code))."
        if ($said) { $msgText = $msgText + ' ' + $said }
        Send-Msg @{ type = 'done'; ok = $false; message = $msgText; detail = $f.detail }
    }
}

function Invoke-PickFolder($msg) {
    if (-not $script:isWin) {
        Send-Msg @{ type = 'pickfolder'; ok = $false; message = 'The folder picker only works on Windows.' }
        return
    }
    Add-Type -AssemblyName System.Windows.Forms
    Add-Type -AssemblyName System.Drawing
    # A tiny invisible top-most window gives the dialog something to sit on top of.
    $owner = New-Object System.Windows.Forms.Form
    $owner.TopMost = $true
    $owner.ShowInTaskbar = $false
    $owner.Opacity = 0
    $owner.StartPosition = 'CenterScreen'
    $owner.Size = New-Object System.Drawing.Size(1, 1)
    $owner.Show()
    try {
        $dlg = New-Object System.Windows.Forms.FolderBrowserDialog
        $dlg.Description = 'Choose where downloads are saved'
        $dlg.ShowNewFolderButton = $true
        $start = [string]$msg.start
        if ($start -and (Test-Dir $start)) { $dlg.SelectedPath = $start }
        $res = $dlg.ShowDialog($owner)
        if ($res -eq [System.Windows.Forms.DialogResult]::OK) {
            Send-Msg @{ type = 'pickfolder'; ok = $true; path = [string]$dlg.SelectedPath }
        } else {
            Send-Msg @{ type = 'pickfolder'; ok = $false; cancelled = $true }
        }
    } finally {
        $owner.Close()
    }
}

function Invoke-CheckFolder($msg) {
    $p = Get-OutDir ([string]$msg.path)
    Send-Msg @{ type = 'checkfolder'; ok = $true; path = $p }
}

# Opens a finished download in the default app for its type (a video player, usually).
function Invoke-Open($msg) {
    $path = [IO.Path]::GetFullPath([string]$msg.path)
    if (-not (Test-File $path)) {
        Send-Msg @{ type = 'open'; ok = $false; message = "That file isn't there any more." }
        return
    }
    # Only open what a download could have produced, never a program or a script.
    $mediaTypes = '.mkv', '.mp4', '.webm', '.m4a', '.mp3', '.opus', '.flac', '.ogg', '.wav', '.aac', '.mov'
    if ($mediaTypes -notcontains [IO.Path]::GetExtension($path).ToLower()) {
        Send-Msg @{ type = 'open'; ok = $false; message = "That kind of file can't be opened from here." }
        return
    }
    if ($script:isWin) {
        try {
            Start-Process -FilePath $path
        } catch {
            Send-Msg @{ type = 'open'; ok = $false; message = $_.Exception.Message }
            return
        }
    }
    Send-Msg @{ type = 'open'; ok = $true }
}

function Invoke-Reveal($msg) {
    $path = [IO.Path]::GetFullPath([string]$msg.path)
    if (-not (Test-File $path)) {
        Send-Msg @{ type = 'reveal'; ok = $false; message = "That file isn't there any more." }
        return
    }
    if ($script:isWin) {
        try {
            # If the helper exits before Explorer has taken over, the window never appears.
            $ep = [System.Diagnostics.Process]::Start('explorer.exe', "/select,`"$path`"")
            if ($ep) { [void]$ep.WaitForExit(5000) }
            Start-Sleep -Milliseconds 300
        } catch {
            Send-Msg @{ type = 'reveal'; ok = $false; message = $_.Exception.Message }
            return
        }
    }
    Send-Msg @{ type = 'reveal'; ok = $true }
}

# ============================== main ==============================
try {
    $req = Read-Msg
    if ($null -eq $req) { exit 0 }
    switch ([string]$req.action) {
        'ping'        { Invoke-Ping }
        'check'       { Invoke-Check }
        'download'    { Invoke-Download $req }
        'thumbnail'   { Invoke-Thumbnail $req }
        'versions'    { Invoke-Versions }
        'update'      { Invoke-Update $req }
        'pickfolder'  { Invoke-PickFolder $req }
        'checkfolder' { Invoke-CheckFolder $req }
        'reveal'      { Invoke-Reveal $req }
        'open'        { Invoke-Open $req }
        default       { Send-Msg @{ type = 'done'; ok = $false; message = 'Unknown request.' } }
    }
} catch {
    $text = $_.Exception.Message
    Send-Msg @{ type = 'done'; ok = $false; message = $text; detail = $text }
}
exit 0
