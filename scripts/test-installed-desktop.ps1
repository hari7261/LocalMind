param([Parameter(Mandatory=$true)][string]$Installer)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes
$Install = Join-Path $env:TEMP ('localmind-e2e-' + [Guid]::NewGuid().ToString('N'))
$Installer = (Resolve-Path $Installer).Path
$App = $null
$AppData = Join-Path $env:APPDATA 'com.localmind.desktop'
if (Test-Path $AppData) { throw 'Use a disposable Windows profile with no existing LocalMind workspace' }
$Title = 'Release verification ' + [Guid]::NewGuid().ToString('N')
function Find-Control([string]$Name,[string]$Kind,[int]$Seconds=40) {
 $until = [DateTime]::UtcNow.AddSeconds($Seconds)
 do {
  $App.Refresh()
  if ($App.HasExited) { throw 'Desktop application exited' }
  if ($App.MainWindowHandle -ne [IntPtr]::Zero) {
   $root = [System.Windows.Automation.AutomationElement]::FromHandle($App.MainWindowHandle)
   $nameCondition = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::NameProperty,$Name)
   $type = [System.Windows.Automation.ControlType]::$Kind
   $kindCondition = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ControlTypeProperty,$type)
   $condition = New-Object System.Windows.Automation.AndCondition($nameCondition,$kindCondition)
   $found = $root.FindFirst([System.Windows.Automation.TreeScope]::Descendants,$condition)
   if ($null -ne $found -and $found.Current.IsEnabled) { return $found }
  }
  Start-Sleep -Milliseconds 500
 } while ([DateTime]::UtcNow -lt $until)
 throw "Missing or disabled UI element: $Name ($Kind)"
}
function Click([string]$Name,[int]$Seconds=40) {
 $el = Find-Control $Name 'Button' $Seconds
 $el.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
}
function Set-Value([string]$Name,[string]$Value) {
 $el = Find-Control $Name 'Edit'
 $el.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).SetValue($Value)
}
function Assert-AssistantReply([string]$Expected,[int]$Seconds=330) {
 $group=Find-Control 'Assistant response' 'Group' $Seconds
 $textCondition=New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ControlTypeProperty,[System.Windows.Automation.ControlType]::Text)
 $textNodes=$group.FindAll([System.Windows.Automation.TreeScope]::Descendants,$textCondition)
 $actual=(@($textNodes | ForEach-Object { $_.Current.Name }) -join ' ').Trim()
 if ($actual -notmatch $Expected) { throw "Assistant response did not match expected answer: $actual" }
}
function Start-App {
 $script:App = Start-Process $Exe.FullName -PassThru
 $null = Find-Control 'Workspace' 'Button' 90
}
function Stop-App {
 if ($App -and !$App.HasExited) {
  $null=$App.CloseMainWindow()
  if (!$App.WaitForExit(15000)) { throw 'Desktop did not shut down cleanly' }
 }
}
try {
 $p=Start-Process $Installer -ArgumentList "/S /D=$Install" -Wait -PassThru
 if ($p.ExitCode -ne 0) { throw "Installer failed: $($p.ExitCode)" }
 $Exe=Get-ChildItem $Install -Recurse -Filter 'localmind-desktop.exe' | Select-Object -First 1
 if (!$Exe) { throw 'Installed desktop binary not found' }
 foreach ($file in @('localmind-worker.exe','llama-embedding.exe','gemma-3-1b-it-Q4_K_M.gguf','bge-small-en-v1.5-q8_0.gguf')) {
  if (!(Get-ChildItem $Install -Recurse -Filter $file | Select-Object -First 1)) { throw "Offline resource missing: $file" }
 }
 Start-App
 Click 'Models'
 Click 'Register included model' 180
 Click 'Knowledge'
 Click 'Register included BGE embedding model' 120
 Click 'Workspace'
 Set-Value 'New conversation' $Title
 Click 'Create'
 $null=Find-Control $Title 'Button'
 Set-Value 'Message' 'Answer with the number only: what number is 42?'
 Click 'Generate offline'
 # This control is rendered only for a persisted assistant response.
 Click 'Retrieved sources' 330
 Assert-AssistantReply '\b42\b'
 Stop-App
 Start-App
 Click $Title
 $null=Find-Control 'Retrieved sources' 'Button' 40
 Assert-AssistantReply '\b42\b' 40
 Stop-App
 Write-Output 'PASS: installed desktop, included model registration, correct real-model answer, restart persistence'
} finally {
 if ($App -and !$App.HasExited) { Stop-Process -Id $App.Id -Force -ErrorAction SilentlyContinue }
 # Only delete the unique installation directory generated for this run.
 if (Test-Path $Install) { Remove-Item $Install -Recurse -Force }

}
