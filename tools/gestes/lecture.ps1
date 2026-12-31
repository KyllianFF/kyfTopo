# Ce que gestes.ps1 lit dans l'arbre d'accessibilité. Rien ici n'appelle Windows : essais.ps1 les essaie partout.

# Les nœuds de ce nom exact, et de ce genre s'il est donné.
function Find-Noeud($Noeuds, [string]$Nom, [string]$Genre) {
    $Noeuds | Where-Object { $_.Nom -ceq $Nom -and (-not $Genre -or $_.Genre -ceq $Genre) }
}

# Les équipements du plan. Chacun s'appelle « NOM, type, adresse, choisi » ; un câble qui a le clavier a aussi son nœud.
function Find-Equipements($Noeuds) {
    $Noeuds | Where-Object { $_.Genre -ceq 'Button' -and $_.Nom.Contains(', ') -and $_.Nom -cnotmatch '^Câble entre ' }
}
function Find-Equipement($Noeuds, [string]$Nom) {
    Find-Equipements $Noeuds | Where-Object { $_.Nom.StartsWith("$Nom, ", [StringComparison]::Ordinal) } | Select-Object -First 1
}

# « Annuler », dans la barre du haut : le message du bas a un bouton de même nom. Et la recherche du haut, pas celle du catalogue.
function Find-Annuler($Noeuds) { Find-Noeud $Noeuds 'Annuler' 'Button' | Sort-Object Y | Select-Object -First 1 }
function Find-Recherche($Noeuds) { Find-Noeud $Noeuds 'Chercher un équipement' 'Edit' | Sort-Object Y | Select-Object -First 1 }

function Test-Choisi($Noeud) { $null -ne $Noeud -and $Noeud.Nom.EndsWith(', choisi', [StringComparison]::Ordinal) }

# Le nom du schéma et ses nombres. Rien si le plan n'est pas dans l'arbre.
function Read-Plan($Noeuds) {
    foreach ($noeud in $Noeuds) {
        if ($noeud.Genre -ceq 'Image' -and $noeud.Nom -cmatch '^Plan : (.*), (\d+) équipements, (\d+) câbles$') {
            return [pscustomobject]@{ Titre = $Matches[1]; Equipements = [int]$Matches[2]; Cables = [int]$Matches[3]; Noeud = $noeud }
        }
    }
}

# Ce que le plan annonce comme choisi.
function Read-Choix($Noeuds) {
    $choix = $Noeuds | Where-Object {
        $_.Genre -ceq 'StatusBar' -and $_.Nom -cmatch '^(Aucun équipement choisi$|Équipement choisi : |Câble entre |\S+ éléments? choisis$)'
    }
    if ($choix) { @($choix)[0].Nom } else { '' }
}

# Les autres annonces : messages, résultats, refus.
function Read-Message($Noeuds) {
    $choix = Read-Choix $Noeuds
    $dits = $Noeuds | Where-Object { $_.Genre -ceq 'StatusBar' -and $_.Nom -and $_.Nom -cne $choix }
    @($dits | ForEach-Object Nom) -join ' | '
}

# Ce qui a le clavier dans la fenêtre.
function Read-Clavier($Noeuds) { $Noeuds | Where-Object { $_.Clavier -and $_.Genre -cne 'Window' } | Select-Object -Last 1 }

# Le nom d'un équipement s'écrit sur le plan. La petite barre a un champ de même nom : seule cette zone les distingue.
function Test-Renomme($Noeuds) {
    $clavier = Read-Clavier $Noeuds
    [bool](Find-Noeud $Noeuds 'Renommer' 'Group') -and $clavier -and $clavier.Nom -ceq "Nom de l'équipement"
}

# Vrai si rien n'est ouvert, ni choisi, ni en main. Au-dessus du plan, la barre de titre a ses propres menus : ils ne comptent pas.
function Test-Repos($Noeuds) {
    $plan = Read-Plan $Noeuds
    if (-not $plan -or (Read-Choix $Noeuds) -cne 'Aucun équipement choisi') { return $false }
    # Une tuile ou un câble en main dit ce qu'il attend.
    if ((Read-Message $Noeuds) -cmatch '(cliquez|choisissez) ') { return $false }
    $ouverts = $Noeuds | Where-Object {
        $_.Y -ge $plan.Noeud.Y -and (
            $_.Genre -cin 'MenuItem', 'RadioButton', 'ListItem', 'Window' -or
            ($_.Genre -ceq 'Group' -and $_.Nom -cin 'Renommer', 'Insérer', 'Ajouter un équipement') -or
            ($_.Genre -ceq 'Edit' -and $_.Nom -ceq 'Chercher un équipement' -and $_.Valeur)
        )
    }
    -not $ouverts
}

# Les ports de cet équipement sont montrés, et le clavier est sur un port libre, ou sur le bouton qui en ajoute un.
function Test-Ports($Noeuds, [string]$Nom) {
    $clavier = Read-Clavier $Noeuds
    [bool](Find-Noeud $Noeuds "Brancher sur $Nom" 'Window') -and $clavier -and
        $clavier.Nom -cmatch '^Port .+, libre|^Aucun port libre|^Ajouter un port'
}

# Des points sur le tour d'une place, à cette distance, de proche en proche.
function Get-Pourtour($Noeud, [int]$Loin, [int]$Pas) {
    $gauche, $haut, $droite, $bas = Get-Tour @($Noeud) $Loin
    for ($x = $gauche; $x -le $droite; $x += $Pas) { [pscustomobject]@{ X = $x; Y = $haut }; [pscustomobject]@{ X = $x; Y = $bas } }
    for ($y = $haut; $y -le $bas; $y += $Pas) { [pscustomobject]@{ X = $gauche; Y = $y }; [pscustomobject]@{ X = $droite; Y = $y } }
}

# Le milieu d'un nœud, en pixels entiers.
function Get-Milieu($Noeud) { [int][math]::Floor($Noeud.X + $Noeud.L / 2), [int][math]::Floor($Noeud.Y + $Noeud.H / 2) }

# La plus petite place qui contient tous ces nœuds, élargie : gauche, haut, droite, bas.
function Get-Tour($Noeuds, [int]$Marge) {
    $gauche = ($Noeuds | Measure-Object X -Minimum).Minimum
    $haut = ($Noeuds | Measure-Object Y -Minimum).Minimum
    $droite = ($Noeuds | ForEach-Object { $_.X + $_.L } | Measure-Object -Maximum).Maximum
    $bas = ($Noeuds | ForEach-Object { $_.Y + $_.H } | Measure-Object -Maximum).Maximum
    [int]($gauche - $Marge), [int]($haut - $Marge), [int]($droite + $Marge), [int]($bas + $Marge)
}

# Ce qui couvre le plan en ce point : un équipement, un champ, un panneau. Rien si le plan est nu, ou s'il n'y a que cet équipement.
# Un câble ne couvre rien : la place qu'il annonce est bien plus large que son trait.
function Find-Dessus($Noeuds, [int]$X, [int]$Y, [string]$Sauf) {
    $plan = Read-Plan $Noeuds
    $Noeuds | Where-Object {
        ($_.Genre -cin 'Button', 'Edit', 'Window', 'MenuItem', 'RadioButton', 'ListItem', 'Tab' -or $_.Genre -ceq 'Group' -and $_.Nom) -and $_.Nom -cne $Sauf -and $_.Nom -cnotmatch '^Câble entre ' -and
        $X -ge $_.X -and $X -lt $_.X + $_.L -and $Y -ge $_.Y -and $Y -lt $_.Y + $_.H -and
        # Un groupe grand comme le plan n'est pas un panneau posé dessus.
        ($_.L * $_.H -lt $plan.Noeud.L * $plan.Noeud.H / 2)
    } | Select-Object -First 1
}

# De combien un équipement a bougé par rapport à un autre, resté en place : la vue peut glisser.
function Get-Ecart($Noeuds, [string]$Nom, [string]$Repere) {
    $un = Find-Equipement $Noeuds $Nom
    $autre = Find-Equipement $Noeuds $Repere
    if (-not $un -or -not $autre) { throw "« $Nom » ou « $Repere » n'est pas à l'écran." }
    [pscustomobject]@{ X = $un.X - $autre.X; Y = $un.Y - $autre.Y }
}

# La place des équipements et le texte des annonces, en une ligne : deux lectures égales, et plus rien ne bouge.
function Get-Empreinte($Noeuds) {
    $lignes = $Noeuds | ForEach-Object { '{0}|{1}|{2}|{3:0}|{4:0}|{5:0}|{6:0}' -f $_.Genre, $_.Nom, $_.Valeur, $_.X, $_.Y, $_.L, $_.H }
    @($lignes) -join "`n"
}

# Le nombre de nœuds et les premiers noms, tels quels : de quoi juger la lecture elle-même.
function Format-Releve($Noeuds, [int]$Nombre = 10) {
    $noms = @($Noeuds | Where-Object { $_.Nom } | Select-Object -First $Nombre | ForEach-Object { "$($_.Genre) « $($_.Nom) »" })
    "$(@($Noeuds).Count) nœuds : $($noms -join ', ')"
}

# L'état de la fenêtre en peu de mots, pour une étape échouée.
function Format-Vue($Noeuds) {
    if (-not $Noeuds) { return 'arbre vide' }
    $plan = Read-Plan $Noeuds
    $clavier = Read-Clavier $Noeuds
    $zones = @($Noeuds | Where-Object { $_.Genre -cin 'Group', 'Window' -and $_.Nom } | ForEach-Object Nom)
    $champs = @($Noeuds | Where-Object { $_.Genre -ceq 'Edit' } | ForEach-Object { "« $($_.Nom) » = « $($_.Valeur) »" })
    $equipements = @(Find-Equipements $Noeuds | ForEach-Object { ($_.Nom -split ', ')[0] })
    @(
        "plan : $(if ($plan) { "$($plan.Titre), $($plan.Equipements) équipements, $($plan.Cables) câbles" } else { 'absent' })"
        "choix : $(Read-Choix $Noeuds)"
        "annonces : $(Read-Message $Noeuds)"
        "clavier : $(if ($clavier) { "$($clavier.Genre) « $($clavier.Nom) »" } else { 'personne' })"
        "zones : $($zones -join ', ')"
        "champs : $($champs -join ', ')"
        "équipements : $($equipements -join ', ')"
    ) -join "`n         "
}
