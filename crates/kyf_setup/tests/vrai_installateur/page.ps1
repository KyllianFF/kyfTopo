# Lit une fenetre de kyfTopo comme un lecteur d'ecran, attend une phrase, puis presse un bouton. Il n'ouvre rien.
# Lance par vrai_installateur, chez GitHub seulement. Sans accent ici : Windows PowerShell 5.1 lit ce fichier dans la langue du PC.
param(
    [Parameter(Mandatory)][string]$Titre,
    [Parameter(Mandatory)][string]$Phrase,
    [string]$Bouton = '',
    [int]$Secondes = 60
)
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = New-Object Text.UTF8Encoding $false
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$element = [Windows.Automation.AutomationElement]
$tous = [Windows.Automation.Condition]::TrueCondition
$nomme = New-Object Windows.Automation.PropertyCondition $element::NameProperty, $Titre
$presse = [Windows.Automation.InvokePattern]::Pattern
$coche = [Windows.Automation.TogglePattern]::Pattern
# Ce qui se presse : un bouton, une case, un lien dans une phrase.
$sortes = [Windows.Automation.ControlType]::Button, [Windows.Automation.ControlType]::CheckBox, [Windows.Automation.ControlType]::Hyperlink
$horloge = [Diagnostics.Stopwatch]::StartNew()
$lu = @()
while ($horloge.Elapsed.TotalSeconds -lt $Secondes) {
    # La page change pendant qu'on la lit : on recommence.
    try {
        $fenetre = $element::RootElement.FindFirst('Children', $nomme)
        if ($fenetre) {
            $elements = @($fenetre.FindAll('Descendants', $tous))
            # Windows ecrit une espace qui ne se coupe pas devant certains signes : elle vaut une espace.
            $lu = @($elements | ForEach-Object { $_.Current.Name -replace [char]0xA0, ' ' })
            if (@($lu | Where-Object { $_.Contains($Phrase) }).Count -gt 0) {
                if (-not $Bouton) { $lu; exit 0 }
                $trouve = $elements | Where-Object {
                    $_.Current.Name -ceq $Bouton -and $_.Current.IsEnabled -and
                    $sortes -contains $_.Current.ControlType
                } | Select-Object -Last 1
                if ($trouve) {
                    # Un bouton qui vient d'arriver ne sert pas tout de suite.
                    Start-Sleep -Milliseconds 800
                    $motif = $null
                    if ($trouve.TryGetCurrentPattern($coche, [ref]$motif)) { $motif.Toggle() }
                    else { $trouve.GetCurrentPattern($presse).Invoke() }
                    $lu
                    exit 0
                }
            }
        }
    }
    catch { $lu = @("relu : $($_.Exception.Message)") }
    Start-Sleep -Milliseconds 100
}
"pas trouve en $Secondes s. Lu en dernier :"
$lu
exit 1
