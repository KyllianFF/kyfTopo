# Essaie les fonctions de lecture-fichiers.ps1, sur un arbre inventé et dans un dossier temporaire. Ne touche ni à l'écran, ni à la souris, ni au clavier.
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
. "$PSScriptRoot/lecture-fichiers.ps1"

$fautes = 0
function Test-Egal([string]$Quoi, $Lu, $Attendu) {
    if ("$Lu" -cne "$Attendu") {
        Write-Host "échouée : $Quoi : attendu « $Attendu », lu « $Lu »"
        $script:fautes++
    }
}
function New-Noeud($Genre, $Nom) { [pscustomobject]@{ Genre = $Genre; Nom = $Nom } }

$fixe = [char]0xA0
$vue = @(
    New-Noeud 'Tab' 'Schémas ouverts'
    New-Noeud 'TabItem' 'Agence, onglet 2, onglet 1 sur 2, enregistré'
    New-Noeud 'TabItem' 'Agence, onglet 2 sur 2, changé ailleurs'
    New-Noeud 'Button' 'Agence, onglet 1 sur 1, enregistré'
    New-Noeud 'Window' "Reprendre votre travail$fixe`?"
    New-Noeud 'Text' "«$fixe`Agence$fixe» a changé ailleurs. Voici la nouvelle version."
)
Test-Egal 'onglets' @(Read-Onglets $vue).Count 2
Test-Egal 'rang et nombre' ((Read-Onglets $vue)[1] | ForEach-Object { "$($_.Rang)/$($_.Nombre)" }) '2/2'
Test-Egal 'nœud de l''onglet' (Read-Onglets $vue)[1].Noeud.Nom 'Agence, onglet 2 sur 2, changé ailleurs'
Test-Egal 'état' (Read-Etat $vue 'Agence') 'changé ailleurs'
Test-Egal 'un nom avec une virgule' (Read-Etat $vue 'Agence, onglet 2') 'enregistré'
Test-Egal 'onglet absent' (Read-Etat $vue 'Agenc') ''
Test-Egal 'question' ([bool](Find-Question $vue 'Reprendre votre travail ?')) $true
Test-Egal 'autre question' (Find-Question $vue 'Ce fichier a changé ailleurs') ''
Test-Egal 'mots dits' (Test-Dit $vue '« Agence » a changé ailleurs.') $true
Test-Egal 'mots pas dits' (Test-Dit $vue 'est enregistré') $false

$dossier = New-Item -ItemType Directory (Join-Path ([IO.Path]::GetTempPath()) "kyftopo-lecture-$([guid]::NewGuid().ToString('N'))")
try {
    $chemin = Join-Path $dossier 'essai.kyftopo'
    Write-Schema $chemin 'SW-É1'
    $lu = Read-Schema $chemin
    Test-Egal 'un schéma écrit se relit' (@(Get-Fautes $lu 'SW-É1') -join ' ; ') ''
    Test-Egal 'entrées' ($lu.Entrees -join ', ') 'mimetype, manifest.json, document.json'
    Test-Egal 'un autre équipement est une faute' @(Get-Fautes $lu 'SW-É2').Count 1
    Write-Schema $chemin 'SW-2'
    Test-Egal 'remplacé' ((Read-Schema $chemin).Equipements -join ', ') 'SW-2'
    Test-Egal 'une autre empreinte' ((Read-Schema $chemin).Empreinte -cne $lu.Empreinte) $true
    Test-Egal 'rien à côté' @(Get-ChildItem $dossier).Count 1

    $taille = (Get-Item $chemin).Length
    foreach ($rang in 'local/autre', 'local/kyfTopo/reprise') { $null = New-Item -ItemType File -Force (Join-Path $dossier "$rang/a.bin") }
    Test-Egal 'dossier' (Format-Dossier $dossier) "2 fichier(s) : essai.kyftopo ($taille), local/kyfTopo/reprise/a.bin (0)"
    Test-Egal 'dossier, un seul nommé' (Format-Dossier $dossier 1) "2 fichier(s) : essai.kyftopo ($taille)"

    # Un dossier à nous seuls, et ce qui s'y crée.
    $prive = New-Prive (Join-Path $dossier 'prive')
    $dedans = New-Item -ItemType Directory (Join-Path $prive 'kyfTopo/fenetre-1')
    $permis = 'S-1-5-18', 'S-1-5-32-544', "$([Security.Principal.WindowsIdentity]::GetCurrent().User)" | Sort-Object -Unique
    foreach ($un in $prive, $dedans.FullName) {
        $regles = (Get-Acl -LiteralPath $un).GetAccessRules($true, $true, [Security.Principal.SecurityIdentifier])
        Test-Egal "comptes permis, $(Split-Path -Leaf $un)" (@($regles | ForEach-Object { "$($_.IdentityReference)" } | Sort-Object -Unique) -join ', ') ($permis -join ', ')
    }
    Test-Egal 'droits sans héritage' (Format-Droits $prive).Contains('D:P') $true

    # Les témoins du format, s'ils sont là : des fichiers que ce script n'a pas écrits.
    $temoins = Join-Path $PSScriptRoot '../../testdata/format'
    $temoin = Read-Schema (Join-Path $temoins 'mots-inconnus.kyftopo')
    Test-Egal 'témoin' (@(Get-Fautes $temoin 'SW 1', 'R 1') -join ' ; ') ''
    Test-Egal 'format plus récent' (@(Get-Fautes (Read-Schema (Join-Path $temoins 'plus-recent.kyftopo')) @()) -join ' ; ').Contains('format 2, 1 attendu') $true
}
finally { Remove-Item $dossier -Recurse -Force }

if ($fautes) { Write-Host "$fautes faute(s)"; exit 1 }
Write-Host 'Lecture des fichiers : tous les essais réussis.'
