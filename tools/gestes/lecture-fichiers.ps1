# Ce que fichiers.ps1 lit : les onglets et les questions de la fenêtre, puis les fichiers eux-mêmes, sans passer par kyfTopo.
# Rien ici n'appelle la fenêtre, la souris ni le clavier : essais-fichiers.ps1 l'essaie partout.

# Les espaces qui ne se coupent pas deviennent des espaces ordinaires.
function ConvertTo-Simple([string]$Texte) { $Texte -creplace '[\u00A0\u202F]', ' ' }

# Les onglets. Chacun se dit « NOM, onglet 1 sur 3, enregistré ».
function Read-Onglets($Noeuds) {
    foreach ($noeud in $Noeuds) {
        if ($noeud.Genre -ceq 'TabItem' -and $noeud.Nom -cmatch '^(.*), onglet (\d+) sur (\d+), (.+)$') {
            [pscustomobject]@{ Nom = $Matches[1]; Rang = [int]$Matches[2]; Nombre = [int]$Matches[3]; Etat = $Matches[4]; Noeud = $noeud }
        }
    }
}

# L'état de cet onglet, ou rien.
function Read-Etat($Noeuds, [string]$Nom) {
    Read-Onglets $Noeuds | Where-Object { $_.Nom -ceq $Nom } | Select-Object -First 1 | ForEach-Object Etat
}

# La question de ce titre.
function Find-Question($Noeuds, [string]$Titre) {
    $Noeuds | Where-Object { $_.Genre -ceq 'Window' -and (ConvertTo-Simple $_.Nom) -ceq $Titre } | Select-Object -First 1
}

# Vrai si un nœud dit ces mots.
function Test-Dit($Noeuds, [string]$Mots) {
    [bool]($Noeuds | Where-Object { (ConvertTo-Simple $_.Nom).Contains($Mots) } | Select-Object -First 1)
}

# Les fichiers d'un dossier d'essai, et leur taille. Dans les données locales, ceux de kyfTopo seulement.
function Format-Dossier([string]$Chemin, [int]$Nombre = 40) {
    $fichiers = @(Get-ChildItem -LiteralPath $Chemin -Recurse -File -Force | ForEach-Object {
            $court = [IO.Path]::GetRelativePath($Chemin, $_.FullName).Replace('\', '/')
            if ($court -cnotmatch '^local/(?!kyfTopo/)') { "$court ($($_.Length))" }
        } | Sort-Object)
    "$($fichiers.Count) fichier(s) : $(@($fichiers | Select-Object -First $Nombre) -join ', ')"
}

# Crée un dossier où seuls entrent ce compte, le système et les administrateurs, comme les vraies données locales. Ce qui s'y crée
# ensuite en hérite. Sans cela, kyfTopo n'y laisse aucun message d'un lancement à l'autre.
function New-Prive([string]$Chemin) {
    $nous = [Security.Principal.WindowsIdentity]::GetCurrent().User
    $droits = [Security.AccessControl.DirectorySecurity]::new()
    $droits.SetAccessRuleProtection($true, $false)
    $droits.SetOwner($nous)
    foreach ($compte in $nous, 'S-1-5-18', 'S-1-5-32-544') {
        $droits.AddAccessRule([Security.AccessControl.FileSystemAccessRule]::new([Security.Principal.SecurityIdentifier]"$compte",
                'FullControl', 'ContainerInherit, ObjectInherit', 'None', 'Allow'))
    }
    $prive = [IO.DirectoryInfo]::new($Chemin)
    [IO.FileSystemAclExtensions]::Create($prive, $droits)
    $prive.FullName
}

# Le propriétaire et les droits, dans l'écriture de Windows : « P » dit sans héritage, « SY » le système, « BA » les administrateurs.
function Format-Droits([string]$Chemin) { (Get-Acl -LiteralPath $Chemin).GetSecurityDescriptorSddlForm('Owner, Access') }

# Un schéma, lu dans le fichier. Il est tenu le moins longtemps possible : kyfTopo peut vouloir le remplacer.
function Read-Schema([string]$Chemin) {
    $partage = [IO.FileShare]'ReadWrite, Delete'
    $flux = [IO.File]::Open($Chemin, [IO.FileMode]::Open, [IO.FileAccess]::Read, $partage)
    $memoire = [IO.MemoryStream]::new()
    try { $flux.CopyTo($memoire) } finally { $flux.Dispose() }
    $octets = $memoire.ToArray()
    $archive = [IO.Compression.ZipArchive]::new([IO.MemoryStream]::new($octets), [IO.Compression.ZipArchiveMode]::Read)
    try {
        $textes = @{}
        foreach ($entree in $archive.Entries) {
            if ($entree.FullName -cnotin 'mimetype', 'manifest.json', 'document.json') { continue }
            $lecteur = [IO.StreamReader]::new($entree.Open(), [Text.UTF8Encoding]::new($false, $true))
            try { $textes[$entree.FullName] = $lecteur.ReadToEnd() } finally { $lecteur.Dispose() }
        }
        $entrees = @($archive.Entries.FullName)
    }
    finally { $archive.Dispose() }
    $manifeste = $textes['manifest.json'] | ConvertFrom-Json -AsHashtable
    $document = $textes['document.json'] | ConvertFrom-Json -AsHashtable
    [pscustomobject]@{
        Debut       = [Convert]::ToHexString($octets, 0, 4)
        Taille      = $octets.Length
        Empreinte   = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($octets))
        Entrees     = $entrees
        Nature      = $textes['mimetype']
        Format      = $manifeste['format']
        # Un champ vide ne s'écrit pas.
        Equipements = @($document['devices'] | Where-Object { $_ } | ForEach-Object { $_['name'] })
    }
}

# Ce qui ne va pas dans un schéma enregistré qui doit avoir ces équipements. Rien si tout va bien.
function Get-Fautes($Lu, [string[]]$Equipements) {
    if ($Lu.Debut -cne '504B0304') { "premiers octets $($Lu.Debut), 504B0304 attendu" }
    if ($Lu.Nature -cne 'application/x-kyftopo') { "mimetype « $($Lu.Nature) »" }
    if ($Lu.Format -ne 1) { "format $($Lu.Format), 1 attendu" }
    if ($Lu.Entrees -ccontains 'recovery.json') { 'recovery.json, qui n''est que dans une copie de reprise' }
    if (($Lu.Equipements -join ', ') -cne ($Equipements -join ', ')) {
        "équipements « $($Lu.Equipements -join ', ') », « $($Equipements -join ', ') » attendus"
    }
}

# Écrit un schéma d'un seul équipement, comme un autre programme : à côté, puis à la place de l'ancien.
function Write-Schema([string]$Chemin, [string]$Equipement) {
    $document = [ordered]@{ title = 'Essai'; devices = @([ordered]@{ id = 'd1'; kind = 'switch'; name = $Equipement; at = @(0, 0) }) }
    $entrees = [ordered]@{
        'mimetype'      = 'application/x-kyftopo'
        'manifest.json' = '{"format":1,"requires":[],"writer":"essai"}'
        'document.json' = $document | ConvertTo-Json -Depth 5 -Compress
    }
    $memoire = [IO.MemoryStream]::new()
    $archive = [IO.Compression.ZipArchive]::new($memoire, [IO.Compression.ZipArchiveMode]::Create, $true)
    foreach ($entree in $entrees.GetEnumerator()) {
        $flux = $archive.CreateEntry($entree.Key).Open()
        $flux.Write([Text.UTF8Encoding]::new($false).GetBytes($entree.Value))
        $flux.Dispose()
    }
    $archive.Dispose()
    [IO.File]::WriteAllBytes("$Chemin.nouveau", $memoire.ToArray())
    foreach ($essai in 1..20) {
        # kyfTopo ou l'antivirus peut tenir le fichier un instant.
        try { [IO.File]::Move("$Chemin.nouveau", $Chemin, $true); return }
        catch [IO.IOException], [UnauthorizedAccessException] { if ($essai -eq 20) { throw } }
        Start-Sleep -Milliseconds 50
    }
}
