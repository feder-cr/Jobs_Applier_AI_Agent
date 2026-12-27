# AIHawk in one command: fetches the newest AIHawk for this computer, checks it, and starts it. Words after it go to
# AIHawk, when it is run as a script block: & ([scriptblock]::Create((irm <this file>))) link chatgpt
$from = "https://github.com/feder-cr/Jobs_Applier_AI_Agent/releases/latest/download"
$here = Join-Path $env:USERPROFILE ".aihawk\bin"
$program = Join-Path $here "aihawk.exe"
# A PowerShell made for another chip than the computer's names the computer's in the second.
$chip = if ("ARM64" -in $env:PROCESSOR_ARCHITECTURE, $env:PROCESSOR_ARCHITEW6432) { "arm64" } else { "x64" }
$name = "aihawk-windows-$chip.exe"
$ProgressPreference = "SilentlyContinue"   # Windows PowerShell 5.1 downloads many times slower with its bar on.
# Beside what AIHawk itself prints, which may go to a program.
function Say($words) { [Console]::Error.WriteLine($words) }
function Get-HashOf($file) { (Get-FileHash $file -Algorithm SHA256).Hash }

# The list of hashes says what the newest version is. Without a connection the copy already here starts as it is: AIHawk
# must not need GitHub to open.
New-Item -ItemType Directory -Force $here | Out-Null
$hashes = $null
try { $hashes = (Invoke-WebRequest "$from/SHA256SUMS" -UseBasicParsing -TimeoutSec 20).Content } catch { }
# GitHub does not call it a text, and then it comes as bytes.
if ($hashes -is [byte[]]) { $hashes = [Text.Encoding]::UTF8.GetString($hashes) }
if ($hashes) {
    $wanted = if ($hashes -match "(?m)^([0-9a-f]{64})  $([regex]::Escape($name))\r?$") { $Matches[1] }
    if ($wanted -and (-not (Test-Path $program) -or (Get-HashOf $program) -ne $wanted)) {
        Say "AIHawk: getting the newest version."
        $new = Join-Path $here "new-$PID.exe"
        try { Invoke-WebRequest "$from/$name" -OutFile $new -UseBasicParsing } catch { }
        if ((Test-Path $new) -and (Get-HashOf $new) -eq $wanted) {
            # Windows does not write over a program that runs, but lets it take another name.
            Remove-Item (Join-Path $here "old-*.exe") -ErrorAction SilentlyContinue
            if (Test-Path $program) { Move-Item $program (Join-Path $here "old-$PID.exe") -Force }
            Move-Item $new $program
        } else {
            Remove-Item $new -ErrorAction SilentlyContinue
            Say "AIHawk's newest version did not arrive whole, so it was thrown away."
        }
    }
} else {
    Say "AIHawk could not check for its newest version (no connection?). Starting the one on this computer."
}

if (Test-Path $program) {
    # There is no aihawk command on this computer after this: AIHawk's messages say what to type instead.
    $env:AIHAWK_COMMAND = '& "$env:USERPROFILE\.aihawk\bin\aihawk.exe"'
    & $program @args
} else {
    Say "AIHawk could not be installed: check your connection and run this again."
    $global:LASTEXITCODE = 1
}
# As a file, which is how uv keeps it. In the person's own window this would close the window.
if ($PSCommandPath) { exit $global:LASTEXITCODE }
