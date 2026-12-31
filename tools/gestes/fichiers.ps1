# Les étapes des fichiers : enregistrer, ouvrir, fermer, reprendre après un arrêt forcé, changé ailleurs. gestes.ps1 les charge et les
# fait en premier.
#
# Chaque étape lance kyfTopo avec un dossier neuf et des données locales à elle : rien ne passe de l'une à l'autre.
if ($env:GITHUB_ACTIONS -cne 'true' -or $env:KYFTOPO_GESTES -cne '1') {
    Write-Host 'fichiers : refusé. Il prend la souris et le clavier ; seule la CI de GitHub pose KYFTOPO_GESTES=1.'
    exit 1
}
. "$PSScriptRoot/lecture-fichiers.ps1"

# Un dossier neuf, avec de quoi ranger les données locales. Sans espace ni accent : son chemin se tape au clavier.
function New-Dossier {
    if (-not $env:RUNNER_TEMP) { throw 'attendu : RUNNER_TEMP, le dossier temporaire de la machine de GitHub' }
    $racine = Join-Path $env:RUNNER_TEMP "kyftopo-$([guid]::NewGuid().ToString('N').Substring(0, 8))"
    $null = New-Item -ItemType Directory $racine
    $locales = New-Prive (Join-Path $racine 'local')
    [pscustomobject]@{ Chemin = (Get-Item $racine).FullName; Locales = $locales }
}

function Start-Fichiers($Dossier, [string[]]$Fichiers) {
    Stop-Programme $application
    $null = Start-Kyftopo -Fichiers $Fichiers -Donnees $Dossier.Locales
    Set-Disposition $americain
}

# Attend que quelque chose soit vrai sur le disque, et le rend. kyfTopo peut être en train d'écrire : une erreur se retente.
function Wait-Disque([string]$Voulu, [scriptblock]$Lecture, [int]$Patience = 15000) {
    $montre = [Diagnostics.Stopwatch]::StartNew()
    do {
        $refus = $null
        try {
            $rendu = & $Lecture
            if ($rendu) { return $rendu }
        }
        catch { $refus = $_.Exception.GetBaseException() }
        Start-Sleep -Milliseconds 100
    } while ($montre.ElapsedMilliseconds -lt $Patience)
    throw [Exception]::new("attendu sur le disque : $Voulu", $refus)
}

# Le fichier existe, il est entier, et il a ces équipements.
function Wait-Schema([string]$Chemin, [string[]]$Equipements) {
    $null = Wait-Disque "$Chemin" { Test-Path -LiteralPath $Chemin }
    $derniers = [Collections.Generic.List[string]]::new()
    try {
        Wait-Disque "$Chemin avec $($Equipements -join ', ')" {
            $relu = Read-Schema $Chemin
            $derniers.Clear()
            foreach ($faute in Get-Fautes $relu $Equipements) { $derniers.Add($faute) }
            if ($derniers.Count -eq 0) { $relu }
        }
    }
    catch { throw [Exception]::new("$($_.Exception.Message) ; lu : $($derniers -join ' ; ')", $_.Exception.InnerException) }
}

# L'onglet de ce fichier est à cet état, et la fenêtre porte son nom.
function Wait-Onglet([string]$Fichier, [string]$Etat, [int]$Patience = 15000) {
    $null = Wait-Vue "l'onglet « $Fichier », $Etat, et le titre « $Fichier – kyfTopo »" {
        param($v)
        (Read-Etat $v $Fichier) -ceq $Etat -and [KyfTopo.Gestes.Poste]::Titre($fenetre) -ceq "$Fichier – kyfTopo"
    } $Patience
}

function Wait-Equipement([string]$Voulu, [int]$Patience = 15000) {
    $null = Wait-Vue "« $Voulu » seul sur le plan" {
        param($v) (Find-Equipement $v $Voulu) -and (Read-Plan $v).Equipements -eq 1
    } $Patience
}

# Tout ce que kyfTopo montre, et ce qu'il y a dans la boîte de Windows.
function Write-Boite {
    Write-Sonde 'fenêtres de kyfTopo' { [KyfTopo.Gestes.Poste]::Fenetres($application.Id) }
    $ouverte = [KyfTopo.Gestes.Poste]::Boite($application.Id)
    if ($ouverte -eq [IntPtr]::Zero) { return }
    Write-Sonde 'boîte de Windows' { Format-Releve ([KyfTopo.Gestes.Poste]::Arbre($ouverte)) 80 }
}

# Tape un chemin entier dans la boîte de Windows, puis Entrée. Rend le nom qu'elle proposait.
function Send-Chemin([string]$Chemin) {
    $montre = [Diagnostics.Stopwatch]::StartNew()
    $champ = $null
    while (-not ($champ -and $champ.Genre -ceq 'Edit')) {
        if ($montre.Elapsed.TotalSeconds -gt 20) {
            Write-Boite
            throw "attendu : la boîte de Windows, le clavier dans le nom ; devant : $([KyfTopo.Gestes.Poste]::Devant()) ; clavier : $(if ($champ) { "$($champ.Genre) « $($champ.Nom) »" })"
        }
        Start-Sleep -Milliseconds 200
        $boite = [KyfTopo.Gestes.Poste]::Boite($application.Id)
        # Elle se remplit encore : la lecture peut échouer.
        if ($boite -ne [IntPtr]::Zero -and [KyfTopo.Gestes.Poste]::EstDevant($boite)) {
            try { $champ = Read-Clavier ([KyfTopo.Gestes.Poste]::Arbre($boite)) } catch { $champ = $null }
        }
    }
    $propose = $champ.Valeur
    Write-Boite
    Write-Sonde 'clavier dans la boîte' { "$($champ.Genre) « $($champ.Nom) » = « $propose »" }
    # Pendant que ses suggestions se remplissent, la boîte peut perdre une lettre : on relit, on efface et on retape.
    foreach ($essai in 1..3) {
        Send-Touche 'Debut'
        Send-Touche 'Fin' 'Maj'
        Send-Touche 'Suppr'
        Write-Texte $Chemin $boite
        $montre.Restart()
        do {
            Start-Sleep -Milliseconds 100
            try { $champ = Read-Clavier ([KyfTopo.Gestes.Poste]::Arbre($boite)) } catch { $champ = $null }
            $ecrit = if ($champ) { $champ.Valeur } else { '' }
        } until ($ecrit -ceq $Chemin -or $montre.Elapsed.TotalSeconds -gt 3)
        if ($ecrit -ceq $Chemin) { break }
        Write-Host "    sonde, chemin mal tapé, essai $essai : « $ecrit »"
        if ($essai -eq 3) { throw "attendu : « $Chemin » dans la boîte, en trois essais ; lu : « $ecrit »" }
    }
    Send-Touche 'Entree'
    $montre.Restart()
    $relance = $false
    while (($reste = [KyfTopo.Gestes.Poste]::Boite($application.Id)) -ne [IntPtr]::Zero) {
        if ($montre.Elapsed.TotalSeconds -gt 10) {
            Write-Boite
            throw "attendu : la boîte fermée ; devant : $([KyfTopo.Gestes.Poste]::Devant())"
        }
        # La liste des suggestions peut prendre la première Entrée pour elle.
        if (-not $relance -and $montre.Elapsed.TotalSeconds -gt 3 -and $reste -eq $boite -and [KyfTopo.Gestes.Poste]::EstDevant($boite)) {
            $relance = $true
            Send-Touche 'Entree'
        }
        Start-Sleep -Milliseconds 100
    }
    Wait-Devant $fenetre 'kyfTopo'
    $propose
}

# Renomme au clavier le seul équipement du plan. Rend la main aussitôt : l'enregistrement n'a pas encore eu lieu.
function Rename-Seul([string]$Ancien, [string]$Nouveau) {
    Invoke-ClicNoeud (Find-Noeud (Wait-Calme) 'Tout voir' 'Button')
    Select-Equipement $Ancien
    Send-Touche 'F2'
    Wait-Champ
    Write-Texte $Nouveau
    Wait-Ecrit $Nouveau
    Send-Touche 'Entree'
}

# Pose une imprimante au clavier, sur le schéma vide du lancement, et la nomme.
function Add-Imprimante([string]$Nouveau) {
    # Le clavier quitte la recherche, s'il y est : « a » s'y écrirait.
    Invoke-ClicNoeud (Find-Noeud (Wait-Calme) 'Tout voir' 'Button')
    Open-Catalogue 'imp'
    $tuile = 'Ajouter : Imprimante ou multifonction'
    Move-Clavier 'la tuile' { param($c) $c.Nom -ceq $tuile }
    Send-Touche 'Entree'
    Wait-Equipement 'IMP 1'
    Rename-Seul 'IMP 1' $Nouveau
    Wait-Equipement $Nouveau
}

# Clique la croix, et attend la fin du programme. Une question serait une faute : tout est gardé.
function Close-Kyftopo {
    $x, $y = [KyfTopo.Gestes.Poste]::Croix($fenetre)
    Invoke-Clic $x $y
    if ($application.WaitForExit(15000)) { return }
    throw 'attendu : kyfTopo fermé sans question, en 15 s'
}

# Une copie de reprise a cet équipement.
function Wait-Reprise($Dossier, [string]$Equipement) {
    $reprise = Join-Path $Dossier.Locales 'kyfTopo/reprise'
    $null = Wait-Disque "une copie de reprise avec « $Equipement »" {
        foreach ($copie in Get-ChildItem $reprise -Recurse -File) {
            # Le verrou et les fichiers en cours d'écriture ne se lisent pas.
            try { $relue = Read-Schema $copie.FullName } catch { continue }
            if ($relue.Entrees -ccontains 'recovery.json' -and $relue.Equipements -ccontains $Equipement) { $copie.FullName; break }
        }
    }
}

# Le milieu du bouton « Réduire » : celui que dit la barre de titre, sinon celui que Windows confirme.
function Get-Reduire {
    $bouton = (Read-Vue) | Where-Object { $_.Genre -ceq 'Button' -and $_.Nom -cin 'Minimize', 'Réduire' -and $_.L -gt 0 } | Sort-Object Y | Select-Object -First 1
    if ($bouton) { return Get-Milieu $bouton }
    Write-Host '    sonde, bouton « Réduire » : absent de l''arbre ; sa place est calculée'
    [KyfTopo.Gestes.Poste]::Reduction($fenetre)
}

# Ce qui décide si un second lancement confie son fichier au premier : les jetons, les droits, et le dossier où il laisse son message.
function Write-Lancements($Dossier, $Second) {
    $commun = Join-Path $Dossier.Locales 'kyfTopo'
    Write-Sonde 'jeton du premier' { [KyfTopo.Gestes.Poste]::Jeton($application.Id) }
    Write-Sonde 'jeton du second' { if ($Second.HasExited) { 'arrêté' } else { [KyfTopo.Gestes.Poste]::Jeton($Second.Id) } }
    Write-Sonde 'droits' {
        "local $(Format-Droits $Dossier.Locales)"
        "kyfTopo $(Format-Droits $commun)"
        Get-ChildItem $commun -Directory -Filter 'fenetre*' | ForEach-Object { "$($_.Name) $(Format-Droits $_.FullName)" }
    }
    Write-Sonde 'dossier des lancements' {
        $places = @(Get-ChildItem $commun -Directory -Filter 'fenetre*')
        if (-not $places) { "aucun « fenetre-* » ; dans kyfTopo : $(@(Get-ChildItem $commun | ForEach-Object Name) -join ', ')" }
        foreach ($une in $places) { "$($une.Name) : $(@(Get-ChildItem $une -Force | ForEach-Object { "$($_.Name) ($($_.Length))" }) -join ', ')" }
    }
}

# Une étape et son dossier neuf. Réussie ou non, elle finit par dire où en sont la fenêtre et le disque.
function Invoke-EtapeFichiers([string]$Titre, [scriptblock]$Suite) {
    Invoke-Etape $Titre -Seule {
        $dossier = New-Dossier
        try { & $Suite }
        finally {
            if ($application -and -not $application.HasExited) {
                Write-Sonde 'fenêtres de kyfTopo' { [KyfTopo.Gestes.Poste]::Fenetres($application.Id) }
                Write-Sonde 'onglets' { (Read-Vue) | Where-Object Genre -CEQ 'TabItem' | ForEach-Object Nom }
            }
            Write-Sonde 'dossier' { Format-Dossier $dossier.Chemin }
        }
    }
}

function Invoke-EtapesFichiers {
    Invoke-EtapeFichiers 'Ctrl+S d''un schéma neuf : la boîte de Windows, le fichier, l''onglet' {
        $fichier = Join-Path $dossier.Chemin 'neuf.kyftopo'
        Start-Fichiers $dossier
        Add-Imprimante 'Imprimante A'
        Send-Raccourci 's'
        $propose = Send-Chemin $fichier
        $ecrit = Wait-Schema $fichier 'Imprimante A'
        Wait-Onglet 'neuf' 'enregistré'
        # Une fois le fichier connu, Ctrl+S n'ouvre plus de boîte.
        Rename-Seul 'Imprimante A' 'Imprimante B'
        Send-Raccourci 's'
        $null = Wait-Schema $fichier 'Imprimante B'
        Wait-Onglet 'neuf' 'enregistré'
        if ([KyfTopo.Gestes.Poste]::Boite($application.Id) -ne [IntPtr]::Zero) { throw 'attendu : aucune boîte au second Ctrl+S' }
        "nom proposé « $propose » ; $($ecrit.Taille) octets, début $($ecrit.Debut)"
    }

    Invoke-EtapeFichiers 'Ctrl+O : un fichier s''ouvre dans son onglet, sans être réécrit' {
        $fichier = Join-Path $dossier.Chemin 'agence.kyftopo'
        Write-Schema $fichier 'SW-Agence'
        $avant = (Read-Schema $fichier).Empreinte
        Start-Fichiers $dossier
        Send-Raccourci 'o'
        $null = Send-Chemin $fichier
        Wait-Onglet 'agence' 'enregistré'
        Wait-Equipement 'SW-Agence'
        # Plus que le délai d'un enregistrement automatique.
        Start-Sleep -Seconds 3
        if ((Read-Schema $fichier).Empreinte -cne $avant) { throw 'attendu : le fichier inchangé après l''ouverture' }
    }

    Invoke-EtapeFichiers 'Changer, fermer aussitôt par la croix, rouvrir par le chemin en argument' {
        $fichier = Join-Path $dossier.Chemin 'agence.kyftopo'
        Write-Schema $fichier 'SW-Avant'
        Start-Fichiers $dossier $fichier
        Wait-Onglet 'agence' 'enregistré'
        Rename-Seul 'SW-Avant' 'SW-Apres'
        Close-Kyftopo
        $null = Wait-Schema $fichier 'SW-Apres'
        $apres = (Read-Schema $fichier).Empreinte
        Start-Fichiers $dossier $fichier
        Wait-Onglet 'agence' 'enregistré'
        Wait-Equipement 'SW-Apres'
        if (Find-Question (Wait-Calme) 'Reprendre votre travail ?') { throw 'attendu : rien à reprendre après une fermeture normale' }
        if ((Read-Schema $fichier).Empreinte -cne $apres) { throw 'attendu : le fichier inchangé après la réouverture' }
    }

    Invoke-EtapeFichiers 'Clic droit sur l''onglet, « Ouvrir son dossier » : l''explorateur de Windows' {
        $fichier = Join-Path $dossier.Chemin 'agence.kyftopo'
        Write-Schema $fichier 'SW-Agence'
        Start-Fichiers $dossier $fichier
        Wait-Onglet 'agence' 'enregistré'
        $x, $y = Get-Milieu (Read-Onglets (Wait-Calme) | Where-Object Nom -CEQ 'agence').Noeud
        Invoke-Clic $x $y -Droit
        $ligne = 'Ouvrir son dossier'
        $vue = Wait-Vue "la ligne « $ligne »" { param($v) Find-Noeud $v $ligne 'MenuItem' }
        Invoke-ClicNoeud (Find-Noeud $vue $ligne 'MenuItem')
        # Le nom du dossier est tiré au hasard : cette fenêtre ne peut être que la nôtre.
        $mot = Split-Path -Leaf $dossier.Chemin
        try {
            $explorateur = Wait-Disque "une fenêtre de l'explorateur sur « $mot »" {
                [KyfTopo.Gestes.Poste]::Explorateurs($mot) | Select-Object -First 1
            } 20000
            Start-Sleep -Seconds 1
            Write-Sonde 'fichiers montrés' {
                [KyfTopo.Gestes.Poste]::Arbre($explorateur) | Where-Object { $_.Genre -ceq 'ListItem' } |
                    ForEach-Object { "« $($_.Nom) »$(if ($_.Clavier) { ' avec le clavier' })" }
            }
        }
        finally {
            Write-Sonde 'devant' { [KyfTopo.Gestes.Poste]::Devant() }
            Write-Sonde 'explorateurs ouverts' { [KyfTopo.Gestes.Poste]::Explorateurs('') | ForEach-Object { [KyfTopo.Gestes.Poste]::Decrire($_) } }
            foreach ($ouvert in [KyfTopo.Gestes.Poste]::Explorateurs($mot)) { [KyfTopo.Gestes.Poste]::FermerExplorateur($ouvert, $mot) }
        }
        $null = Wait-Disque 'l''explorateur fermé' { [KyfTopo.Gestes.Poste]::Explorateurs($mot).Count -eq 0 } 5000
        Wait-Onglet 'agence' 'enregistré'
    }

    Invoke-EtapeFichiers 'Arrêt forcé d''un schéma sans fichier : il revient seul au lancement suivant' {
        Start-Fichiers $dossier
        Add-Imprimante 'Rescapee'
        Wait-Reprise $dossier 'Rescapee'
        Stop-Programme $application
        Start-Fichiers $dossier
        $vue = Wait-Vue '« Rescapee » seule sur le plan, l''onglet « sans fichier »' {
            param($v) (Find-Equipement $v 'Rescapee') -and (Read-Plan $v).Equipements -eq 1 -and @(Read-Onglets $v | ForEach-Object Etat) -ccontains 'sans fichier'
        } 15000
        if (Find-Question $vue 'Reprendre votre travail ?') { throw 'attendu : aucune question pour un travail sans fichier' }
        # Le message ne reste que cinq secondes : sur une machine lente, il a pu partir avant la première lecture.
        "message « n'avait pas de fichier » $(if (Test-Dit $vue 'n''avait pas de fichier. Le voici, comme vous l''aviez laissé.') { 'lu' } else { 'PAS LU' })"
    }

    Invoke-EtapeFichiers 'Un autre programme écrit le fichier, rien n''a changé ici : la nouvelle version arrive' {
        $fichier = Join-Path $dossier.Chemin 'partage.kyftopo'
        Write-Schema $fichier 'SW-Ici'
        Start-Fichiers $dossier $fichier
        Wait-Onglet 'partage' 'enregistré'
        Wait-Equipement 'SW-Ici'
        Write-Schema $fichier 'SW-Ailleurs'
        # Le fichier regardé est relu toutes les dix secondes. Le message reste cinq secondes.
        $null = Wait-Vue '« SW-Ailleurs » sur le plan, et le message de la nouvelle version' {
            param($v) (Find-Equipement $v 'SW-Ailleurs') -and (Test-Dit $v '« partage » a changé ailleurs. Voici la nouvelle version.')
        } 20000
        Wait-Onglet 'partage' 'enregistré'
    }

    Invoke-EtapeFichiers 'Changé ici et ailleurs : « Enregistrer la mienne à côté » garde les deux' {
        $fichier = Join-Path $dossier.Chemin 'partage.kyftopo'
        Write-Schema $fichier 'SW-Depart'
        Start-Fichiers $dossier $fichier
        Wait-Onglet 'partage' 'enregistré'
        # Le changement d'ici attend deux secondes avant d'être écrit : l'autre programme passe avant.
        Rename-Seul 'SW-Depart' 'SW-Mienne'
        Write-Schema $fichier 'SW-Autre'
        $autre = (Read-Schema $fichier).Empreinte
        $choix = 'Enregistrer la mienne à côté. Les deux fichiers restent'
        $null = Wait-Vue 'l''onglet « changé ailleurs », et la question' {
            param($v)
            (Read-Etat $v 'partage') -ceq 'changé ailleurs' -and (Find-Question $v 'Ce fichier a changé ailleurs') -and (Find-Noeud $v $choix 'Button')
        } 20000
        if ((Read-Schema $fichier).Empreinte -cne $autre) { throw 'attendu : le fichier de l''autre intact pendant la question' }
        Invoke-ClicNoeud (Find-Noeud (Wait-Calme) $choix 'Button')
        $null = Wait-Schema (Join-Path $dossier.Chemin 'partage (2).kyftopo') 'SW-Mienne'
        Wait-Onglet 'partage (2)' 'enregistré'
        if ((Read-Schema $fichier).Empreinte -cne $autre) { throw 'attendu : le fichier de l''autre intact, octet pour octet' }
    }

    Invoke-EtapeFichiers 'Arrêt forcé avec un fichier changé ailleurs, puis « Reprendre »' {
        $fichier = Join-Path $dossier.Chemin 'partage.kyftopo'
        Write-Schema $fichier 'SW-Depart'
        Start-Fichiers $dossier $fichier
        Wait-Onglet 'partage' 'enregistré'
        # Le conflit retient le travail hors du fichier : sa copie de reprise reste seule à l'avoir.
        Rename-Seul 'SW-Depart' 'SW-Mienne'
        Write-Schema $fichier 'SW-Autre'
        $autre = (Read-Schema $fichier).Empreinte
        Wait-Reprise $dossier 'SW-Mienne'
        $null = Wait-Vue 'l''onglet « changé ailleurs »' { param($v) (Read-Etat $v 'partage') -ceq 'changé ailleurs' } 20000
        Stop-Programme $application
        Start-Fichiers $dossier
        $titre = 'Reprendre votre travail ?'
        $null = Wait-Vue "la question « $titre »" { param($v) (Find-Question $v $titre) -and (Find-Noeud $v 'Reprendre' 'Button') } 15000
        Invoke-ClicNoeud (Find-Noeud (Wait-Calme) 'Reprendre' 'Button')
        $null = Wait-Vue 'la question partie, « SW-Mienne » sur le plan' {
            param($v) -not (Find-Question $v $titre) -and (Find-Equipement $v 'SW-Mienne')
        } 15000
        if ((Read-Schema $fichier).Empreinte -cne $autre) { throw 'attendu : le fichier de l''autre intact, octet pour octet' }
    }

    Invoke-EtapeFichiers 'Changé ailleurs pendant la frappe de « Baie 12 » : le nom est entier, puis la question vient' {
        $fichier = Join-Path $dossier.Chemin 'partage.kyftopo'
        Write-Schema $fichier 'SW-Depart'
        Start-Fichiers $dossier $fichier
        Wait-Onglet 'partage' 'enregistré'
        # Ce premier nom part vers le fichier deux secondes plus tard : le second est alors en train de s'écrire.
        Rename-Seul 'SW-Depart' 'SW-Mienne'
        Write-Schema $fichier 'SW-Autre'
        $autre = (Read-Schema $fichier).Empreinte
        $null = Wait-Vue '« SW-Mienne » sur le plan, le champ fermé' { param($v) (Find-Equipement $v 'SW-Mienne') -and -not (Test-Renomme $v) }
        Send-Touche 'F2'
        Wait-Champ
        Write-Texte 'Baie'
        Wait-Ecrit 'Baie'
        # Après dix secondes sans rien toucher, la question viendrait quand même : la suite se tape avant.
        $null = Wait-Vue 'l''onglet « changé ailleurs » pendant la frappe' { param($v) (Read-Etat $v 'partage') -ceq 'changé ailleurs' } 7000
        $question = 'Ce fichier a changé ailleurs'
        $vue = Read-Vue
        if ((Find-Question $vue $question) -or -not (Test-Renomme $vue)) { throw 'attendu : aucune question, le champ toujours ouvert, au milieu de la frappe' }
        Write-Texte ' 12'
        Wait-Ecrit 'Baie 12'
        if (Find-Question (Read-Vue) $question) { throw 'attendu : aucune question avant la fin de la frappe' }
        Send-Touche 'Entree'
        $depuis = [Diagnostics.Stopwatch]::StartNew()
        $null = Wait-Vue '« Baie 12 » sur le plan, puis la question' {
            param($v) (Find-Equipement $v 'Baie 12') -and (Find-Question $v $question)
        } 15000
        $delai = $depuis.Elapsed.TotalSeconds
        # Personne n'y a répondu : elle reste, et rien ne s'écrit.
        Start-Sleep -Seconds 2
        if (-not (Find-Question (Read-Vue) $question)) { throw 'attendu : la question toujours là, sans réponse' }
        if ((Read-Schema $fichier).Empreinte -cne $autre) { throw 'attendu : le fichier de l''autre intact, octet pour octet' }
        $schemas = @(Get-ChildItem $dossier.Chemin -Filter '*.kyftopo').Name -join ', '
        if ($schemas -cne 'partage.kyftopo') { throw "attendu : aucun autre fichier ; lu : $schemas" }
        'question {0:0.0} s après Entrée' -f $delai
    }

    Invoke-EtapeFichiers 'Onglet fermé en conflit : rouvrir le fichier propose le brouillon, tout de suite et au lancement suivant' {
        $fichier = Join-Path $dossier.Chemin 'partage.kyftopo'
        Write-Schema $fichier 'SW-Depart'
        Start-Fichiers $dossier $fichier
        Wait-Onglet 'partage' 'enregistré'
        Rename-Seul 'SW-Depart' 'SW-Mienne'
        Write-Schema $fichier 'SW-Autre'
        $autre = (Read-Schema $fichier).Empreinte
        $question = 'Ce fichier a changé ailleurs'
        $null = Wait-Vue "la question « $question »" { param($v) Find-Question $v $question } 20000
        # Échap : plus tard.
        Send-Touche 'Echap'
        $null = Wait-Vue 'la question partie, l''onglet toujours « changé ailleurs »' {
            param($v) -not (Find-Question $v $question) -and (Read-Etat $v 'partage') -ceq 'changé ailleurs'
        }
        Wait-Reprise $dossier 'SW-Mienne'
        Send-Raccourci 'w'
        $null = Wait-Vue 'l''onglet fermé, un schéma vide à sa place' {
            param($v) -not (Read-Etat $v 'partage') -and (Read-Plan $v).Equipements -eq 0
        } 8000
        Send-Raccourci 'o'
        $null = Send-Chemin $fichier
        $null = Wait-Vue 'la version du disque, le message qui parle du travail fermé, et « Rouvrir »' {
            param($v)
            (Find-Equipement $v 'SW-Autre') -and (Find-Noeud $v 'Rouvrir' 'Button') -and
                (Test-Dit $v '« partage » a aussi un travail que vous avez fermé, et qui n''est pas dans le fichier.')
        } 10000
        Close-Kyftopo
        Start-Fichiers $dossier $fichier
        $titre = 'Reprendre votre travail ?'
        $null = Wait-Vue "la question « $titre », avec « Voir les deux »" { param($v) (Find-Question $v $titre) -and (Find-Noeud $v 'Voir les deux' 'Button') } 15000
        Invoke-ClicNoeud (Find-Noeud (Wait-Calme) 'Voir les deux' 'Button')
        $vue = Wait-Vue 'la question partie, deux onglets' {
            param($v) -not (Find-Question $v $titre) -and @(Read-Onglets $v).Count -eq 2 -and (Read-Etat $v 'partage (reprise)')
        } 10000
        Invoke-ClicNoeud (Read-Onglets $vue | Where-Object Nom -CEQ 'partage (reprise)').Noeud
        Wait-Equipement 'SW-Mienne'
        Invoke-ClicNoeud (Read-Onglets (Wait-Calme) | Where-Object Nom -CEQ 'partage').Noeud
        Wait-Equipement 'SW-Autre'
        if ((Read-Schema $fichier).Empreinte -cne $autre) { throw 'attendu : le fichier de l''autre intact, octet pour octet' }
    }

    foreach ($cas in 'réduit', 'caché derrière une autre fenêtre') {
        Invoke-EtapeFichiers "Second lancement, kyfTopo $cas : une seule fenêtre, deux onglets" {
            $premier, $second = 'premier', 'second' | ForEach-Object { Join-Path $dossier.Chemin "$_.kyftopo" }
            Write-Schema $premier 'SW-Un'
            Write-Schema $second 'SW-Deux'
            Start-Fichiers $dossier $premier
            Wait-Onglet 'premier' 'enregistré'
            if ($cas -ceq 'réduit') {
                $x, $y = Get-Reduire
                Invoke-Clic $x $y
                $null = Wait-Disque 'kyfTopo réduit' { [KyfTopo.Gestes.Poste]::Reduite($fenetre) } 5000
            }
            else {
                Open-Voisine
                Send-Touche 'Tab' 'Alt'
                Wait-Devant $autre 'la voisine'
                # Toute la place libre de l'écran : kyfTopo ne se voit plus.
                $null = [KyfTopo.Gestes.Poste]::Placer($autre, 9999, 9999)
            }
            Write-Sonde 'devant, avant le second lancement' { [KyfTopo.Gestes.Poste]::Devant() }
            $lance = Start-Process -FilePath (Resolve-Path $Programme) -ArgumentList "`"$second`"" -Environment @{ LOCALAPPDATA = $dossier.Locales } -PassThru
            try {
                $estConfie = $lance.WaitForExit(15000)
                Write-Lancements $dossier $lance
                if (-not $estConfie) {
                    throw "attendu : le second lancement arrêté, son fichier confié ; ses fenêtres : $([KyfTopo.Gestes.Poste]::Fenetres($lance.Id) -join ', ')"
                }
            }
            finally { Stop-Programme $lance }
            $restes = @(Get-Process -Name ([IO.Path]::GetFileNameWithoutExtension($Programme)) -ErrorAction Ignore | ForEach-Object Id)
            if (($restes -join ', ') -cne "$($application.Id)") { throw "attendu : un seul kyfTopo, le premier, $($application.Id) ; lu : $($restes -join ', ')" }
            $null = Wait-Disque 'la fenêtre de kyfTopo à l''écran, plus réduite' { -not [KyfTopo.Gestes.Poste]::Reduite($fenetre) } 10000
            Wait-Onglet 'second' 'enregistré'
            Wait-Equipement 'SW-Deux'
            $noms = @(Read-Onglets (Read-Vue) | ForEach-Object Nom) -join ', '
            if ($noms -cne 'premier, second') { throw "attendu : les onglets premier, second ; lu : $noms" }
            # Windows peut refuser le premier plan : kyfTopo clignote alors dans la barre des tâches, et ce n'est pas une faute.
            foreach ($essai in 1..20) {
                if ([KyfTopo.Gestes.Poste]::EstDevant($fenetre)) { break }
                Start-Sleep -Milliseconds 100
            }
            if ([KyfTopo.Gestes.Poste]::EstDevant($fenetre)) { 'premier plan : kyfTopo' }
            else { "premier plan REFUSÉ par Windows (clignotement attendu, pas lu) ; devant : $([KyfTopo.Gestes.Poste]::Devant())" }
        }
    }
}
