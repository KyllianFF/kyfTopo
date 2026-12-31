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
. "$PSScriptRoot/fichiers.ps1"
# Tout ce que PowerShell sait référencer, puis UI Automation. Son WindowsBase à lui n'est qu'un renvoi : il faut le vrai.
$references = @((Get-ChildItem "$PSHOME/ref/*.dll" -Exclude 'WindowsBase.dll').FullName)
$references += 'UIAutomationClient', 'UIAutomationTypes', 'WindowsBase' | ForEach-Object { Join-Path $PSHOME "$_.dll" }
Add-Type -Path "$PSScriptRoot/Poste.cs" -ReferencedAssemblies $references

$siege = 'Réseau du siège'
$vide = 'Nouveau schéma'
$americain = @('00000409', '0x04090409')
$francais = @('0000040C', '0x040C040C')
# La place des touches sur un clavier de PC. 0x100 en plus : une touche étendue.
$touches = @{
    Echap = 0x01; Tab = 0x0F; Entree = 0x1C; Ctrl = 0x1D; Maj = 0x2A; F2 = 0x3C
    Alt = 0x38; F10 = 0x44; Menu = 0x15D
    Haut = 0x148; Gauche = 0x14B; Droite = 0x14D; Bas = 0x150; Suppr = 0x153
    Debut = 0x147; Fin = 0x14F; Win = 0x15B
}
$journal = [Collections.Generic.List[object]]::new()
$debut = [Diagnostics.Stopwatch]::StartNew()
$dernierClic = [Diagnostics.Stopwatch]::StartNew()
$application = $null
$voisine = $null
$pileDite = $false
$fenetre = $autre = [IntPtr]::Zero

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
        $cause = $null
        # Pendant une image, le plan ou un équipement peut manquer : la question se repose à la lecture suivante.
        try {
            $lue = Read-Vue
            if (& $Condition $lue) { return , $lue }
        }
        catch {
            if ($application.HasExited) { throw }
            $cause = $_.Exception.GetBaseException()
        }
        Start-Sleep -Milliseconds 40
    } while ($attente.ElapsedMilliseconds -lt $Limite)
    throw [Exception]::new("attendu : $Attendu", $cause)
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

function Invoke-Appui([switch]$Droit) {
    [KyfTopo.Gestes.Poste]::Bouton($true, $Droit)
    Start-Sleep -Milliseconds 40
    [KyfTopo.Gestes.Poste]::Bouton($false, $Droit)
}

function Invoke-Clic([int]$X, [int]$Y, [switch]$Double, [switch]$Droit) {
    # Trop près du clic d'avant, ce serait un double ou un triple clic.
    $reste = 600 - $dernierClic.ElapsedMilliseconds
    if ($reste -gt 0) { Start-Sleep -Milliseconds $reste }
    [KyfTopo.Gestes.Poste]::Aller($X, $Y)
    Start-Sleep -Milliseconds 40
    Invoke-Appui -Droit:$Droit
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

function Invoke-ClicEquipement([string]$Nom, [switch]$Double, [switch]$Droit) {
    $vue = Wait-Calme
    $noeud = Find-Equipement $vue $Nom
    if (-not $noeud) { throw "attendu : « $Nom » sur le plan" }
    $x, $y = Get-Milieu $noeud
    $dessus = Find-Dessus $vue $x $y $noeud.Nom
    if ($dessus) { throw "attendu : « $Nom » découvert, en $x, $y ; il est sous $($dessus.Genre) « $($dessus.Nom) »" }
    Invoke-Clic $x $y -Double:$Double -Droit:$Droit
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

# Le signe d'un raccourci, avec Ctrl ou seul : la touche qui le donne dans la disposition en cours.
function Send-Raccourci([char]$Signe, [switch]$Seul) {
    $place, $null = [KyfTopo.Gestes.Poste]::Signe($fenetre, $Signe)
    Send-Touche $place $(if ($Seul) { '' } else { 'Ctrl' })
}

function Write-Texte([string]$Texte, [IntPtr]$Ou = $fenetre) {
    foreach ($signe in $Texte.ToCharArray()) {
        $place, $maj = [KyfTopo.Gestes.Poste]::Signe($Ou, $signe)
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

# Montre ce schéma : celui qui se voit déjà, puis un autre onglet, sinon un nouveau. Un onglet sans fichier ne porte pas le nom de
# son schéma : c'est le plan qui le dit.
function Open-Schema([string]$Nom) {
    $vue = Read-Vue
    if ((Read-Plan $vue).Titre -ceq $Nom) { return }
    foreach ($onglet in @(Read-Onglets $vue)) {
        Invoke-ClicNoeud (Read-Onglets (Read-Vue) | Where-Object Rang -EQ $onglet.Rang).Noeud
        if ((Read-Plan (Wait-Calme)).Titre -ceq $Nom) { return }
    }
    if ($Nom -ceq $siege) {
        Invoke-ClicNoeud (Find-Noeud (Read-Vue) 'Modèles' 'Button')
        $vue = Wait-Vue 'la liste des modèles, avec « Siège »' { param($v) Find-Noeud $v 'Siège' 'MenuItem' }
        Invoke-ClicNoeud (Find-Noeud $vue 'Siège' 'MenuItem')
    }
    else { Send-Raccourci 'n' }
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

# Choisit un second équipement avec Ctrl : le premier que la petite barre ne cache pas. Rend son nom.
function Add-Second {
    $vue = Wait-Calme
    $second = 'PC-201', 'SW-Etage2', 'Internet', 'SRV-Web', 'PC-101' | Where-Object {
        $noeud = Find-Equipement $vue $_
        $x, $y = Get-Milieu $noeud
        -not (Find-Dessus $vue $x $y $noeud.Nom)
    } | Select-Object -First 1
    if (-not $second) { throw 'attendu : un second équipement que rien ne cache' }
    Set-Touche $touches.Ctrl $true
    Invoke-ClicEquipement $second
    Set-Touche $touches.Ctrl $false
    $null = Wait-Vue '2 éléments choisis, après Ctrl+clic' { param($v) (Read-Choix $v) -ceq '2 éléments choisis' }
    $second
}

# Ouvre le catalogue avec A, et y cherche.
function Open-Catalogue([string]$Cherche) {
    Send-Raccourci 'a' -Seul
    $null = Wait-Vue 'le catalogue ouvert, le clavier dans sa recherche' {
        param($v)
        $c = Read-Clavier $v
        (Find-Noeud $v 'Famille : Tous' 'Button') -and $c -and $c.Genre -ceq 'Edit' -and $c.Valeur -ceq ''
    }
    Write-Texte $Cherche
    Wait-Ecrit $Cherche
}

# Tab, jusqu'à ce que le clavier soit là où on veut.
function Move-Clavier([string]$Ou, [scriptblock]$Voulu) {
    $ici = Read-Clavier (Read-Vue)
    $passes = [Collections.Generic.List[string]]::new()
    foreach ($pas in 1..70) {
        if ($ici -and (& $Voulu $ici)) { return }
        Send-Touche 'Tab'
        $quitte = if ($ici) { $ici.Nom } else { '' }
        # Une lecture trop rapide verrait encore la place d'avant.
        foreach ($essai in 1..10) {
            Start-Sleep -Milliseconds 40
            $ici = Read-Clavier (Read-Vue)
            if ($ici -and $ici.Nom -cne $quitte) { break }
        }
        $passes.Add($(if ($ici) { $ici.Nom } else { 'personne' }))
    }
    throw "attendu : Tab mène à $Ou ; lu : $($passes -join ' > ')"
}

# Clique le port proposé d'un équipement, une fois son menu ouvert.
function Invoke-ClicPort([string]$Nom) {
    $null = Wait-Vue "les ports de $Nom, le clavier sur un port libre" { param($v) Test-Ports $v $Nom }
    Invoke-ClicNoeud (Read-Clavier (Wait-Calme))
}

function Wait-Branche([string]$Un, [string]$Autre) {
    $null = Wait-Vue "15 câbles, « Câble branché. », et le câble de $Un à $Autre choisi" {
        param($v)
        $choix = Read-Choix $v
        (Read-Plan $v).Cables -eq 15 -and (Read-Message $v).Contains('Câble branché.') -and
            $choix.StartsWith('Câble entre ') -and $choix.Contains($Un) -and $choix.Contains($Autre)
    }
}

# --- Alt+Tab ---

function Open-Voisine {
    $script:voisine = Start-Process -FilePath (Join-Path $PSHOME 'pwsh.exe') -PassThru -NoNewWindow `
        -ArgumentList '-NoProfile', '-Sta', '-File', "`"$PSScriptRoot/voisine.ps1`""
    [KyfTopo.Gestes.Poste]::AccepterVoisin($voisine.Id)
    $attente = [Diagnostics.Stopwatch]::StartNew()
    while (($script:autre = [KyfTopo.Gestes.Poste]::Fenetre($voisine.Id, 'Voisine')) -eq [IntPtr]::Zero) {
        if ($voisine.HasExited -or $attente.Elapsed.TotalSeconds -gt 20) { throw 'attendu : une seconde fenêtre à nous, en 20 s' }
        Start-Sleep -Milliseconds 100
    }
    Start-Sleep -Milliseconds 300
    [KyfTopo.Gestes.Poste]::MettreDevant($fenetre)
    Wait-Devant $fenetre 'kyfTopo'
}

function Wait-Devant([IntPtr]$Attendue, [string]$Nom) {
    $attente = [Diagnostics.Stopwatch]::StartNew()
    while (-not [KyfTopo.Gestes.Poste]::EstDevant($Attendue)) {
        if ($attente.Elapsed.TotalSeconds -gt 4) { throw "attendu : $Nom devant ; lu : $([KyfTopo.Gestes.Poste]::Devant())" }
        Start-Sleep -Milliseconds 50
    }
    # Le clavier suit la fenêtre un instant après elle.
    Start-Sleep -Milliseconds 200
}

# Alt+Tab vers la voisine, une lettre tapée là-bas, puis Alt+Tab pour revenir.
function Switch-Fenetre {
    Send-Touche 'Tab' 'Alt'
    Wait-Devant $autre 'la voisine'
    Send-Touche 0x2D
    $attente = [Diagnostics.Stopwatch]::StartNew()
    while (($titre = [KyfTopo.Gestes.Poste]::Titre($autre)) -cne 'Voisine : x') {
        if ($attente.Elapsed.TotalSeconds -gt 3) { throw "attendu : « Voisine : x » ; lu : « $titre »" }
        Start-Sleep -Milliseconds 50
    }
    Send-Touche 'Tab' 'Alt'
    Wait-Devant $fenetre 'kyfTopo'
}

# --- Les étapes ---

# Avec des fichiers à ouvrir, s'il y en a. Sans dossier de données locales donné, il en a un neuf : aucun brouillon d'avant ne revient.
function Start-Kyftopo([string[]]$Fichiers, [string]$Donnees = (New-Dossier).Locales) {
    $lancement = @{ FilePath = Resolve-Path $Programme; Environment = @{ LOCALAPPDATA = $Donnees } }
    if ($Fichiers) { $lancement.ArgumentList = $Fichiers | ForEach-Object { "`"$_`"" } }
    $script:fenetre = [IntPtr]::Zero
    $script:application = Start-Process @lancement -PassThru
    [KyfTopo.Gestes.Poste]::Viser($application.Id)
    $attente = [Diagnostics.Stopwatch]::StartNew()
    while ($fenetre -eq [IntPtr]::Zero) {
        if ($application.HasExited) { throw "kyfTopo s'est arrêté, code $($application.ExitCode)." }
        if ($attente.Elapsed.TotalSeconds -gt 30) { throw 'attendu : une fenêtre « kyfTopo » en 30 s' }
        Start-Sleep -Milliseconds 100
        $script:fenetre = [KyfTopo.Gestes.Poste]::Fenetre($application.Id, 'kyfTopo')
    }
    $place = [KyfTopo.Gestes.Poste]::Placer($fenetre, 1024, 768)
    [KyfTopo.Gestes.Poste]::MettreDevant($fenetre)
    if (-not [KyfTopo.Gestes.Poste]::EstDevant($fenetre)) { throw 'attendu : kyfTopo devant' }
    if ($journal.Count -eq 1) { Write-Sondes }
    $null = Wait-Vue 'le bouton « Tout voir » dans l''arbre' { param($v) Find-Noeud $v 'Tout voir' 'Button' } 20000
    $place
}

# Un essai court de chaque appel à Windows, une fois au début : un passage renseigne sur tous, même si la suite s'arrête.
function Write-Sondes {
    $sondes = [ordered]@{
        'premier arbre'            = { Format-Releve ([KyfTopo.Gestes.Poste]::Arbre($fenetre)) }
        'élément au milieu'        = { $n = [KyfTopo.Gestes.Poste]::AuPoint(512, 400); "$($n.Genre) « $($n.Nom) »" }
        'croix de la fenêtre'      = { [KyfTopo.Gestes.Poste]::Croix($fenetre) }
        'pointeur en 512, 400'     = { [KyfTopo.Gestes.Poste]::Aller(512, 400); "en croix : $([KyfTopo.Gestes.Poste]::PointeurEnCroix())" }
        'clavier au départ'        = { [KyfTopo.Gestes.Poste]::Disposition($fenetre) }
        'clavier français'         = { Set-Disposition $francais; [KyfTopo.Gestes.Poste]::Disposition($fenetre) }
        'touches de é, /, 1, z, w' = { 'é/1zw'.ToCharArray() | ForEach-Object { [KyfTopo.Gestes.Poste]::Signe($fenetre, $_) -join '+' } }
        'clavier américain'        = { Set-Disposition $americain; [KyfTopo.Gestes.Poste]::Disposition($fenetre) }
        'presse-papiers, image'    = { "$([KyfTopo.Gestes.Poste]::Copier('image')) format(s)" }
        'presse-papiers, texte'    = { "$([KyfTopo.Gestes.Poste]::Copier('texte')) format(s), « $([KyfTopo.Gestes.Poste]::TexteCopie()) »" }
        'presse-papiers, vide'     = { "$([KyfTopo.Gestes.Poste]::Copier('vide')) format(s)" }
    }
    foreach ($sonde in $sondes.GetEnumerator()) { Write-Sonde $sonde.Key $sonde.Value }
}

# Ne fait jamais échouer une étape.
function Write-Sonde([string]$Quoi, [scriptblock]$Mesure) {
    try { Write-Host "    sonde, $Quoi : $(@(& $Mesure) -join ', ')" }
    catch {
        Write-Host "    sonde, $Quoi : ERREUR"
        Write-Echec $_ -Court
    }
}

# Seulement ce que ce script a lancé.
function Stop-Programme($Lance) {
    if ($Lance -and -not $Lance.HasExited) {
        $Lance.Kill()
        $null = $Lance.WaitForExit(5000)
    }
}

function Undo-Tout {
    foreach ($tour in 1..40) {
        $annuler = Find-Annuler (Read-Vue)
        if (-not $annuler -or -not $annuler.Actif) { return }
        Send-Raccourci 'z'
        Start-Sleep -Milliseconds 120
    }
    throw 'attendu : plus rien à annuler après 40 pas'
}

# L'état de départ de chaque étape : tout est relâché, fermé et annulé, et tout le schéma se voit.
function Reset-Etat([string]$Schema) {
    [KyfTopo.Gestes.Poste]::ToutLacher()
    if (-not [KyfTopo.Gestes.Poste]::EstDevant($fenetre)) { [KyfTopo.Gestes.Poste]::MettreDevant($fenetre) }
    Set-Disposition $americain
    foreach ($tour in 1..10) {
        if (Test-Repos (Read-Vue)) { break }
        Send-Touche 'Echap'
        Start-Sleep -Milliseconds 150
    }
    $null = Wait-Vue 'rien d''ouvert, de choisi ni en main, après dix Échap au plus' { param($v) Test-Repos $v }
    Open-Schema $Schema
    Undo-Tout
    Clear-Choix
    Invoke-ClicNoeud (Find-Noeud (Read-Vue) 'Tout voir' 'Button')
    # Ce que contiennent les deux schémas à leur ouverture.
    $equipements, $cables = if ($Schema -ceq $siege) { 13, 14 } else { 0, 0 }
    $null = Wait-Vue "« $Schema » comme à son ouverture : $equipements équipements à l'écran, $cables câbles" {
        param($v)
        $plan = Read-Plan $v
        $plan.Equipements -eq $equipements -and $plan.Cables -eq $cables -and @(Find-Equipements $v).Count -eq $equipements
    }
    $null = Wait-Calme
}

function Write-Echec($Erreur, [switch]$Court) {
    $cause = $Erreur.Exception.GetBaseException()
    $attendu = $Erreur.Exception.Message
    $enveloppe = $Erreur.Exception -is [Management.Automation.RuntimeException] -or $attendu -ceq $cause.Message
    Write-Host "    $(if ($enveloppe) { $cause.Message } else { "$attendu ; cause : $($cause.Message)" })"
    # La pile entière d'une erreur de Poste.cs ou de Windows, une seule fois : les suivantes ont souvent la même.
    if (-not $pileDite -and $cause.StackTrace -and $cause -isnot [Management.Automation.RuntimeException]) {
        $script:pileDite = $true
        Write-Host ("    pile : $cause" -replace "`r?`n", "`n        ")
    }
    if ($Court) { return }
    Write-Host "    lignes : $([regex]::Matches($Erreur.ScriptStackTrace, 'line (\d+)').ForEach({ $_.Groups[1].Value }) -join ' < ')"
    Write-Host "    devant : $([KyfTopo.Gestes.Poste]::Devant())"
    try { Write-Host "    lu : $(Format-Vue (Read-Vue))" }
    catch { Write-Host "    rien à lire : $($_.Exception.GetBaseException().Message)" }
}

# Chaque étape part du même état, quoi qu'aient fait les autres. S'il ne revient pas, kyfTopo est relancé.
# Une étape « seule » lance kyfTopo elle-même.
function Invoke-Etape([string]$Nom, [scriptblock]$Geste, [string]$Schema = $siege, [switch]$Premiere, [switch]$Seule) {
    $rang = $journal.Count + 1
    $note = [pscustomobject]@{ Nom = $Nom; Reussie = $false }
    $journal.Add($note)
    if ($debut.Elapsed.TotalMinutes -gt 8) {
        Write-Host "[$rang] NON FAITE : $Nom (plus de huit minutes)"
        return
    }
    $chrono = [Diagnostics.Stopwatch]::StartNew()
    try {
        if (-not $Premiere -and -not $Seule) {
            try { Reset-Etat $Schema }
            catch {
                Write-Host "    avant l'étape $rang, l'état de départ ne revient pas ; kyfTopo est relancé."
                Write-Echec $_
                Stop-Programme $application
                $null = Start-Kyftopo
                Reset-Etat $Schema
            }
        }
        $chrono.Restart()
        $detail = & $Geste
        $note.Reussie = $true
        Write-Host ('[{0}] réussie  : {1} ({2:0.0} s){3}' -f $rang, $Nom, $chrono.Elapsed.TotalSeconds, $(if ($detail) { " : $detail" }))
    }
    catch {
        Write-Host ('[{0}] ÉCHOUÉE  : {1} ({2:0.0} s)' -f $rang, $Nom, $chrono.Elapsed.TotalSeconds)
        Write-Echec $_
    }
    finally {
        if ($Premiere) {
            try { Write-Host "    arbre à la fin de l'étape : $(Format-Releve (Read-Vue))" }
            catch { Write-Host "    arbre à la fin de l'étape : $($_.Exception.GetBaseException().Message)" }
        }
        [KyfTopo.Gestes.Poste]::ToutLacher()
        Stop-Programme $voisine
        $script:voisine = $null
    }
}

# Le compte des étapes, et la fin du script.
function Exit-Bilan {
    $echecs = @($journal | Where-Object { -not $_.Reussie })
    Write-Host ''
    Write-Host "$($journal.Count - $echecs.Count) étape(s) réussie(s) sur $($journal.Count), en $([int]$debut.Elapsed.TotalSeconds) s."
    foreach ($echec in $echecs) { Write-Host "  à revoir : $($echec.Nom)" }
    exit [int]($echecs.Count -gt 0)
}

try {
    Write-Host "DPI : $([KyfTopo.Gestes.Poste]::DeclarerDpi()) ; écran : $([KyfTopo.Gestes.Poste]::Ecran() -join ', ')"

    Invoke-EtapesFichiers
    # Pour les régler plus vite. Le `finally` ferme tout quand même.
    if ($env:KYFTOPO_FICHIERS -ceq 'true') { Exit-Bilan }

    Invoke-Etape 'La fenêtre s''ouvre et se laisse lire' -Premiere {
        Stop-Programme $application
        $place = Start-Kyftopo
        Reset-Etat $siege
        "fenêtre $($place -join ', ') ; $([KyfTopo.Gestes.Poste]::Dpi($fenetre)) points par pouce ; $((Read-Vue).Count) nœuds"
    }
    if (-not $journal[$journal.Count - 1].Reussie) { throw 'Sans fenêtre lisible, rien d''autre ne peut être essayé.' }

    Invoke-Etape 'ElementFromPoint trouve cinq boutons en leur milieu' {
        $vue = Wait-Calme
        $fautes = foreach ($nom in 'Modèles', 'Autres commandes', 'Ajouter', 'Connecter', 'Tout voir') {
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
        $second = Add-Second
        Clear-Choix
        "SW-Core et $second"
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

    Invoke-Etape 'Clavier français : é, ê, ë, puis Ctrl+W, Ctrl+Maj+T et Ctrl+Z' {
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
        # Le W français est à la place du Z américain : Ctrl et cette touche ferment l'onglet, et n'annulent pas.
        Send-Touche 0x2C 'Ctrl'
        $null = Wait-Vue 'l''onglet fermé, après Ctrl+W' { param($v) (Read-Plan $v).Titre -ceq $vide } 8000
        Set-Touche $touches.Ctrl $true
        Send-Touche 0x14 'Maj'
        Set-Touche $touches.Ctrl $false
        $null = Wait-Vue 'l''onglet rouvert, avec « éêë », après Ctrl+Maj+T' {
            param($v) (Read-Plan $v).Titre -ceq $siege -and (Find-Equipement $v 'éêë')
        }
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

    Invoke-Etape 'A, chercher, clic d''une tuile, clic du plan' -Schema $vide {
        Open-Catalogue 'imp'
        $tuile = 'Ajouter : Imprimante ou multifonction'
        $null = Wait-Vue "la tuile « $tuile »" { param($v) Find-Noeud $v $tuile 'Button' }
        Invoke-ClicNoeud (Find-Noeud (Wait-Calme) $tuile 'Button')
        $vue = Wait-Vue 'la consigne « cliquez sur le plan »' { param($v) (Read-Message $v).Contains('cliquez sur le plan') }
        $plan = (Read-Plan $vue).Noeud
        $x, $y = [int]($plan.X + $plan.L / 2), [int]($plan.Y + $plan.H * 0.6)
        Invoke-Clic $x $y
        $null = Wait-Vue '1 équipement, IMP 1 choisi' {
            param($v) (Read-Plan $v).Equipements -eq 1 -and (Read-Choix $v) -ceq 'Équipement choisi : IMP 1'
        }
        $pose = Get-Milieu (Find-Equipement (Wait-Calme) 'IMP 1')
        if ([math]::Abs($pose[0] - $x) -gt 25 -or [math]::Abs($pose[1] - $y) -gt 25) {
            throw "attendu : IMP 1 sous le clic, en $x, $y ; lu : en $($pose -join ', ')"
        }
    }

    Invoke-Etape 'Glisser une tuile du catalogue sur le plan' -Schema $vide {
        Open-Catalogue 'imp'
        $tuile = 'Ajouter : Imprimante ou multifonction'
        $null = Wait-Vue "la tuile « $tuile »" { param($v) Find-Noeud $v $tuile 'Button' }
        $vue = Wait-Calme
        $plan = (Read-Plan $vue).Noeud
        $but = 0.3, 0.4, 0.5 | ForEach-Object { [pscustomobject]@{ X = [int]($plan.X + $plan.L * 0.4); Y = [int]($plan.Y + $plan.H * $_) } } |
            Where-Object { -not (Find-Dessus $vue $_.X $_.Y) } | Select-Object -First 1
        if (-not $but) { throw 'attendu : une place libre au-dessus du catalogue' }
        Invoke-Glisser (Get-Milieu (Find-Noeud $vue $tuile 'Button')) @($but.X, $but.Y)
        $null = Wait-Vue '1 équipement, IMP 1 choisi, le catalogue fermé' {
            param($v) (Read-Plan $v).Equipements -eq 1 -and (Read-Choix $v) -ceq 'Équipement choisi : IMP 1' -and -not (Find-Noeud $v 'Famille : Tous' 'Button')
        }
        $pose = Get-Milieu (Find-Equipement (Wait-Calme) 'IMP 1')
        if ([math]::Abs($pose[0] - $but.X) -gt 25 -or [math]::Abs($pose[1] - $but.Y) -gt 25) {
            throw "attendu : IMP 1 là où le bouton se relâche, en $($but.X), $($but.Y) ; lu : en $($pose -join ', ')"
        }
    }

    Invoke-Etape 'F2 : garder un nom, puis y renoncer' {
        Select-Equipement 'PC-101'
        Send-Touche 'F2'
        Wait-Champ
        Write-Texte 'Poste F2'
        Wait-Ecrit 'Poste F2'
        Send-Touche 'Entree'
        $null = Wait-Vue '« Poste F2 » sur le plan, avec le clavier' { param($v) $c = Read-Clavier $v; $c -and $c.Nom.StartsWith('Poste F2, ') }
        Send-Touche 'F2'
        Wait-Champ
        Write-Texte 'Autre'
        Wait-Ecrit 'Autre'
        Send-Touche 'Echap'
        $null = Wait-Vue 'le champ fermé, « Poste F2 » toujours là' {
            param($v) -not (Test-Renomme $v) -and (Find-Equipement $v 'Poste F2') -and -not (Find-Equipement $v 'Autre')
        }
    }

    Invoke-Etape 'Tab pendant un renommage passe au suivant, Maj+Tab revient' {
        Select-Equipement 'PC-101'
        Send-Touche 'F2'
        Wait-Champ
        Write-Texte 'Un'
        Wait-Ecrit 'Un'
        Send-Touche 'Tab'
        $vue = Wait-Vue '« Un » gardé, et le nom d''un autre dans le champ' {
            param($v) (Find-Equipement $v 'Un') -and (Test-Renomme $v) -and (Read-Clavier $v).Valeur -cnotin 'Un', 'PC-101'
        }
        $suivant = (Read-Clavier $vue).Valeur
        Write-Texte 'Deux'
        Wait-Ecrit 'Deux'
        Send-Touche 'Tab' 'Maj'
        $null = Wait-Vue '« Deux » gardé, et « Un » de nouveau dans le champ' {
            param($v) (Find-Equipement $v 'Deux') -and (Test-Renomme $v) -and (Read-Clavier $v).Valeur -ceq 'Un'
        }
        "après PC-101 : $suivant"
    }

    Invoke-Etape 'Tab d''un équipement à l''autre, Entrée le choisit' {
        Move-Clavier 'SW-Core' { param($c) $c.Nom.StartsWith('SW-Core, ') }
        Send-Touche 'Entree'
        $null = Wait-Vue 'Équipement choisi : SW-Core' { param($v) (Read-Choix $v) -ceq 'Équipement choisi : SW-Core' }
    }

    Invoke-Etape 'Ctrl+C, puis Ctrl+V dans un autre schéma' {
        Select-Equipement 'SW-Core'
        $second = Add-Second
        Send-Raccourci 'c'
        $null = Wait-Vue 'le message « Copié (2) »' { param($v) (Read-Message $v).Contains('Copié (2)') }
        $texte = [KyfTopo.Gestes.Poste]::TexteCopie()
        if (-not $texte.Contains('SW-Core') -or -not $texte.Contains($second)) { throw "attendu : les deux noms dans le presse-papiers ; lu : « $texte »" }
        Open-Schema $vide
        Undo-Tout
        Send-Raccourci 'v'
        $null = Wait-Vue "« SW-Core copie » et « $second copie », et le message « Collé. »" {
            param($v)
            (Read-Plan $v).Equipements -eq 2 -and (Find-Equipement $v 'SW-Core copie') -and (Find-Equipement $v "$second copie") -and
                (Read-Message $v).Contains('Collé.')
        }
    }

    # Ce qui se colle est la copie de kyfTopo, quoi que le presse-papiers de Windows contienne ensuite.
    foreach ($contenu in 'texte', 'image', 'vide') {
        Invoke-Etape "Coller avec un presse-papiers d'ailleurs : $contenu" {
            Select-Equipement 'SW-Core'
            Send-Raccourci 'c'
            $null = Wait-Vue 'le message « Copié (1) »' { param($v) (Read-Message $v).Contains('Copié (1)') }
            $formats = [KyfTopo.Gestes.Poste]::Copier($contenu)
            if (($formats -eq 0) -ne ($contenu -ceq 'vide')) { throw "attendu : un presse-papiers avec « $contenu » ; lu : $formats format(s)" }
            Open-Schema $vide
            Undo-Tout
            Send-Raccourci 'v'
            $null = Wait-Vue '« SW-Core copie » seul sur le plan' { param($v) (Read-Plan $v).Equipements -eq 1 -and (Find-Equipement $v 'SW-Core copie') }
        }
    }

    Invoke-Etape 'Clic droit, puis « Dupliquer »' {
        Invoke-ClicEquipement 'PC-101' -Droit
        $vue = Wait-Vue 'PC-101 choisi, et les lignes du menu' {
            param($v) (Read-Choix $v) -ceq 'Équipement choisi : PC-101' -and @('Connecter', 'Copier', 'Dupliquer', 'Retirer' |
                    Where-Object { Find-Noeud $v $_ 'MenuItem' }).Count -eq 4
        }
        Invoke-ClicNoeud (Find-Noeud $vue 'Dupliquer' 'MenuItem')
        $null = Wait-Vue '14 équipements, « PC-101 copie », le menu fermé' {
            param($v) (Read-Plan $v).Equipements -eq 14 -and (Find-Equipement $v 'PC-101 copie') -and -not (Find-Noeud $v 'Dupliquer' 'MenuItem')
        }
    }

    foreach ($menu in @{ Nom = 'La touche Menu'; Touche = 'Menu'; Avec = '' }, @{ Nom = 'Maj+F10'; Touche = 'F10'; Avec = 'Maj' }) {
        Invoke-Etape "$($menu.Nom), les flèches, puis « Retirer »" {
            Select-Equipement 'PC-101'
            Send-Touche $menu.Touche $menu.Avec
            $null = Wait-Vue 'les lignes du menu' { param($v) Find-Noeud $v 'Retirer' 'MenuItem' }
            $lues = foreach ($pas in 1..8) {
                Send-Touche 'Bas'
                Start-Sleep -Milliseconds 120
                $clavier = Read-Clavier (Read-Vue)
                if ($clavier) { $clavier.Nom }
                if ($clavier -and $clavier.Nom -ceq 'Retirer') { break }
            }
            if (@($lues)[-1] -cne 'Retirer') { throw "attendu : « Retirer » avec la flèche du bas ; lu : $($lues -join ', ')" }
            Send-Touche 'Entree'
            $null = Wait-Vue '12 équipements, sans PC-101' { param($v) (Read-Plan $v).Equipements -eq 12 -and -not (Find-Equipement $v 'PC-101') }
            $lues -join ', '
        }
    }

    Invoke-Etape 'Un câble à la souris : « Connecter », deux équipements, deux ports' {
        Invoke-ClicNoeud (Find-Noeud (Wait-Calme) 'Connecter' 'Button')
        $type = 'Fibre multimode'
        $vue = Wait-Vue "la ligne « $type »" { param($v) Find-Noeud $v $type 'MenuItem' }
        Invoke-ClicNoeud (Find-Noeud $vue $type 'MenuItem')
        $null = Wait-Vue 'la consigne « cliquez le premier équipement »' {
            param($v) (Read-Message $v).Contains('Câble fibre multimode en main : cliquez le premier équipement.')
        }
        Invoke-ClicEquipement 'SW-Core'
        Invoke-ClicPort 'SW-Core'
        $null = Wait-Vue 'la consigne « cliquez le second équipement »' {
            param($v) (Read-Message $v).Contains('Câble fibre multimode branché sur SW-Core : cliquez le second équipement.')
        }
        Invoke-ClicEquipement 'SW-Etage2'
        Invoke-ClicPort 'SW-Etage2'
        Wait-Branche 'SW-Core' 'SW-Etage2'
    }

    Invoke-Etape 'Un câble au clavier : C, Tab, Entrée' {
        Send-Raccourci 'c' -Seul
        $null = Wait-Vue 'la consigne « cliquez le premier équipement »' { param($v) (Read-Message $v).Contains('Câble automatique en main') }
        foreach ($nom in 'SW-Core', 'SW-Etage2') {
            Move-Clavier $nom { param($c) $c.Nom.StartsWith("$nom, ") }
            Send-Touche 'Entree'
            $null = Wait-Vue "les ports de $nom, le clavier sur un port libre" { param($v) Test-Ports $v $nom }
            Send-Touche 'Entree'
            $null = Wait-Vue "les ports de $nom fermés, et le clavier revenu à lui" {
                param($v) $c = Read-Clavier $v; -not (Find-Noeud $v "Brancher sur $nom" 'Window') -and $c -and $c.Nom.StartsWith("$nom, ")
            }
        }
        Wait-Branche 'SW-Core' 'SW-Etage2'
    }

    Invoke-Etape 'Rebrancher un bout de câble à la souris' {
        $ce = { param($nomme) $nomme.StartsWith('Câble entre ') -and $nomme.Contains('SW-Core') -and $nomme.Contains('SW-Etage2') }
        $choisir = {
            Move-Clavier 'le câble du cœur au deuxième étage' { param($c) & $ce $c.Nom }
            Send-Touche 'Entree'
            $null = Wait-Vue 'ce câble choisi' { param($v) & $ce (Read-Choix $v) }
        }
        & $choisir
        # L'arbre ne dit pas où est le bout. Comme avec les yeux : le tour de l'équipement, jusqu'à ce que le pointeur devienne une croix.
        $vue = Wait-Calme
        $etage = Find-Equipement $vue 'SW-Etage2'
        $trouve = $false
        $essayes = foreach ($point in Get-Pourtour $etage 9 6) {
            if (Find-Dessus $vue $point.X $point.Y) { continue }
            [KyfTopo.Gestes.Poste]::Aller($point.X, $point.Y)
            Start-Sleep -Milliseconds 90
            if (-not [KyfTopo.Gestes.Poste]::PointeurEnCroix()) { continue }
            Invoke-Clic $point.X $point.Y
            Start-Sleep -Milliseconds 300
            $dit = Read-Message (Read-Vue)
            if ($dit.Contains('Bout de câble en main (l''autre reste sur SW-Core)')) { $trouve = $true; break }
            "$($point.X), $($point.Y) : $dit"
            # C'était la poignée de l'équipement, ou le bout d'un autre câble.
            Send-Touche 'Echap'
            Start-Sleep -Milliseconds 200
            if (-not (& $ce (Read-Choix (Read-Vue)))) { & $choisir }
        }
        if (-not $trouve) { throw "attendu : le bout du câble autour de SW-Etage2 ; croix trouvées : $(@($essayes) -join ' ; ')" }
        Invoke-ClicEquipement 'SW-Etage1'
        Invoke-ClicPort 'SW-Etage1'
        $null = Wait-Vue 'le câble va du cœur au premier étage, 14 câbles, « Câble rebranché. »' {
            param($v)
            $choix = Read-Choix $v
            $choix.StartsWith('Câble entre ') -and $choix.Contains('SW-Core') -and $choix.Contains('SW-Etage1') -and
                (Read-Plan $v).Cables -eq 14 -and (Read-Message $v).Contains('Câble rebranché.')
        }
        Send-Raccourci 'z'
        $null = Wait-Vue 'un seul pas annulé : plus rien à annuler' { param($v) -not (Find-Annuler $v).Actif }
    }

    Invoke-Etape 'Échap : la recherche, puis le câble en main, puis le choix' {
        Select-Equipement 'SW-Core'
        Send-Raccourci 'c' -Seul
        $vue = Wait-Vue 'les ports de SW-Core' { param($v) Test-Ports $v 'SW-Core' }
        Invoke-ClicNoeud (Find-Recherche $vue)
        Write-Texte 'nas'
        $null = Wait-Vue '« nas » dans la recherche du haut' { param($v) (Find-Recherche $v).Valeur -ceq 'nas' }
        Send-Touche 'Echap'
        $null = Wait-Vue 'la recherche vide, les ports toujours là' {
            param($v) (Find-Recherche $v).Valeur -ceq '' -and (Find-Noeud $v 'Brancher sur SW-Core' 'Window')
        }
        Send-Touche 'Echap'
        # Prendre un câble a retiré le choix. Le clavier, lui, revient sur l'équipement : Entrée le choisit.
        $null = Wait-Vue 'le câble reposé, le clavier de retour sur SW-Core, rien de choisi' {
            param($v)
            $c = Read-Clavier $v
            -not (Find-Noeud $v 'Brancher sur SW-Core' 'Window') -and (Read-Message $v) -cnotmatch '(cliquez|choisissez) ' -and
                $c -and $c.Nom.StartsWith('SW-Core, ') -and (Read-Choix $v) -ceq 'Aucun équipement choisi'
        }
        Send-Touche 'Entree'
        $null = Wait-Vue 'SW-Core choisi, après Entrée' { param($v) (Read-Choix $v) -ceq 'Équipement choisi : SW-Core' }
        Send-Touche 'Echap'
        $null = Wait-Vue 'plus rien de choisi, 14 câbles' { param($v) (Read-Choix $v) -ceq 'Aucun équipement choisi' -and (Read-Plan $v).Cables -eq 14 }
    }

    Invoke-Etape 'Échap : le texte du catalogue, le catalogue, puis une tuile en main' {
        Open-Catalogue 'imp'
        Send-Touche 'Echap'
        $null = Wait-Vue 'le catalogue ouvert, sa recherche vide' {
            param($v) $c = Read-Clavier $v; (Find-Noeud $v 'Famille : Tous' 'Button') -and $c -and $c.Genre -ceq 'Edit' -and $c.Valeur -ceq ''
        }
        Send-Touche 'Echap'
        $null = Wait-Vue 'le catalogue fermé' { param($v) -not (Find-Noeud $v 'Famille : Tous' 'Button') }
        Open-Catalogue 'imp'
        $tuile = 'Ajouter : Imprimante ou multifonction'
        $null = Wait-Vue "la tuile « $tuile »" { param($v) Find-Noeud $v $tuile 'Button' }
        Invoke-ClicNoeud (Find-Noeud (Wait-Calme) $tuile 'Button')
        $null = Wait-Vue 'la tuile en main' { param($v) (Read-Message $v).Contains('cliquez sur le plan') }
        Send-Touche 'Echap'
        $null = Wait-Vue 'la tuile reposée, 13 équipements' {
            param($v) -not (Read-Message $v).Contains('cliquez sur le plan') -and (Read-Plan $v).Equipements -eq 13
        }
    }

    Invoke-Etape 'Échap : le menu du clic droit, puis le choix' {
        Invoke-ClicEquipement 'PC-101' -Droit
        $null = Wait-Vue 'le menu' { param($v) Find-Noeud $v 'Retirer' 'MenuItem' }
        Send-Touche 'Echap'
        $null = Wait-Vue 'le menu fermé, PC-101 toujours choisi' {
            param($v) -not (Find-Noeud $v 'Retirer' 'MenuItem') -and (Read-Choix $v) -ceq 'Équipement choisi : PC-101'
        }
        Send-Touche 'Echap'
        $null = Wait-Vue 'plus rien de choisi' { param($v) (Read-Choix $v) -ceq 'Aucun équipement choisi' }
    }

    Invoke-Etape 'Échap pendant un glisser : l''équipement revient' {
        $vue = Wait-Calme
        $avant = Get-Ecart $vue 'SW-Etage1' 'SW-Core'
        $x, $y = Get-Milieu (Find-Equipement $vue 'SW-Etage1')
        [KyfTopo.Gestes.Poste]::Aller($x, $y)
        Start-Sleep -Milliseconds 40
        [KyfTopo.Gestes.Poste]::Bouton($true)
        foreach ($pas in 1..6) {
            Start-Sleep -Milliseconds 20
            [KyfTopo.Gestes.Poste]::Aller($x + 10 * $pas, $y)
        }
        $null = Wait-Vue 'SW-Etage1 qui suit la souris' { param($v) (Get-Ecart $v 'SW-Etage1' 'SW-Core').X - $avant.X -gt 20 }
        Send-Touche 'Echap'
        [KyfTopo.Gestes.Poste]::Bouton($false)
        $dernierClic.Restart()
        $null = Wait-Vue 'SW-Etage1 à sa place, et rien à annuler' {
            param($v) [math]::Abs((Get-Ecart $v 'SW-Etage1' 'SW-Core').X - $avant.X) -lt 1 -and -not (Find-Annuler $v).Actif
        }
    }

    Invoke-Etape 'Alt+Tab pendant un renommage' {
        Open-Voisine
        Select-Equipement 'PC-101'
        Send-Touche 'F2'
        Wait-Champ
        Write-Texte 'Moi'
        Wait-Ecrit 'Moi'
        Switch-Fenetre
        $null = Wait-Vue 'le champ toujours ouvert, « Moi » dedans' { param($v) Test-Renomme $v }
        Wait-Ecrit 'Moi'
        Write-Texte 'tie'
        Wait-Ecrit 'Moitie'
        Send-Touche 'Entree'
        $null = Wait-Vue '« Moitie » sur le plan' { param($v) (Find-Equipement $v 'Moitie') -and -not (Test-Renomme $v) }
    }

    Invoke-Etape 'Alt+Tab avec un câble en main' {
        Open-Voisine
        Send-Raccourci 'c' -Seul
        $null = Wait-Vue 'un câble en main' { param($v) (Read-Message $v).Contains('Câble automatique en main') }
        Invoke-ClicEquipement 'SW-Core'
        Invoke-ClicPort 'SW-Core'
        $dit = 'Câble automatique branché sur SW-Core : cliquez le second équipement.'
        $null = Wait-Vue "« $dit »" { param($v) (Read-Message $v).Contains($dit) }
        Switch-Fenetre
        $null = Wait-Vue "au retour, « $dit »" { param($v) (Read-Message $v).Contains($dit) }
        Invoke-ClicEquipement 'SW-Etage2'
        Invoke-ClicPort 'SW-Etage2'
        Wait-Branche 'SW-Core' 'SW-Etage2'
    }

    Invoke-Etape 'Fermer par la croix pendant un renommage : sans question, et le nom revient au lancement suivant' -Seule {
        $dossier = New-Dossier
        Start-Fichiers $dossier
        Reset-Etat $siege
        Invoke-ClicEquipement 'PC-201' -Double
        Wait-Champ
        Write-Texte 'Poste 9'
        Wait-Ecrit 'Poste 9'
        Close-Kyftopo
        Start-Fichiers $dossier
        $null = Wait-Vue "« $siege » revenu, avec « Poste 9 »" {
            param($v) $plan = Read-Plan $v; $plan.Titre -ceq $siege -and $plan.Equipements -eq 13 -and (Find-Equipement $v 'Poste 9')
        } 15000
    }

    # La dernière : le panneau de Windows ne peut gêner aucune autre étape.
    Invoke-Etape 'Win+V, puis Échap : rien ne se colle' {
        Select-Equipement 'PC-101'
        Send-Raccourci 'c'
        # Windows garde l'appui de V pour lui ; kyfTopo n'en voit que le relâchement.
        $place, $null = [KyfTopo.Gestes.Poste]::Signe($fenetre, 'v')
        Send-Touche $place 'Win'
        Start-Sleep -Milliseconds 800
        $devant = [KyfTopo.Gestes.Poste]::Devant()
        # Le panneau se ferme par Échap s'il laisse le clavier à kyfTopo, et dès que kyfTopo repasse devant sinon.
        if ([KyfTopo.Gestes.Poste]::EstDevant($fenetre)) { Send-Touche 'Echap' } else { [KyfTopo.Gestes.Poste]::MettreDevant($fenetre) }
        Wait-Devant $fenetre 'kyfTopo'
        $null = Wait-Vue '13 équipements, et rien à annuler' {
            param($v) (Read-Plan $v).Equipements -eq 13 -and -not (Find-Annuler $v).Actif
        }
        "devant après Win+V : $devant"
    }
}
finally {
    [KyfTopo.Gestes.Poste]::ToutLacher()
    Stop-Programme $voisine
    Stop-Programme $application
}

Exit-Bilan
