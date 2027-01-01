# A window made with WPF: <title> <about how many controls>. In boxes of six, as people make them, and a list of five hundred things that are shown by a template:
# to UI Automation each of them is called by its type, and the same line is used again for another thing when it is scrolled.
param([string]$title, [int]$many = 100)
Add-Type -AssemblyName PresentationFramework
Add-Type -TypeDefinition 'namespace Shop.Models { public class Order { public string Who { get; set; } public string What { get; set; } } }'
[xml]$x = @'
<Window xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation" xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml" Width="1220" Height="740" Left="10" Top="10" Topmost="True" FontSize="9">
 <DockPanel>
  <Menu DockPanel.Dock="Top"><MenuItem Header="File"><MenuItem Header="File one"/></MenuItem><MenuItem Header="Edit"><MenuItem Header="Edit one"/></MenuItem><MenuItem Header="View"/><MenuItem Header="Help"/></Menu>
  <StatusBar DockPanel.Dock="Bottom"><StatusBarItem>Ready</StatusBarItem></StatusBar>
  <ListBox x:Name="orders" DockPanel.Dock="Left" Width="170" AutomationProperties.Name="Orders" VirtualizingStackPanel.IsVirtualizing="True" VirtualizingStackPanel.VirtualizationMode="Recycling">
   <ListBox.ItemTemplate><DataTemplate><StackPanel Orientation="Horizontal"><TextBlock Text="{Binding Who}" Width="70"/><TextBlock Text="{Binding What}"/></StackPanel></DataTemplate></ListBox.ItemTemplate>
  </ListBox>
  <ScrollViewer x:Name="page" VerticalScrollBarVisibility="Auto"><WrapPanel x:Name="all"/></ScrollViewer>
 </DockPanel>
</Window>
'@
$w = [Windows.Markup.XamlReader]::Load((New-Object Xml.XmlNodeReader $x)); $w.Title = $title
$orders = $w.FindName('orders'); $all = $w.FindName('all')
1..500 | % { $o = New-Object Shop.Models.Order; $o.Who = "Customer $_"; $o.What = "Order $($_ * 7)"; [void]$orders.Items.Add($o) }
for ($n = 0; $n * 6 -lt $many; $n++) {
  $g = New-Object Windows.Controls.GroupBox; $g.Header = "Box $n"; $g.Width = 250; $g.Margin = '1'
  $s = New-Object Windows.Controls.StackPanel; $s.Orientation = 'Horizontal'
  $l = New-Object Windows.Controls.TextBlock; $l.Text = "Name $n"; $l.Width = 38
  $t = New-Object Windows.Controls.TextBox; $t.Text = "value $n"; $t.Width = 45; [Windows.Automation.AutomationProperties]::SetName($t, "Field $n")
  $c = New-Object Windows.Controls.CheckBox; $c.Content = "Tick $n"; $c.IsChecked = $n % 2 -eq 0; $c.Margin = '2,0'
  $b = New-Object Windows.Controls.Button; $b.Content = "Go $n"; $b.Width = 36
  $o = New-Object Windows.Controls.ComboBox; [void]$o.Items.Add('Red'); [void]$o.Items.Add('Blue'); $o.SelectedIndex = 0; $o.Width = 44; [Windows.Automation.AutomationProperties]::SetName($o, "Choice $n")
  foreach ($k in $l, $t, $c, $b, $o) { [void]$s.Children.Add($k) }; $g.Content = $s; [void]$all.Children.Add($g)
}
# What the test writes beside this file is done.
$do = "$PSScriptRoot\do.txt"; $clock = New-Object Windows.Threading.DispatcherTimer; $clock.Interval = '0:0:0.04'; $clock.Add_Tick({ if (Test-Path $do) { $what = Get-Content -Raw $do; Remove-Item $do; . ([scriptblock]::Create($what)) } }); $clock.Start()
[void]$w.ShowDialog()
