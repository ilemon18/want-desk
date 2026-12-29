$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.Encoding]::UTF8
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
$root = [Windows.Automation.AutomationElement]::RootElement
$walker = [Windows.Automation.TreeWalker]::ControlViewWalker
if ($env:NP_OP -eq 'manage_window') {
    $q = ConvertFrom-Json -InputObject $env:NP_ACTION
    $targets = @()
    $window = $walker.GetFirstChild($root)
    while ($window) {
        if ($window.Current.Name -ceq $env:NP_NAME) { $targets += $window }
        $window = $walker.GetNextSibling($window)
    }
    if ($targets.Count -ne 1 -or $targets[0].Current.Name -cne $env:NP_NAME) { throw 'Expected one matching window' }
    $window = $targets[0]
    if ($q.action -in 'position','resize') {
        $transform = $window.GetCurrentPattern([Windows.Automation.TransformPattern]::Pattern)
        if ($q.action -eq 'position') {
            $transform.Move($q.x,$q.y)
            $rect = $window.Current.BoundingRectangle
            $ok = $rect.X -eq $q.x -and $rect.Y -eq $q.y
        } else {
            $transform.Resize($q.width,$q.height)
            $rect = $window.Current.BoundingRectangle
            $ok = $rect.Width -eq $q.width -and $rect.Height -eq $q.height
        }
    } else {
        $pattern = $window.GetCurrentPattern([Windows.Automation.WindowPattern]::Pattern)
        $state = if ($q.action -eq 'minimize') { [Windows.Automation.WindowVisualState]::Minimized } else { [Windows.Automation.WindowVisualState]::Normal }
        $pattern.SetWindowVisualState($state)
        $ok = $pattern.Current.WindowVisualState -eq $state
    }
    if ($ok) { '{"status":"verified"}' } else { '{"status":"unknown"}' }
    return
}
if ($env:NP_OP -eq 'windows') {
    $titles = @()
    $window = $walker.GetFirstChild($root)
    while ($window -and $titles.Count -lt 32) {
        $title = $window.Current.Name
        if ($title -and !$window.Current.IsOffscreen) { $titles += $title.Substring(0,[Math]::Min(96,$title.Length)) }
        $window = $walker.GetNextSibling($window)
    }
    ConvertTo-Json -Compress -InputObject $titles
    return
}
if ($env:NP_OP -eq 'act_ui') { $action = ConvertFrom-Json -InputObject $env:NP_ACTION }
if ($env:NP_OP -eq 'focus_window') {
    $window = $walker.GetFirstChild($root)
    while ($window) {
        if ($window.Current.Name -ceq $env:NP_NAME) { $window.SetFocus(); 'true'; return }
        $window = $walker.GetNextSibling($window)
    }
    throw 'Window not found'
}
$el = [Windows.Automation.AutomationElement]::FocusedElement
while ($el) {
    $parent = $walker.GetParent($el)
    if (!$parent -or $parent.Equals($root)) { break }
    $el = $parent
}
if (!$el -or $el.Equals($root)) { throw 'No foreground window' }
$windowId = $el.GetRuntimeId() -join '.'
$q = @(@{el=$el; parent=$null})
$out = @()
for ($i=0; $i -lt $q.Count; $i++) {
    $el = $q[$i].el
    $name = $el.Current.Name
    $row = @{index=$i; parent=$q[$i].parent; name=$name; role=$el.Current.ControlType.ProgrammaticName}
    if ($env:NP_OP -eq 'inspect_ui' -or ($action -and $i -eq $action.element.index)) {
        $row.window = $windowId
        $row.runtime = $el.GetRuntimeId() -join '.'
        $row.process = $el.Current.ProcessId
        if ($action) {
            foreach ($key in $row.Keys) {
                if ($row[$key] -cne $action.element.$key) { throw 'Stale element' }
            }
            if ($null -ne $action.text) {
                if ($el.Current.IsPassword) { throw 'Protected field' }
                $el.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).SetValue($action.text)
            } else {
                $el.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
            }
            'true'
            return
        }
    }
    if ($name -and $name -ceq $env:NP_NAME) {
        if ($env:NP_OP -eq 'find_element') { ConvertTo-Json -Compress $row; return }
        if ($env:NP_OP -eq 'click_element') {
            $el.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
            'true'
            return
        }
    }
    $out += $row
    $child = $walker.GetFirstChild($el)
    while ($child -and $q.Count -lt 200) {
        $q += @{el=$child;parent=$i}
        $child = $walker.GetNextSibling($child)
    }
}
if ($action -or $env:NP_OP -eq 'click_element') { throw 'Element not found' }
if ($env:NP_OP -eq 'find_element') { 'null'; return }
ConvertTo-Json -Compress -InputObject $out
