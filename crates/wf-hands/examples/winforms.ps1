# A window made with Windows Forms, with one of each kind of control. Its last line says what the program itself holds, but not of "Quiet": nothing
# is to be seen of that. What is pressed is written into $log, when it is given.
param($log)
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
[Windows.Forms.Application]::EnableVisualStyles()
$w = New-Object Windows.Forms.Form -Property @{ Text = 'Forms form'; Width = 700; Height = 600; StartPosition = 'Manual'; Location = '60,40' }
$script:y = 10
function hear($t) { if ($log) { [IO.File]::AppendAllText($log, "$t`n") } }
function add($c, $label) { if ($label) { $w.Controls.Add((New-Object Windows.Forms.Label -Property @{ Text = $label; Left = 10; Top = $script:y + 3; Width = 110 })) }; $c.Left = 130; $c.Top = $script:y; if ($c.Width -lt 200) { $c.Width = 220 }; $w.Controls.Add($c); $script:y += $c.Height + 8; $c }
$name = add (New-Object Windows.Forms.TextBox) 'Name'
$notes = add (New-Object Windows.Forms.TextBox -Property @{ Multiline = $true; Height = 50; AcceptsReturn = $true }) 'Notes'
$colour = add (New-Object Windows.Forms.ComboBox -Property @{ DropDownStyle = 'DropDownList' }) 'Colour'; [void]$colour.Items.AddRange(@('Red', 'Green', 'Blue'))
$amount = add (New-Object Windows.Forms.NumericUpDown -Property @{ Maximum = 500 }) 'Amount'
$keep = add (New-Object Windows.Forms.CheckBox -Property @{ Text = 'Remember me' })
$post = add (New-Object Windows.Forms.RadioButton -Property @{ Text = 'By post' }); $pick = add (New-Object Windows.Forms.RadioButton -Property @{ Text = 'Pick up' })
$send = add (New-Object Windows.Forms.Button -Property @{ Text = 'Send' }); $quiet = add (New-Object Windows.Forms.Button -Property @{ Text = 'Quiet' }); $slow = add (New-Object Windows.Forms.Button -Property @{ Text = 'Slow' }); $dead = add (New-Object Windows.Forms.Button -Property @{ Text = 'Nothing' })
$rows = New-Object Windows.Forms.ListBox -Property @{ Left = 380; Top = 10; Width = 280; Height = 200 }; 1..300 | ForEach-Object { [void]$rows.Items.Add("Row $_") }; $w.Controls.Add($rows)
$told = New-Object Windows.Forms.Label -Property @{ Left = 380; Top = 230; Width = 290; Height = 120 }; $w.Controls.Add($told)
$script:sent = 0; $script:s = 0
$send.Add_Click({ $script:sent++; hear 'Send' }); $quiet.Add_Click({ hear 'Quiet' }); $slow.Add_Click({ $script:s++; hear 'Slow'; Start-Sleep -Milliseconds 700 })
$t = New-Object Windows.Forms.Timer -Property @{ Interval = 100 }
$t.Add_Tick({ $told.Text = "name=$($name.Text); notes=$($notes.Text -replace "`r`n", '|'); colour=$($colour.Text); amount=$($amount.Value); keep=$($keep.Checked); pick=$($pick.Checked); row=$($rows.SelectedItem); sent=$($script:sent); s=$($script:s)" })
$t.Start(); [void]$w.ShowDialog()
