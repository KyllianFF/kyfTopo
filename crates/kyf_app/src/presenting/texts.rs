//! Les phrases de « Présenter ».

/// Le nom de la barre.
pub const BAR: &str = "Présentation";
/// Une page plus tôt. La police n'a pas de flèches : la bulle dit l'autre touche.
pub const PREVIOUS: &str = "Page précédente (Page préc.)";
/// Une page plus loin.
pub const NEXT: &str = "Page suivante (Page suiv.)";
/// La légende.
pub const LEGEND: &str = "Légende";
/// La bulle de la légende, quand son bouton n'est qu'un dessin.
pub const LEGEND_TIP: &str = "Légende (L)";
/// Les adresses.
pub const MASK: &str = "Masquer les adresses";
/// La sortie.
pub const QUIT: &str = "Quitter";
/// La touche de la sortie.
pub const QUIT_KEY: &str = "Échap";
/// Sa bulle, quand la touche n'est pas écrite dans le bouton.
pub const QUIT_TIP: &str = "Quitter (Échap)";
/// Le fichier a changé ailleurs : la question attend la sortie.
pub const CONFLICT: (&str, &str) = (
    "Un autre programme a changé le fichier.",
    "Vous choisirez en quittant.",
);
/// Les adresses n'ont pas pu se cacher.
pub const NOT_MASKED: &str = "Les adresses se voient encore : elles n'ont pas pu être masquées.";
/// Une page ne se dessine pas.
pub const NOT_SHOWN: &str = "Cette page ne peut pas se montrer.";

/// « 2 sur 3 ».
pub fn rank(page: usize, count: usize) -> String {
    format!("{} sur {count}", page + 1)
}

/// La place de la page dans la barre : « 2/3 ».
pub fn short_rank(page: usize, count: usize) -> String {
    format!("{}/{count}", page + 1)
}

/// Ce que dit un lecteur d'écran de la page qui arrive.
pub fn spoken(name: &str, page: usize, count: usize) -> String {
    if count < 2 {
        return "Présentation. Échap pour quitter.".to_owned();
    }
    format!("{name}, {}. Échap pour quitter.", rank(page, count))
}

/// Ce qu'il dit du plan.
pub fn plan(devices: usize) -> String {
    match devices {
        0 => "Plan, aucun équipement".to_owned(),
        1 => "Plan, 1 équipement".to_owned(),
        _ => format!("Plan, {} équipements", crate::texts::count(devices)),
    }
}
