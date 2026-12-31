# Une seconde fenêtre, pour Alt+Tab. Elle montre dans son titre ce qui y est tapé. Lancée par gestes.ps1, qui la ferme.
if ($env:GITHUB_ACTIONS -cne 'true' -or $env:KYFTOPO_GESTES -cne '1') {
    Write-Host 'voisine : refusé. Seule la CI de GitHub l''ouvre.'
    exit 1
}

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms
$fenetre = [Windows.Forms.Form]@{ Text = 'Voisine : '; Width = 320; Height = 160; StartPosition = 'Manual' }
$place = [Windows.Forms.Screen]::PrimaryScreen.WorkingArea
$fenetre.Left = $place.Right - $fenetre.Width
$fenetre.Top = $place.Bottom - $fenetre.Height
$champ = [Windows.Forms.TextBox]@{ Dock = 'Top' }
$champ.add_TextChanged({ $fenetre.Text = "Voisine : $($champ.Text)" })
$fenetre.Controls.Add($champ)
[void]$fenetre.ShowDialog()
