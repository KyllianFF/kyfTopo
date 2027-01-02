//! Ce que dit une relation, en toutes lettres : sur le plan, dans un message et dans un fichier.

use kyf_model::{Relation, RelationKind, Status, one_line};

/// Ce qui lie les deux équipements, entre leurs deux noms : « SRV-Web **utilise** SRV-Base ». Une sorte réciproque n'est pas un verbe.
pub fn kind(kind: RelationKind) -> &'static str {
    match kind {
        RelationKind::Dependency => "utilise",
        RelationKind::Hosting => "héberge",
        RelationKind::Cluster => "Grappe",
        RelationKind::HighAvailability => "Haute disponibilité",
        RelationKind::Wifi => "Wi-Fi",
        RelationKind::Vpn => "Tunnel VPN",
        RelationKind::Carrier => "Liaison d'opérateur",
        RelationKind::Storage => "stocke ses données sur",
        RelationKind::Volume => "monte un volume de",
        RelationKind::ContainerNetwork => "Réseau de conteneurs",
        RelationKind::DataFlow => "flux vers",
        RelationKind::Management => "administre",
        RelationKind::Authentication => "s'authentifie sur",
        RelationKind::Backup => "se sauvegarde vers",
        RelationKind::Monitoring => "surveille",
    }
}

/// « SRV-Web utilise SRV-Base », « Tunnel VPN : SRV-Web et SRV-Base ». Les noms sont déjà prêts à se montrer.
pub fn sentence(own: RelationKind, [a, b]: [&str; 2]) -> String {
    if own.is_mutual() {
        format!("{} : {a} et {b}", kind(own))
    } else {
        format!("{a} {} {b}", kind(own))
    }
}

/// Ce qui s'ajoute quand elle n'est pas en service.
pub fn status(status: Status) -> Option<&'static str> {
    match status {
        Status::Active => None,
        Status::Planned => Some("prévu"),
        Status::Maintenance => Some("en maintenance"),
        Status::Down => Some("hors service"),
    }
}

/// Le mot d'une relation : son nom, sinon ce qui lie les deux équipements. Son état vient à part.
pub fn head(relation: &Relation) -> String {
    let name = one_line(&relation.name);
    if name.is_empty() {
        kind(relation.kind).to_owned()
    } else {
        name
    }
}

/// Ce qu'écrit une relation, en entier : « Tunnel VPN, prévu ».
pub fn word(relation: &Relation) -> String {
    let head = head(relation);
    match status(relation.status) {
        Some(status) => format!("{head}, {status}"),
        None => head,
    }
}
