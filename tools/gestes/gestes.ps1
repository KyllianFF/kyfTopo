#Requires -Version 7.4
# Fait les gestes de tous les jours avec une vraie souris et un vrai clavier, dans la vraie fenêtre.
#
# Il prend la souris et le clavier de la machine : il ne tourne que sur celle de GitHub (.github/workflows/gestes.yml),
# jamais sur un poste où quelqu'un travaille. Il lit le résultat comme un lecteur d'écran, et attend un état plutôt qu'une durée.
param([Parameter(Mandatory)][string]$Programme)

if ($env:GITHUB_ACTIONS -cne 'true' -or $env:KYFTOPO_GESTES -cne '1') {
    Write-Host 'gestes : refusé. Il prend la souris et le clavier ; seule la CI de GitHub pose KYFTOPO_GESTES=1.'
    exit 1
}

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
[Console]::OutputEncoding = [Text.UTF8Encoding]::new()
. "$PSScriptRoot/lecture.ps1"
# Tout ce que PowerShell sait référencer, puis UI Automation. Son WindowsBase à lui n'est qu'un renvoi : il faut le vrai.
$references = @((Get-ChildItem "$PSHOME/ref/*.dll" -Exclude 'WindowsBase.dll').FullName)
$references += 'UIAutomationClient', 'UIAutomationTypes', 'WindowsBase' | ForEach-Object { Join-Path $PSHOME "$_.dll" }
Add-Type -Path "$PSScriptRoot/Poste.cs" -ReferencedAssemblies $references

$siege = 'Réseau du siège'
$vide = 'Schéma vide'
$americain = @('00000409', '0x04090409')
$francais = @('0000040C', '0x040C040C')
# La place des touches sur un clavier de PC. 0x100 en plus : une touche étendue.
$touches = @{
    Echap = 0x01; Tab = 0x0F; Entree = 0x1C; Ctrl = 0x1D; Maj = 0x2A; F2 = 0x3C
    Haut = 0x148; Gauche = 0x14B; Droite = 0x14D; Bas = 0x150; Suppr = 0x153
}
$journal = [Collections.Generic.List[object]]::new()
$debut = [Diagnostics.Stopwatch]::StartNew()
$dernierClic = [Diagnostics.Stopwatch]::StartNew()
$application = $null
$fenetre = [IntPtr]::Zero

# --- Lire et attendre ---

function Read-Vue {
    for ($essai = 1; ; $essai++) {
        if ($application.HasExited) { throw "kyfTopo s'est arrêté, code $($application.ExitCode)." }
        # L'arbre peut changer pendant la lecture : on relit.
        try { return , [KyfTopo.Gestes.Poste]::Arbre($fenetre) }
        catch { if ($essai -ge 5) { throw } }
        Start-Sleep -Milliseconds 100
    }
}

# Attend que la vue remplisse la condition, et la rend. Sinon, dit ce qui était attendu ; l'étape dit ce qui est lu.
function Wait-Vue([string]$Attendu, [scriptblock]$Condition, [int]$Limite = 5000) {
    $attente = [Diagnostics.Stopwatch]::StartNew()
    do {
        $lue = Read-Vue
        $cause = ''
        # Pendant une image, le plan ou un équipement peut manquer : la question se repose à la lecture suivante.
        try { if (& $Condition $lue) { return , $lue } } catch { $cause = " ; $($_.Exception.Message)" }
        Start-Sleep -Milliseconds 40
    } while ($attente.ElapsedMilliseconds -lt $Limite)
    throw "attendu : $Attendu$cause"
}

# Attend que plus rien ne bouge : deux lectures égales de suite.
function Wait-Calme {
    $attente = [Diagnostics.Stopwatch]::StartNew()
    $avant = ''
    do {
        $lue = Read-Vue
        $empreinte = Get-Empreinte $lue
        if ($empreinte -ceq $avant) { return , $lue }
        $avant = $empreinte
        Start-Sleep -Milliseconds 150
    } while ($attente.ElapsedMilliseconds -lt 5000)
    throw 'attendu : une fenêtre qui ne bouge plus'
}

# --- La souris et le clavier ---

function Invoke-Appui {
    [KyfTopo.Gestes.Poste]::Bouton($true)
    Start-Sleep -Milliseconds 40
    [KyfTopo.Gestes.Poste]::Bouton($false)
}

function Invoke-Clic([int]$X, [int]$Y, [switch]$Double) {
    # Trop près du clic d'avant, ce serait un double ou un triple clic.
    $reste = 600 - $dernierClic.ElapsedMilliseconds
    if ($reste -gt 0) { Start-Sleep -Milliseconds $reste }
    [KyfTopo.Gestes.Poste]::Aller($X, $Y)
    Start-Sleep -Milliseconds 40
    Invoke-Appui
    if ($Double) {
        Start-Sleep -Milliseconds 60
        Invoke-Appui
    }
    $dernierClic.Restart()
}

function Invoke-ClicNoeud($Noeud) {
    if (-not $Noeud) { throw 'attendu : un élément à cliquer, absent de l''arbre' }
    $x, $y = Get-Milieu @($Noeud)[0]
    Invoke-Clic $x $y
}

function Invoke-ClicEquipement([string]$Nom, [switch]$Double) {
    $vue = Wait-Calme
    $noeud = Find-Equipement $vue $Nom
    if (-not $noeud) { throw "attendu : « $Nom » sur le plan" }
    $x, $y = Get-Milieu $noeud
    $dessus = Find-Dessus $vue $x $y $noeud.Nom
    if ($dessus) { throw "attendu : « $Nom » découvert, en $x, $y ; il est sous $($dessus.Genre) « $($dessus.Nom) »" }
    Invoke-Clic $x $y -Double:$Double
}

function Invoke-Glisser([int[]]$De, [int[]]$A) {
    [KyfTopo.Gestes.Poste]::Aller($De[0], $De[1])
    Start-Sleep -Milliseconds 40
    [KyfTopo.Gestes.Poste]::Bouton($true)
    foreach ($pas in 1..12) {
        Start-Sleep -Milliseconds 20
        $x = $De[0] + ($A[0] - $De[0]) * $pas / 12
        $y = $De[1] + ($A[1] - $De[1]) * $pas / 12
        [KyfTopo.Gestes.Poste]::Aller([int]$x, [int]$y)
    }
    Start-Sleep -Milliseconds 80
    [KyfTopo.Gestes.Poste]::Bouton($false)
    $dernierClic.Restart()
}

function Set-Touche([int]$Place, [bool]$Enfoncee) {
    [KyfTopo.Gestes.Poste]::Touche($Place -band 0xFF, ($Place -band 0x100) -ne 0, $Enfoncee)
    Start-Sleep -Milliseconds 15
}

# Une touche, par son nom ou par sa place, avec une autre tenue s'il le faut.
function Send-Touche($Touche, [string]$Avec) {
    $place = if ($Touche -is [string]) { $touches[$Touche] } else { $Touche }
    if ($Avec) { Set-Touche $touches[$Avec] $true }
    Set-Touche $place $true
    Set-Touche $place $false
    if ($Avec) { Set-Touche $touches[$Avec] $false }
}

# Le signe d'un raccourci : la touche qui le donne dans la disposition en cours.
function Send-Raccourci([char]$Signe) {
    $place, $null = [KyfTopo.Gestes.Poste]::Signe($fenetre, $Signe)
    Send-Touche $place 'Ctrl'
}

function Write-Texte([string]$Texte) {
    foreach ($signe in $Texte.ToCharArray()) {
        $place, $maj = [KyfTopo.Gestes.Poste]::Signe($fenetre, $signe)
        Send-Touche $place $(if ($maj) { 'Maj' } else { '' })
    }
}

function Set-Disposition([string[]]$Voulue) {
    [KyfTopo.Gestes.Poste]::Disposer($fenetre, $Voulue[0])
    $attente = [Diagnostics.Stopwatch]::StartNew()
    while (($lue = [KyfTopo.Gestes.Poste]::Disposition($fenetre)) -cne $Voulue[1]) {
        if ($attente.ElapsedMilliseconds -gt 3000) { throw "attendu : la disposition $($Voulue[1]) ; lue : $lue" }
        Start-Sleep -Milliseconds 50
    }
}

# --- Les gestes qui reviennent ---

function Clear-Choix {
    $vue = Read-Vue
    if ((Read-Choix $vue) -cne 'Aucun équipement choisi') { Send-Touche 'Echap' }
    $null = Wait-Vue 'Aucun équipement choisi, après Échap' { param($v) (Read-Choix $v) -ceq 'Aucun équipement choisi' }
}

function Select-Equipement([string]$Nom) {
    Clear-Choix
    Invoke-ClicEquipement $Nom
    $null = Wait-Vue "Équipement choisi : $Nom, après un clic" { param($v) (Read-Choix $v) -ceq "Équipement choisi : $Nom" }
}

function Open-Schema([string]$Nom) {
    $vue = Read-Vue
    if ((Read-Plan $vue).Titre -ceq $Nom) { return }
    Invoke-ClicNoeud ($vue | Where-Object { $_.Genre -ceq 'Button' -and $_.Nom.StartsWith('Schéma ouvert : ') })
    $vue = Wait-Vue "la liste des schémas, avec « $Nom »" { param($v) Find-Noeud $v $Nom 'RadioButton' }
    Invoke-ClicNoeud (Find-Noeud $vue $Nom 'RadioButton')
    $null = Wait-Vue "le schéma « $Nom »" { param($v) $plan = Read-Plan $v; $plan -and $plan.Titre -ceq $Nom }
    $null = Wait-Calme
}

# Attend le champ du nom, puis ce qui y est écrit.
function Wait-Champ {
    $null = Wait-Vue 'le champ du nom ouvert sur le plan, avec le clavier' { param($v) Test-Renomme $v }
}
function Wait-Ecrit([string]$Texte) {
    $null = Wait-Vue "« $Texte » dans le champ" { param($v) $champ = Read-Clavier $v; $champ -and $champ.Valeur -ceq $Texte }
}

# Un point du plan où il n'y a rien, juste hors des équipements.
function Get-Vide($Noeuds) {
    $gauche, $haut, $droite, $bas = Get-Tour @(Find-Equipements $Noeuds) 12
    foreach ($point in @($gauche, $haut), @($droite, $haut), @($gauche, $bas), @($droite, $bas)) {
        if (-not (Find-Dessus $Noeuds $point[0] $point[1])) { return $point }
    }
    throw 'attendu : un coin de plan libre autour des équipements'
}

# --- Les étapes ---

function Invoke-Etape([string]$Nom, [scriptblock]$Geste) {
    $rang = $journal.Count + 1
    if ($debut.Elapsed.TotalMinutes -gt 6) {
        $journal.Add([pscustomobject]@{ Nom = $Nom; Reussie = $false })
        Write-Host "[$rang] NON FAITE : $Nom (plus de six minutes)"
        return
    }
    $chrono = [Diagnostics.Stopwatch]::StartNew()
    try {
        $detail = & $Geste
        $journal.Add([pscustomobject]@{ Nom = $Nom; Reussie = $true })
        Write-Host ('[{0}] réussie  : {1} ({2:0.0} s){3}' -f $rang, $Nom, $chrono.Elapsed.TotalSeconds, $(if ($detail) { " : $detail" }))
    }
    catch {
        $journal.Add([pscustomobject]@{ Nom = $Nom; Reussie = $false })
        Write-Host ('[{0}] ÉCHOUÉE  : {1} ({2:0.0} s)' -f $rang, $Nom, $chrono.Elapsed.TotalSeconds)
        Write-Host "    $($_.Exception.GetBaseException().Message)"
        Write-Host "    lignes : $([regex]::Matches($_.ScriptStackTrace, 'line (\d+)').ForEach({ $_.Groups[1].Value }) -join ' < ')"
        Write-Host "    devant : $([KyfTopo.Gestes.Poste]::Devant())"
        try {
            Write-Host "    lu : $(Format-Vue (Read-Vue))"
            Restore-Etat
        }
        catch { Write-Host "    remise en état impossible : $($_.Exception.GetBaseException().Message)" }
    }
}

# Après un échec : tout relâcher, tout fermer, tout annuler, pour que l'étape suivante parte d'un état connu.
function Restore-Etat {
    [KyfTopo.Gestes.Poste]::ToutLacher()
    [KyfTopo.Gestes.Poste]::MettreDevant($fenetre)
    foreach ($tour in 1..4) {
        Send-Touche 'Echap'
        Start-Sleep -Milliseconds 150
    }
    Set-Disposition $americain
    foreach ($tour in 1..20) {
        $annuler = Find-Noeud (Read-Vue) 'Annuler' 'Button' | Sort-Object Y | Select-Object -First 1
        if (-not $annuler -or -not $annuler.Actif) { break }
        Send-Raccourci 'z'
        Start-Sleep -Milliseconds 150
    }
}

try {
    Write-Host "DPI : $([KyfTopo.Gestes.Poste]::DeclarerDpi()) ; écran : $([KyfTopo.Gestes.Poste]::Ecran() -join ', ')"
    $application = Start-Process -FilePath (Resolve-Path $Programme) -PassThru
    [KyfTopo.Gestes.Poste]::Viser($application.Id)

    Invoke-Etape 'La fenêtre s''ouvre et se laisse lire' {
        $attente = [Diagnostics.Stopwatch]::StartNew()
        while ($fenetre -eq [IntPtr]::Zero) {
            if ($application.HasExited) { throw "kyfTopo s'est arrêté, code $($application.ExitCode)." }
            if ($attente.Elapsed.TotalSeconds -gt 30) { throw 'attendu : une fenêtre « kyfTopo » en 30 s' }
            Start-Sleep -Milliseconds 100
            $script:fenetre = [KyfTopo.Gestes.Poste]::Fenetre('kyfTopo')
        }
        $place = [KyfTopo.Gestes.Poste]::Placer($fenetre, 1024, 768)
        [KyfTopo.Gestes.Poste]::MettreDevant($fenetre)
        if (-not [KyfTopo.Gestes.Poste]::EstDevant($fenetre)) { throw 'attendu : kyfTopo devant' }
        $vue = Wait-Vue 'le bouton « Tout voir » dans l''arbre' { param($v) Find-Noeud $v 'Tout voir' 'Button' } 20000
        Set-Disposition $americain
        # La fenêtre vient de changer de taille : tout le plan doit tenir à l'écran.
        Invoke-ClicNoeud (Find-Noeud $vue 'Tout voir' 'Button')
        $null = Wait-Vue 'les 13 équipements du siège' {
            param($v)
            $plan = Read-Plan $v
            $plan -and $plan.Titre -ceq $siege -and @(Find-Equipements $v).Count -eq 13
        }
        "fenêtre $($place -join ', ') ; $([KyfTopo.Gestes.Poste]::Dpi($fenetre)) points par pouce ; $((Wait-Calme).Count) nœuds"
    }
    if (-not $journal[0].Reussie) { throw 'Sans fenêtre lisible, rien d''autre ne peut être essayé.' }

    Invoke-Etape 'ElementFromPoint trouve cinq boutons en leur milieu' {
        $vue = Wait-Calme
        $fautes = foreach ($nom in "Schéma ouvert : $siege", 'Autres commandes', 'Ajouter', 'Connecter', 'Tout voir') {
            $bouton = Find-Noeud $vue $nom 'Button' | Select-Object -First 1
            if (-not $bouton) { "« $nom » absent de l'arbre"; continue }
            $x, $y = Get-Milieu $bouton
            $ici = [KyfTopo.Gestes.Poste]::AuPoint($x, $y)
            $loin = [math]::Abs($ici.X - $bouton.X) + [math]::Abs($ici.Y - $bouton.Y)
            if ($ici.Nom -cne $nom -or $ici.Genre -cne 'Button' -or $loin -gt 2) {
                "en $x, $y : attendu « $nom », lu $($ici.Genre) « $($ici.Nom) » en $($ici.X), $($ici.Y), $($ici.L) sur $($ici.H)"
            }
        }
        if ($fautes) { throw ($fautes -join ' ; ') }
    }

    Invoke-Etape 'Clic, Ctrl+clic, Échap' {
        Select-Equipement 'SW-Core'
        # La petite barre de l'équipement choisi peut en cacher un autre.
        $vue = Wait-Calme
        $second = 'Internet', 'SRV-Web', 'PC-201', 'PC-101' | Where-Object {
            $noeud = Find-Equipement $vue $_
            $x, $y = Get-Milieu $noeud
            -not (Find-Dessus $vue $x $y $noeud.Nom)
        } | Select-Object -First 1
        if (-not $second) { throw 'attendu : un second équipement que rien ne cache' }
        Set-Touche $touches.Ctrl $true
        Invoke-ClicEquipement $second
        Set-Touche $touches.Ctrl $false
        $null = Wait-Vue '2 éléments choisis, après Ctrl+clic' { param($v) (Read-Choix $v) -ceq '2 éléments choisis' }
        Clear-Choix
    }

    Invoke-Etape 'Un cadre choisit les 13 équipements' {
        Clear-Choix
        $vue = Wait-Calme
        $gauche, $haut, $droite, $bas = Get-Tour @(Find-Equipements $vue) 12
        $dessus = Find-Dessus $vue $gauche $haut
        if ($dessus) { throw "attendu : le plan nu en $gauche, $haut ; il est sous $($dessus.Genre) « $($dessus.Nom) »" }
        Invoke-Glisser @($gauche, $haut) @($droite, $bas)
        $null = Wait-Vue '13 équipements dits « choisi »' {
            param($v) @(Find-Equipements $v | Where-Object { Test-Choisi $_ }).Count -eq 13
        }
        $dit = Read-Choix (Read-Vue)
        Clear-Choix
        $dit
    }

    Invoke-Etape 'Flèche droite, Ctrl+Z, Ctrl+Y' {
        Select-Equipement 'PC-101'
        $avant = Get-Ecart (Wait-Calme) 'PC-101' 'SW-Core'
        Send-Touche 'Droite'
        $null = Wait-Vue 'PC-101 plus à droite, à la même hauteur' {
            param($v) $e = Get-Ecart $v 'PC-101' 'SW-Core'; $e.X - $avant.X -gt 4 -and [math]::Abs($e.Y - $avant.Y) -lt 2
        }
        $apres = Get-Ecart (Wait-Calme) 'PC-101' 'SW-Core'
        Send-Raccourci 'z'
        $null = Wait-Vue 'PC-101 revenu, après Ctrl+Z' { param($v) [math]::Abs((Get-Ecart $v 'PC-101' 'SW-Core').X - $avant.X) -lt 1 }
        Send-Raccourci 'y'
        $null = Wait-Vue 'PC-101 reparti, après Ctrl+Y' { param($v) [math]::Abs((Get-Ecart $v 'PC-101' 'SW-Core').X - $apres.X) -lt 1 }
        Send-Raccourci 'z'
        $null = Wait-Vue 'PC-101 revenu' { param($v) [math]::Abs((Get-Ecart $v 'PC-101' 'SW-Core').X - $avant.X) -lt 1 }
        "déplacé de $([math]::Round($apres.X - $avant.X, 1)) pixels"
    }

    Invoke-Etape 'Glisser un équipement, puis Ctrl+Z' {
        Clear-Choix
        $vue = Wait-Calme
        $avant = Get-Ecart $vue 'SW-Etage1' 'SW-Core'
        $x, $y = Get-Milieu (Find-Equipement $vue 'SW-Etage1')
        Invoke-Glisser @($x, $y) @(($x + 70), $y)
        # L'aimant et la grille peuvent changer la fin du trajet.
        $null = Wait-Vue 'SW-Etage1 à environ 70 pixels à droite' {
            param($v) [math]::Abs((Get-Ecart $v 'SW-Etage1' 'SW-Core').X - $avant.X - 70) -lt 25
        }
        $apres = Get-Ecart (Wait-Calme) 'SW-Etage1' 'SW-Core'
        Send-Raccourci 'z'
        $null = Wait-Vue 'SW-Etage1 revenu, après Ctrl+Z' { param($v) [math]::Abs((Get-Ecart $v 'SW-Etage1' 'SW-Core').X - $avant.X) -lt 1 }
        "déplacé de $([math]::Round($apres.X - $avant.X, 1)), $([math]::Round($apres.Y - $avant.Y, 1))"
    }

    Invoke-Etape 'Suppr, puis Ctrl+Z' {
        Select-Equipement 'Tel-201'
        Send-Touche 'Suppr'
        $null = Wait-Vue '12 équipements et « Tel-201 retiré »' {
            param($v) (Read-Plan $v).Equipements -eq 12 -and (Read-Message $v).Contains('Tel-201 retiré')
        }
        Send-Raccourci 'z'
        $null = Wait-Vue 'Tel-201 revenu, 13 équipements' { param($v) (Read-Plan $v).Equipements -eq 13 -and (Find-Equipement $v 'Tel-201') }
    }

    Invoke-Etape 'Double clic pour renommer, trois fois de suite' {
        Clear-Choix
        $noms = [ordered]@{ 'PC-101' = 'Poste A'; 'PC-201' = 'Poste B'; 'Tel-201' = 'Poste C' }
        foreach ($ancien in $noms.Keys) {
            $nouveau = $noms[$ancien]
            Invoke-ClicEquipement $ancien -Double
            Wait-Champ
            Write-Texte $nouveau
            Wait-Ecrit $nouveau
            Send-Touche 'Entree'
            $null = Wait-Vue "« $nouveau » sur le plan, et le message" {
                param($v) (Find-Equipement $v $nouveau) -and -not (Test-Renomme $v) -and (Read-Message $v).Contains("Renommé : $nouveau.")
            }
        }
        foreach ($ancien in 'Tel-201', 'PC-201', 'PC-101') {
            Send-Raccourci 'z'
            $null = Wait-Vue "$ancien revenu, après Ctrl+Z" { param($v) Find-Equipement $v $ancien }
        }
    }

    # Preuve : Windows rend la disposition, et la même touche, à la même place, n'écrit plus la même lettre.
    Invoke-Etape 'Clavier français : la touche à droite de Tab écrit « q », puis « a »' {
        Select-Equipement 'PC-101'
        foreach ($essai in @{ Clavier = $americain; Lettre = 'q' }, @{ Clavier = $francais; Lettre = 'a' }) {
            Set-Disposition $essai.Clavier
            Send-Touche 'F2'
            Wait-Champ
            Send-Touche 0x10
            Wait-Ecrit $essai.Lettre
            Send-Touche 'Echap'
            $null = Wait-Vue 'le champ fermé, après Échap' { param($v) -not (Test-Renomme $v) -and (Find-Equipement $v 'PC-101') }
        }
        [KyfTopo.Gestes.Poste]::Disposition($fenetre)
    }

    Invoke-Etape 'Clavier français : é, ê, ë, puis Ctrl+W et Ctrl+Z' {
        Set-Disposition $francais
        Select-Equipement 'PC-101'
        Send-Touche 'F2'
        Wait-Champ
        # La touche 2, puis l'accent circonflexe et le tréma, qui attendent leur lettre.
        Send-Touche 0x03
        Send-Touche 0x1A
        Send-Touche 0x12
        Send-Touche 0x1A 'Maj'
        Send-Touche 0x12
        Wait-Ecrit 'éêë'
        Send-Touche 'Entree'
        $null = Wait-Vue '« éêë » sur le plan' { param($v) (Find-Equipement $v 'éêë') -and -not (Test-Renomme $v) }
        # Le W français est à la place du Z américain : Ctrl et cette touche n'annulent pas.
        Send-Touche 0x2C 'Ctrl'
        Start-Sleep -Milliseconds 500
        if (-not (Find-Equipement (Read-Vue) 'éêë')) { throw 'attendu : rien, après Ctrl+W ; lu : le nom est annulé' }
        Send-Touche 0x11 'Ctrl'
        $null = Wait-Vue 'PC-101 revenu, après Ctrl+Z' { param($v) Find-Equipement $v 'PC-101' }
    }

    Invoke-Etape 'Clavier français : « / » ouvre la ligne, Maj et la touche 1 y écrivent un chiffre' {
        Set-Disposition $francais
        Clear-Choix
        $x, $y = Get-Vide (Wait-Calme)
        [KyfTopo.Gestes.Poste]::Aller($x, $y)
        Send-Touche 0x34 'Maj'
        # Le clavier est annoncé sur la ligne retenue de la liste, pas sur le champ : on lit ce que le champ contient.
        $null = Wait-Vue 'la ligne « Insérer un équipement », vide' {
            param($v) $champ = Find-Noeud $v 'Insérer un équipement' 'Edit'; $champ -and $champ.Valeur -ceq ''
        }
        Send-Touche 0x02 'Maj'
        $null = Wait-Vue '« 1 » dans la ligne' { param($v) (Find-Noeud $v 'Insérer un équipement' 'Edit').Valeur -ceq '1' }
        Send-Touche 'Echap'
        $null = Wait-Vue 'la ligne fermée, après Échap' { param($v) -not (Find-Noeud $v 'Insérer un équipement' 'Edit') }
        Set-Disposition $americain
    }

    Invoke-Etape 'A, chercher, clic d''une tuile, clic du plan' {
        Open-Schema $vide
        $avant = (Read-Plan (Read-Vue)).Equipements
        Write-Texte 'a'
        $null = Wait-Vue 'le catalogue ouvert, le clavier dans sa recherche' {
            param($v)
            $c = Read-Clavier $v
            (Find-Noeud $v 'Famille : Tous' 'Button') -and $c -and $c.Genre -ceq 'Edit' -and $c.Valeur -ceq ''
        }
        Write-Texte 'imp'
        Wait-Ecrit 'imp'
        $tuile = 'Ajouter : Imprimante ou multifonction'
        $null = Wait-Vue "la tuile « $tuile »" { param($v) Find-Noeud $v $tuile 'Button' }
        Invoke-ClicNoeud (Find-Noeud (Wait-Calme) $tuile 'Button')
        $vue = Wait-Vue 'la consigne « cliquez sur le plan »' { param($v) (Read-Message $v).Contains('cliquez sur le plan') }
        $plan = (Read-Plan $vue).Noeud
        $x, $y = [int]($plan.X + $plan.L / 2), [int]($plan.Y + $plan.H * 0.6)
        Invoke-Clic $x $y
        $null = Wait-Vue "$($avant + 1) équipement, IMP 1 choisi" {
            param($v) (Read-Plan $v).Equipements -eq $avant + 1 -and (Read-Choix $v) -ceq 'Équipement choisi : IMP 1'
        }
        $pose = Get-Milieu (Find-Equipement (Wait-Calme) 'IMP 1')
        if ([math]::Abs($pose[0] - $x) -gt 25 -or [math]::Abs($pose[1] - $y) -gt 25) {
            throw "attendu : IMP 1 sous le clic, en $x, $y ; lu : en $($pose -join ', ')"
        }
    }

    Invoke-Etape 'Fermer par la croix pendant un renommage, puis « Rester »' {
        Open-Schema $siege
        Clear-Choix
        Invoke-ClicEquipement 'PC-201' -Double
        Wait-Champ
        Write-Texte 'Poste 9'
        Wait-Ecrit 'Poste 9'
        $x, $y = [KyfTopo.Gestes.Poste]::Croix($fenetre)
        Invoke-Clic $x $y
        $null = Wait-Vue 'la question, avec « Rester » et « Fermer sans garder »' {
            param($v) (Find-Noeud $v 'Rester' 'Button') -and (Find-Noeud $v 'Fermer sans garder' 'Button')
        }
        Invoke-ClicNoeud (Find-Noeud (Wait-Calme) 'Rester' 'Button')
        $null = Wait-Vue 'la question partie, et le nom gardé' {
            param($v) -not (Find-Noeud $v 'Rester' 'Button') -and (Find-Equipement $v 'Poste 9')
        }
    }
}
finally {
    [KyfTopo.Gestes.Poste]::ToutLacher()
    if ($application -and -not $application.HasExited) { $application.Kill() }
}

$echecs = @($journal | Where-Object { -not $_.Reussie })
Write-Host ''
Write-Host "$($journal.Count - $echecs.Count) étape(s) réussie(s) sur $($journal.Count), en $([int]$debut.Elapsed.TotalSeconds) s."
foreach ($echec in $echecs) { Write-Host "  à revoir : $($echec.Nom)" }
exit [int]($echecs.Count -gt 0)
