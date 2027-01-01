# A window made with WPF, with one of each kind of control. Its last line says what the program itself holds. What is pressed is written into $log, when it is given.
param($log)
Add-Type -AssemblyName PresentationFramework
[xml]$x = @'
<Window xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation" xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml" Title="Wpf form" Width="720" Height="620" Left="40" Top="30">
 <Grid Margin="8"><Grid.ColumnDefinitions><ColumnDefinition/><ColumnDefinition/></Grid.ColumnDefinitions>
 <StackPanel>
  <Label Target="{Binding ElementName=name}">Name</Label><TextBox x:Name="name"/>
  <Label Target="{Binding ElementName=letter}">Letter</Label><RichTextBox x:Name="letter" Height="70" AcceptsReturn="True"/>
  <Label Target="{Binding ElementName=colour}">Colour</Label><ComboBox x:Name="colour"><ComboBoxItem>Red</ComboBoxItem><ComboBoxItem>Green</ComboBoxItem><ComboBoxItem>Blue</ComboBoxItem></ComboBox>
  <Label Target="{Binding ElementName=volume}">Volume</Label><Slider x:Name="volume" Maximum="100"/>
  <Label Target="{Binding ElementName=day}">Day</Label><DatePicker x:Name="day"/>
  <CheckBox x:Name="keep" Margin="0,8">Remember me</CheckBox>
  <RadioButton x:Name="post" GroupName="g">By post</RadioButton><RadioButton x:Name="pick" GroupName="g">Pick up</RadioButton>
  <Button x:Name="send" Margin="0,8">Send</Button><Button x:Name="nothing">Nothing</Button>
  <Expander Header="More"><TextBlock>There is more here</TextBlock></Expander>
 </StackPanel>
 <StackPanel Grid.Column="1" Margin="12,0,0,0">
  <Label Target="{Binding ElementName=rows}">Rows</Label><ListBox x:Name="rows" Height="160"/>
  <TreeView x:Name="tree" Height="120"><TreeViewItem Header="Animals"><TreeViewItem Header="Cat"/><TreeViewItem Header="Dog"/></TreeViewItem><TreeViewItem Header="Plants"><TreeViewItem Header="Oak"/></TreeViewItem></TreeView>
  <TabControl Height="90"><TabItem Header="First"><TextBlock>One</TextBlock></TabItem><TabItem x:Name="second" Header="Second"><TextBlock>Two</TextBlock></TabItem></TabControl>
  <TextBlock x:Name="told" TextWrapping="Wrap"/>
 </StackPanel></Grid>
</Window>
'@
$w = [Windows.Markup.XamlReader]::Load((New-Object Xml.XmlNodeReader $x))
$f = { param($n) $w.FindName($n) }
1..500 | ForEach-Object { [void](& $f rows).Items.Add("Row $_") }
function hear($t) { if ($log) { [IO.File]::AppendAllText($log, "$t`n") } }
$script:sent = 0; (& $f send).Add_Click({ $script:sent++; hear 'Send' }); (& $f nothing).Add_Click({ hear 'Nothing' })
$t = New-Object Windows.Threading.DispatcherTimer; $t.Interval = [TimeSpan]::FromMilliseconds(100)
$t.Add_Tick({ $l = & $f letter; $s = (New-Object Windows.Documents.TextRange($l.Document.ContentStart, $l.Document.ContentEnd)).Text.Trim() -replace "`r`n", "|"
  $d = (& $f day).SelectedDate
  (& $f told).Text = "name=$((& $f name).Text); letter=$s; colour=$((& $f colour).Text); volume=$([int](& $f volume).Value); day=$(if ($d) { $d.ToString('yyyy-MM-dd') }); keep=$((& $f keep).IsChecked); pick=$((& $f pick).IsChecked); row=$((& $f rows).SelectedItem); tree=$((& $f tree).SelectedItem.Header); second=$((& $f second).IsSelected); sent=$($script:sent)" })
$t.Start(); [void]$w.ShowDialog()
