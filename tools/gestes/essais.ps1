# Essaie les fonctions de lecture.ps1 sur un arbre inventé. Ne touche ni à l'écran, ni à la souris, ni au clavier.
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
. "$PSScriptRoot/lecture.ps1"

$fautes = 0
function Test-Egal([string]$Quoi, $Lu, $Attendu) {
    if ("$Lu" -cne "$Attendu") {
        Write-Host "échouée : $Quoi : attendu « $Attendu », lu « $Lu »"
        $script:fautes++
    }
}
function New-Noeud($Genre, $Nom, $X = 0, $Y = 0, $L = 1, $H = 1, $Valeur = '', $Clavier = $false) {
    [pscustomobject]@{ Genre = $Genre; Nom = $Nom; X = $X; Y = $Y; L = $L; H = $H; Valeur = $Valeur; Actif = $true; Clavier = $Clavier }
}

$vue = @(
    New-Noeud 'Image' 'Plan : Réseau du siège, 13 équipements, 14 câbles' 8 31 1000 690
    New-Noeud 'StatusBar' 'Équipement choisi : SW-Core'
    New-Noeud 'StatusBar' ''
    New-Noeud 'StatusBar' 'Renommé : SW-Core.'
    New-Noeud 'Button' 'SW-Core, Switch de cœur (core), 10.0.99.1/24, choisi' 400 200 61 40
    New-Noeud 'Button' 'SW-Core-2, Switch administrable' 500 300 40 40
    New-Noeud 'Button' 'Annuler' 60 40 36 36
    New-Noeud 'Button' 'Câble entre SW-Core (1/1) et FW-1 (1), cuivre' 420 100 20 90
    New-Noeud 'Edit' "Nom de l'équipement" 380 240 120 30 'SW-Core' $true
)
Test-Egal 'nœud par nom' (Find-Noeud $vue 'Annuler' 'Button').X 60
Test-Egal 'nœud absent' (Find-Noeud $vue 'annuler' 'Button') ''
Test-Egal 'équipement, pas son voisin de nom' (Find-Equipement $vue 'SW-Core').X 400
Test-Egal 'équipement absent' (Find-Equipement $vue 'SW') ''
Test-Egal 'équipements, sans le câble' @(Find-Equipements $vue).Count 2
Test-Egal 'choisi' (Test-Choisi (Find-Equipement $vue 'SW-Core')) $true
Test-Egal 'pas choisi' (Test-Choisi (Find-Equipement $vue 'SW-Core-2')) $false
Test-Egal 'pas là, pas choisi' (Test-Choisi $null) $false
$plan = Read-Plan $vue
Test-Egal 'plan' "$($plan.Titre)/$($plan.Equipements)/$($plan.Cables)" 'Réseau du siège/13/14'
Test-Egal 'plan absent' (Read-Plan @($vue[1])) ''
Test-Egal 'choix' (Read-Choix $vue) 'Équipement choisi : SW-Core'
foreach ($dit in 'Aucun équipement choisi', '13 éléments choisis', 'Câble entre SW-Core (1/1) et FW-1 (1), cuivre, choisi') {
    Test-Egal "choix : $dit" (Read-Choix @(New-Noeud 'StatusBar' $dit)) $dit
}
Test-Egal 'message' (Read-Message $vue) 'Renommé : SW-Core.'
Test-Egal 'aucun message' (Read-Message @($vue[1], $vue[2])) ''
Test-Egal 'clavier' (Read-Clavier $vue).Valeur 'SW-Core'
Test-Egal 'champ de la petite barre' (Test-Renomme $vue) $false
Test-Egal 'champ sur le plan' (Test-Renomme ($vue + (New-Noeud 'Group' 'Renommer'))) $true
Test-Egal 'personne n''écrit' (Test-Renomme @($vue[0])) $false
Test-Egal 'milieu' ((Get-Milieu $vue[4]) -join ',') '430,220'
Test-Egal 'plan nu' (Find-Dessus $vue 700 600) ''
Test-Egal 'équipement dessus' (Find-Dessus $vue 510 310).Nom 'SW-Core-2, Switch administrable'
Test-Egal 'équipement découvert' (Find-Dessus $vue 510 310 'SW-Core-2, Switch administrable') ''
Test-Egal 'équipement sous une barre' (Find-Dessus ($vue + (New-Noeud 'Group' 'Équipement choisi' 480 290 200 50)) 510 310 'SW-Core-2, Switch administrable').Nom 'Équipement choisi'
Test-Egal 'un câble ne couvre rien' (Find-Dessus $vue 430 150) ''
Test-Egal 'un groupe de toute la fenêtre ne compte pas' (Find-Dessus ($vue + (New-Noeud 'Group' 'Tout' 0 0 1100 800)) 700 600) ''
$repos = @(
    New-Noeud 'MenuItem' 'Système' 0 0 30 30
    New-Noeud 'Image' 'Plan : Schéma vide, 0 équipements, 0 câbles' 8 31 1000 690
    New-Noeud 'StatusBar' 'Aucun équipement choisi' 8 31
    New-Noeud 'Edit' 'Chercher un équipement' 300 40 200 36
)
Test-Egal 'au repos, malgré le menu de la barre de titre' (Test-Repos $repos) $true
Test-Egal 'un équipement choisi' (Test-Repos $vue) $false
foreach ($ouvert in @(
        (New-Noeud 'MenuItem' 'Copier' 400 300), (New-Noeud 'Window' 'Brancher sur SW-Core' 400 300), (New-Noeud 'Group' 'Renommer' 400 300),
        (New-Noeud 'Edit' 'Chercher un équipement' 300 600 200 36 'imp'),
        (New-Noeud 'StatusBar' 'Câble automatique en main : cliquez le premier équipement.' 8 31))) {
    Test-Egal "pas au repos : $($ouvert.Nom)" (Test-Repos ($repos + $ouvert)) $false
}
$ports = @((New-Noeud 'Window' 'Brancher sur SW-Core' 400 300 332 300), (New-Noeud 'Button' 'Port 1/6, libre, fibre' 410 400 90 40 '' $true))
Test-Egal 'ports montrés' (Test-Ports $ports 'SW-Core') $true
Test-Egal 'ports d''un autre' (Test-Ports $ports 'SW-Etage2') $false
Test-Egal 'pourtour' @(Get-Pourtour $vue[4] 9 10).Count 28
Test-Egal 'pourtour hors de l''icône' @(Get-Pourtour $vue[4] 9 10 | Where-Object { Find-Dessus @($vue[0], $vue[4]) $_.X $_.Y }).Count 0
Test-Egal 'tour' ((Get-Tour @($vue[4], $vue[5]) 10) -join ',') '390,190,550,350'
$ecart = Get-Ecart $vue 'SW-Core' 'SW-Core-2'
Test-Egal 'écart' "$($ecart.X),$($ecart.Y)" '-100,-100'
Test-Egal 'rien ne bouge' ((Get-Empreinte $vue) -ceq (Get-Empreinte $vue)) $true
Test-Egal 'relevé' (Format-Releve $vue[1..3]) '3 nœuds : StatusBar « Équipement choisi : SW-Core », StatusBar « Renommé : SW-Core. »'
Test-Egal 'relevé vide' (Format-Releve @()) '0 nœuds : '
Test-Egal 'une vue vide se dit' (Format-Vue $null) 'arbre vide'
Test-Egal 'une vue se dit' ((Format-Vue $vue).Contains('clavier : Edit « Nom de l''équipement »')) $true

if ($fautes) { Write-Host "$fautes faute(s)"; exit 1 }
Write-Host 'Lecture de l''arbre : tous les essais réussis.'
