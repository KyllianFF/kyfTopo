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

# Ce qui couvre le plan en ce point : un bouton, un champ, un panneau. Rien si le plan est nu, ou s'il n'y a que cet équipement.
function Find-Dessus($Noeuds, [int]$X, [int]$Y, [string]$Sauf) {
    $plan = Read-Plan $Noeuds
    $Noeuds | Where-Object {
        ($_.Genre -cin 'Button', 'Edit' -or $_.Genre -ceq 'Group' -and $_.Nom) -and $_.Nom -cne $Sauf -and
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
