# What a rented Windows does at its first start, see aws.sh, which fills in what stands between two @. It installs the driver,
# signs in by itself, because only then there is a screen, runs the tour, and switches itself off, which ends it for good.
$ErrorActionPreference = "Stop"
New-Item -ItemType Directory -Force C:\tour | Out-Null

# First of all: whatever happens, it is over after two hours.
Register-ScheduledTask -TaskName end -User SYSTEM -RunLevel Highest -Trigger (New-ScheduledTaskTrigger -Once -At (Get-Date).AddHours(2)) `
    -Action (New-ScheduledTaskAction -Execute shutdown.exe -Argument "/s /f /t 0") | Out-Null

@'
function State($text) {
    Set-Content C:\tour\state.txt $text
    Write-S3Object -BucketName "@BUCKET@" -Key out/state.txt -File C:\tour\state.txt -Region "@REGION@"
}
function Give($file, $as) { if (Test-Path $file) { Write-S3Object -BucketName "@BUCKET@" -Key "out/$as" -File $file -Region "@REGION@" } }
'@ | Set-Content C:\tour\tell.ps1
. C:\tour\tell.ps1

# In the session of somebody who has signed in.
@'
. C:\tour\tell.ps1
Set-Location C:\tour
try {
    State "the tour has begun"
    & "$env:SystemRoot\System32\nvidia-smi.exe" *> C:\tour\nvidia.txt
    Read-S3Object -BucketName "@BUCKET@" -Key in/tour.ps1 -File C:\tour\tour.ps1 -Region "@REGION@" | Out-Null
    $what = @("-Out", "out")
    if ("@VERSION@" -like "*.exe") {
        Read-S3Object -BucketName "@BUCKET@" -Key in/setup.exe -File C:\tour\setup.exe -Region "@REGION@" | Out-Null
        $what += "-Installer", "C:\tour\setup.exe"
    } else { $what += "-Version", "@VERSION@" }
    Start-Sleep 20
    & powershell.exe -ExecutionPolicy Bypass -File C:\tour\tour.ps1 @what *> C:\tour\said.txt
    Compress-Archive C:\tour\out\* C:\tour\tour.zip -Force
} catch { $_ | Out-String | Add-Content C:\tour\said.txt }
Give C:\tour\nvidia.txt nvidia.txt
Give C:\tour\said.txt said.txt
Give C:\tour\tour.zip tour.zip
State "done"
Start-Sleep 60
Stop-Computer -Force
'@ | Set-Content C:\tour\run.ps1

try {
    State "Windows has started, the driver is loaded"
    $all = Get-S3Object -BucketName ec2-windows-nvidia-drivers -KeyPrefix latest -Region us-east-1
    $driver = $all | Where-Object Key -like "*.exe" | Sort-Object LastModified | Select-Object -Last 1
    Read-S3Object -BucketName ec2-windows-nvidia-drivers -Key $driver.Key -File C:\tour\driver.exe -Region us-east-1 | Out-Null
    $p = Start-Process C:\tour\driver.exe "-s -noreboot" -PassThru -Wait
    State "the driver $($driver.Key) ended with $($p.ExitCode)"
    # Otherwise the screen stays on the one that computes its pictures.
    Get-PnpDevice -Class Display -Status OK | Where-Object FriendlyName -like "Microsoft Basic*" | Disable-PnpDevice -Confirm:$false

    # Nobody else ever learns this password, and nobody can connect.
    $b = New-Object byte[] 24
    [Security.Cryptography.RandomNumberGenerator]::Create().GetBytes($b)
    $password = [Convert]::ToBase64String($b) + "aA1!"
    Set-LocalUser Administrator -Password (ConvertTo-SecureString $password -AsPlainText -Force)
    $sign = "HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon"
    Set-ItemProperty $sign AutoAdminLogon "1"
    Set-ItemProperty $sign DefaultUserName Administrator
    Set-ItemProperty $sign DefaultPassword $password
    # It would lie on top of everything.
    New-ItemProperty HKLM:\SOFTWARE\Microsoft\ServerManager DoNotOpenServerManagerAtLogon -Value 1 -PropertyType DWord -Force | Out-Null
    Register-ScheduledTask -TaskName tour -RunLevel Highest -User Administrator -Trigger (New-ScheduledTaskTrigger -AtLogOn -User Administrator) `
        -Action (New-ScheduledTaskAction -Execute powershell.exe -Argument "-WindowStyle Minimized -ExecutionPolicy Bypass -File C:\tour\run.ps1") | Out-Null
    Restart-Computer -Force
} catch {
    $_ | Out-String | Set-Content C:\tour\said.txt
    Give C:\tour\said.txt said.txt
    State "done, but it could not be prepared: $($_.Exception.Message)"
    Start-Sleep 60
    Stop-Computer -Force
}
