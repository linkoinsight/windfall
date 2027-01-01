# A window made with Windows Forms: <title> <about how many controls>. In boxes of six, as people make them, and a list and a table of two hundred rows.
param([string]$title, [int]$many = 100)
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
[Windows.Forms.Application]::EnableVisualStyles()
$f = New-Object Windows.Forms.Form; $f.Text = $title; $f.StartPosition = 'Manual'; $f.Location = '10,10'; $f.Size = '1220,740'; $f.TopMost = $true; $f.Font = New-Object Drawing.Font('Segoe UI', 7)
$all = New-Object Windows.Forms.Panel; $all.Dock = 'Fill'; $all.AutoScroll = $true; $all.Name = 'all'
$menu = New-Object Windows.Forms.MenuStrip; foreach ($m in 'File', 'Edit', 'View', 'Help') { $i = $menu.Items.Add($m); [void]$i.DropDownItems.Add("$m one"); [void]$i.DropDownItems.Add("$m two") }
$bar = New-Object Windows.Forms.StatusStrip; [void]$bar.Items.Add('Ready')
$list = New-Object Windows.Forms.ListBox; $list.Name = 'rows'; $list.AccessibleName = 'Rows'; $list.SetBounds(4, 4, 150, 200); 1..200 | % { [void]$list.Items.Add("Row $_") }
$all.Controls.Add($list)
$x = 160; $y = 4
for ($n = 0; $n * 6 -lt $many; $n++) {
  $g = New-Object Windows.Forms.GroupBox; $g.Text = "Box $n"; $g.SetBounds($x, $y, 256, 34)
  $l = New-Object Windows.Forms.Label; $l.Text = "Name $n"; $l.SetBounds(4, 14, 42, 14)
  $t = New-Object Windows.Forms.TextBox; $t.Text = "value $n"; $t.SetBounds(48, 11, 50, 16); $t.AccessibleName = "Field $n"
  $c = New-Object Windows.Forms.CheckBox; $c.Text = "Tick $n"; $c.SetBounds(102, 12, 54, 16); $c.Checked = $n % 2 -eq 0
  $b = New-Object Windows.Forms.Button; $b.Text = "Go $n"; $b.SetBounds(158, 10, 42, 19)
  $o = New-Object Windows.Forms.ComboBox; $o.DropDownStyle = 'DropDownList'; $o.SetBounds(202, 10, 48, 18); $o.AccessibleName = "Choice $n"; [void]$o.Items.Add('Red'); [void]$o.Items.Add('Blue'); $o.SelectedIndex = 0
  $g.Controls.AddRange(@($l, $t, $c, $b, $o)); $all.Controls.Add($g)
  $x += 260; if ($x -gt 950) { $x = 160; $y += 36 }
}
$f.Controls.AddRange(@($all, $menu, $bar)); $f.MainMenuStrip = $menu
# What the test writes beside this file is done.
$do = "$PSScriptRoot\do.txt"; $clock = New-Object Windows.Forms.Timer; $clock.Interval = 40; $clock.Add_Tick({ if (Test-Path $do) { $what = Get-Content -Raw $do; Remove-Item $do; . ([scriptblock]::Create($what)) } }); $clock.Start()
[void]$f.ShowDialog()
