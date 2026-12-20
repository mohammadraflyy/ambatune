# Drives one of my own test windows through UI Automation (AccessKit exposes Slint's accessible items):
#   -ProcessId <id> -Name "<accessible name>" [-Index n]   invoke the n-th match
#   -ProcessId <id> -Name "<name>" -Value "<text>"       set a text field's value
#   -ProcessId <id> -List                                  print the invokable names
param([Parameter(Mandatory)][int]$ProcessId, [string]$Name, [int]$Index = 0, [switch]$List, [string]$Value)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$A = [System.Windows.Automation.AutomationElement]
# AccessKit builds its tree on the first query, so the first lookups can come back empty.
for ($try = 0; $try -lt 10; $try++) {
    $root = $A::RootElement.FindFirst([System.Windows.Automation.TreeScope]::Children,
        (New-Object System.Windows.Automation.PropertyCondition($A::ProcessIdProperty, $ProcessId)))
    if ($root) {
        $all = $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
        if ($List) { $all | ForEach-Object { "$($_.Current.ControlType.ProgrammaticName) | $($_.Current.Name)" }; exit }
        $hits = @($all | Where-Object { $_.Current.Name -ceq $Name -and $_.Current.ControlType.ProgrammaticName -ne 'ControlType.Text' })
        if ($hits.Count -gt $Index) { break }
    }
    Start-Sleep -Milliseconds 500
}
if ($hits.Count -le $Index) { throw "no element named '$Name' (found $($hits.Count))" }
$el = $hits[$Index]
$p = $null
if ($Value) {
    $el.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).SetValue($Value); "set $Name"; exit
}
if ($el.TryGetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern, [ref]$p)) { $p.Invoke(); "invoked $Name" }
else { throw "'$Name' has no Invoke pattern" }
