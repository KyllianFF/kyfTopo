//! Les phrases de l'accueil et des versions précédentes (planches 3A, 3D et 3H).

use crate::file_texts::Clock;
use kyf_model::shorten;
use std::time::Duration;

/// Le volet de gauche.
pub const START: &str = "Commencer";
/// Son bouton principal.
pub const NEW: &str = "Nouveau schéma";
/// Le même, en fenêtre étroite.
pub const NEW_SHORT: &str = "Nouveau";
/// Choisir un fichier.
pub const OPEN: &str = "Ouvrir un fichier…";
/// Lire le dessin d'un autre programme. Le même texte partout.
pub const IMPORT: &str = "Importer draw.io ou Visio…";
/// Au-dessus des modèles.
pub const MODELS: &str = "Depuis un modèle";
/// Le bouton qui les montre, au premier lancement.
pub const FROM_MODEL: &str = "Depuis un modèle…";
/// Le titre de la liste.
pub const RECENT: &str = "Récents";
/// Le champ de recherche.
pub const SEARCH: &str = "Chercher…";
/// Son nom, pour un lecteur d'écran.
pub const SEARCH_NAME: &str = "Chercher un schéma";
/// Le reste des commandes, en fenêtre étroite.
pub const MORE: &str = "Ouvrir, importer, modèles";
/// Les colonnes : le nom, les équipements, la date.
pub const COLUMNS: [&str; 3] = ["Schéma", "Équip.", "Modifié"];
/// La recherche n'a rien donné.
pub const NOTHING: &str = "Aucun schéma trouvé.";
/// De quoi en sortir.
pub const CLEAR: &str = "Effacer la recherche";
/// Plus un récent, mais des schémas ouverts : ce n'est pas le premier lancement.
pub const NONE_RECENT: &str = "Aucun fichier récent. Les schémas ouverts sont dans les onglets.";
/// Le premier lancement.
pub const NONE_YET: &str = "Aucun schéma pour l'instant";
/// Ce qu'il dit.
pub const NONE_TEXT: &str =
    "Un schéma est un fichier ordinaire, rangé où vous voulez. Il apparaîtra ici une fois ouvert.";
/// Sa dernière ligne.
pub const DROP: &str = "Ou déposez un fichier dans cette fenêtre.";
/// La bulle de la flèche qui mène ici.
pub const BACK: &str = "Accueil. Le schéma reste ouvert";

/// Sous le nom d'un schéma sans fichier.
pub const NO_FILE: &str = "Pas encore de fichier";
/// Sous le nom d'un schéma d'un dossier partagé.
pub const SHARED: &str = "Dossier partagé, lu seulement au clic";
/// Sous le nom d'un schéma d'un dossier en ligne.
pub const ONLINE: &str = "Dossier en ligne";
/// Sous le nom d'un fichier parti.
pub const MISSING: &str = "Fichier introuvable";
/// Le même, quand un travail qui n'y est pas est gardé sur ce poste.
pub const MISSING_DRAFT: &str = "Fichier introuvable · un brouillon est gardé";
/// Sous le nom d'un fichier qui est là, mais qui n'a pas tout le travail.
pub const UNSAVED: &str = "Changements non enregistrés";
/// Sous le nom d'un fichier qui tarde à s'ouvrir.
pub const OPENING: &str = "Ouverture…";
/// Sous le nom d'un fichier dont le partage ne répond pas.
pub const SILENT: &str = "Ne répond pas";
/// Sa ligne est partie, mais sa place reste tant que la souris est sur la liste.
pub const LEFT: &str = "N'est plus dans la liste";

/// Dans l'aperçu d'un fichier parti.
pub const LAST_KNOWN: &str = "Fichier introuvable. Voici son dernier dessin connu.";
/// Dans l'aperçu d'un brouillon qui a un fichier.
pub const DRAFT_KEPT: &str =
    "Voici le brouillon gardé sur ce poste. Son fichier n'a pas tous ces changements.";
/// Le même, quand ce fichier n'est plus là.
pub const DRAFT_ALONE: &str = "Fichier introuvable. Voici le brouillon gardé sur ce poste.";
/// À la place du dessin, quand il n'y en a pas : le titre, puis la phrase.
pub const NO_PICTURE: [&str; 2] = [
    "Pas d'aperçu sur ce poste",
    "Il sera gardé quand vous ouvrirez le schéma. D'ici là, le fichier n'est pas lu.",
];
/// Et quand il n'y en aura jamais.
pub const PROTECTED: &str = "Pas d'aperçu : ce schéma est protégé.";
/// Sur « Revenir à cette version », grisé.
pub const CANNOT_GO_BACK: &str = "Lecture seule : rien ne peut changer ici.";

/// Les lignes du menu d'un schéma.
pub mod menu {
    /// L'ouvrir.
    pub const OPEN: &str = "Ouvrir";
    /// Reprendre le travail que son fichier n'a pas.
    pub const DRAFT: &str = "Rouvrir le brouillon";
    /// S'il a déjà son onglet.
    pub const SHOW: &str = "Aller à son onglet";
    /// Si son fichier est parti.
    pub const FIND: &str = "Chercher le fichier…";
    /// Le garder en haut.
    pub const PIN: &str = "Épingler en haut";
    /// Le contraire.
    pub const UNPIN: &str = "Ne plus épingler";
    /// L'oublier. Le fichier reste.
    pub const FORGET: &str = "Retirer de la liste";
    /// La Corbeille de Windows.
    pub const TRASH: &str = "Mettre à la Corbeille";
    /// Sans retour.
    pub const DESTROY: &str = "Supprimer pour de bon…";
    /// Sans retour non plus, quand le fichier n'existe sûrement plus : ses versions, son brouillon et son aperçu.
    pub const CLEAR: &str = "Effacer ce que ce poste garde…";
    /// Laisser un travail sans fichier.
    pub const SET_ASIDE: &str = "Écarter";
    /// Pourquoi « Ouvrir son dossier » est grisé.
    pub const NO_FOLDER: &str = "Ce dossier n'est plus là";
    /// Pourquoi tout est grisé.
    pub const GONE: &str = "Ce schéma n'est plus dans la liste";
}

/// Combien d'équipements, en toutes lettres.
pub fn devices(count: usize) -> String {
    crate::file_texts::devices_of(count)
}

/// « 21 équipements · modifié hier à 17 h 05 ».
pub fn changed(count: Option<usize>, time: Option<Duration>, clock: Clock<'_>) -> String {
    joined(count, time.map(|time| format!("modifié {}", clock.at(time))))
}

/// « 8 équipements · vu le 3 déc. », pour un fichier parti.
pub fn seen(count: Option<usize>, time: Option<Duration>, clock: Clock<'_>) -> String {
    joined(count, time.map(|time| format!("vu {}", dated(time, clock))))
}

/// « 8 équipements · dossier partagé ».
pub fn shared(count: Option<usize>) -> String {
    joined(count, Some("dossier partagé".to_owned()))
}

/// « Dossier en ligne · modifié le 30 nov. » : pourquoi il n'y a pas d'aperçu.
pub fn unseen(place: &str, time: Option<Duration>, clock: Clock<'_>) -> String {
    match time {
        Some(time) => format!("{place} · modifié {}", dated(time, clock)),
        None => place.to_owned(),
    }
}

/// « 6 équipements · brouillon d'hier à 17 h 05 ».
pub fn draft(count: usize, time: Duration, clock: Clock<'_>) -> String {
    let when = clock.when(time);
    let when = match clock.age(time).0 {
        0 => format!("de {when}"),
        1 => format!("d'{when}"),
        _ => format!("du {}", when.trim_start_matches("le ")),
    };
    joined(Some(count), Some(format!("brouillon {when}")))
}

/// « Aperçu du 15 déc. Le fichier a pu changer. »
pub fn aged(time: Duration, clock: Clock<'_>) -> String {
    let day = clock.day(time);
    let day = match clock.age(time).0 {
        0 => format!("de {day}"),
        1 => format!("d'{day}"),
        _ => format!("du {day}"),
    };
    // Un mois abrégé porte déjà son point.
    let point = if day.ends_with('.') { "" } else { "." };
    format!("Aperçu {day}{point} Le fichier a pu changer.")
}

/// « à 14 h 32 », « hier », « le 3 déc. ».
fn dated(time: Duration, clock: Clock<'_>) -> String {
    let day = clock.day(time);
    match clock.age(time).0 {
        0 => format!("à {day}"),
        1 => day,
        _ => format!("le {day}"),
    }
}

fn joined(count: Option<usize>, rest: Option<String>) -> String {
    match (count.map(devices), rest) {
        (Some(count), Some(rest)) => format!("{count} · {rest}"),
        (Some(count), None) => count,
        (None, Some(rest)) => {
            let mut letters = rest.chars();
            let first: String = letters.next().into_iter().flat_map(char::to_uppercase).collect();
            format!("{first}{}", letters.as_str())
        }
        (None, None) => String::new(),
    }
}

/// Un dossier sans ce que tout le monde sait déjà : « Documents\Schémas », et non « C:\Users\…\Documents\Schémas ».
pub fn folder(path: &str) -> String {
    let mut parts = path.splitn(4, '\\');
    let own = match (parts.next(), parts.next(), parts.next(), parts.next()) {
        (Some(disk), Some(users), Some(_), Some(rest))
            if disk.len() == 2 && users.eq_ignore_ascii_case("Users") =>
        {
            rest
        }
        _ => path,
    };
    own.to_owned()
}

/// La ligne qui montre tous les schémas sans fichier.
pub fn more_drafts(count: usize) -> String {
    if count == 1 {
        "1 autre sans fichier".to_owned()
    } else {
        format!("{count} autres sans fichier")
    }
}

/// Le nom du bouton d'une ligne.
pub fn actions(name: &str) -> String {
    format!("Autres actions sur «\u{a0}{name}\u{a0}»")
}

/// Le nom de l'aperçu.
pub fn picture(name: &str) -> String {
    format!("Aperçu de «\u{a0}{name}\u{a0}»")
}

/// Le nom, entre guillemets, comme il commence une phrase.
pub fn quoted(name: &str) -> String {
    format!("«\u{a0}{}\u{a0}»", shorten(name, 60).0)
}

/// Après « Retirer de la liste ».
pub const FORGOTTEN: &str = " retiré de la liste. Le fichier n'a pas changé.";
/// Après « Écarter ».
pub const PUT_ASIDE: &str = " écarté.";

/// Plusieurs lignes retirées d'affilée : « Annuler » les rend toutes. `files` : ce sont tous des fichiers.
pub fn many_removed(count: usize, files: bool) -> String {
    if files {
        format!("{count} schémas retirés de la liste. Les fichiers n'ont pas changé.")
    } else {
        format!("{count} schémas retirés de la liste.")
    }
}

/// L'écran des versions.
pub const VERSIONS: &str = "Versions précédentes";
/// Ses deux groupes.
pub const TODAY: &str = "Aujourd'hui";
/// Le second.
pub const EARLIER: &str = "Plus tôt";
/// L'état du schéma ouvert.
pub const NOW: &str = "Maintenant";
/// Il n'y en a pas d'autre.
pub const NO_VERSION: &str = "Pas encore d'autre version.";
/// Leur dossier ne s'est pas laissé lire.
pub const UNREADABLE_VERSIONS: &str = "Les versions n'ont pas pu être lues.";
/// Ferme le panneau.
pub const CLOSE: &str = "Fermer les versions";

/// Les mois, en entier.
const MONTHS: [&str; 12] = [
    "janvier",
    "février",
    "mars",
    "avril",
    "mai",
    "juin",
    "juillet",
    "août",
    "septembre",
    "octobre",
    "novembre",
    "décembre",
];

/// L'heure d'une version : « 11 h 05 », « Hier, 17 h 40 », « 24 décembre ».
pub fn version(time: Duration, clock: Clock<'_>) -> String {
    let (age, then) = clock.age(time);
    match age {
        0 => then.time(),
        1 => format!("Hier, {}", then.time()),
        _ => {
            let month = MONTHS.get(usize::from(then.month).wrapping_sub(1)).unwrap_or(&"");
            let first = if then.day == 1 { "er" } else { "" };
            let year = if then.year == clock.now.year {
                String::new()
            } else {
                format!(" {}", then.year)
            };
            format!("{}{first} {month}{year}", then.day)
        }
    }
}

/// Vrai pour une version du jour : elle va dans le premier groupe.
pub fn is_today(time: Duration, clock: Clock<'_>) -> bool {
    clock.age(time).0 == 0
}

/// Le nom des versions d'un schéma, pour un lecteur d'écran.
pub fn versions_of(name: &str) -> String {
    format!("Versions précédentes de «\u{a0}{name}\u{a0}»")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file_texts::Moment;

    #[test]
    fn un_dossier_se_lit_sans_le_nom_de_la_personne() {
        assert_eq!(
            folder(r"C:\Users\camille\Documents\Schémas"),
            r"Documents\Schémas"
        );
        assert_eq!(folder(r"C:\Users\camille"), r"C:\Users\camille");
        assert_eq!(folder(r"D:\Plans\Users\nord"), r"D:\Plans\Users\nord");
    }

    #[test]
    fn les_dates_s_ecrivent_comme_sur_les_planches() {
        const DAY: u64 = 86_400;
        // Le 31 décembre 2026 à 14 h 32, à Greenwich.
        let today = 20_818 * DAY + 14 * 3600 + 32 * 60;
        let ago = |days: u64, hour: u64, minute: u64| {
            Duration::from_secs((20_818 - days) * DAY + hour * 3600 + minute * 60)
        };
        let clock = Clock {
            now: Moment::utc(Duration::from_secs(today)),
            local: &Moment::utc,
        };
        let plain = |text: String| text.replace('\u{a0}', " ");
        let times = [ago(0, 11, 5), ago(1, 17, 5), ago(7, 9, 0), ago(400, 9, 0)];
        let days = times.map(|time| plain(clock.day(time)));
        assert_eq!(days, ["11 h 05", "hier", "24 déc.", "26 nov. 2025"]);
        let drafts = times.map(|time| plain(draft(6, time, clock)));
        assert_eq!(drafts[0], "6 équipements · brouillon de 11 h 05");
        assert_eq!(drafts[1], "6 équipements · brouillon d'hier à 17 h 05");
        assert_eq!(drafts[2], "6 équipements · brouillon du 24 déc. à 9 h 00");
        assert_eq!(
            plain(changed(Some(1), Some(times[1]), clock)),
            "1 équipement · modifié hier à 17 h 05"
        );
        assert_eq!(
            plain(seen(Some(8), Some(times[2]), clock)),
            "8 équipements · vu le 24 déc."
        );
        assert_eq!(
            plain(unseen(ONLINE, Some(times[2]), clock)),
            "Dossier en ligne · modifié le 24 déc."
        );
        assert_eq!(unseen(ONLINE, None, clock), "Dossier en ligne");
        assert_eq!(plain(seen(None, Some(times[1]), clock)), "Vu hier");
        assert_eq!(
            plain(aged(times[2], clock)),
            "Aperçu du 24 déc. Le fichier a pu changer."
        );
        assert_eq!(
            plain(aged(times[1], clock)),
            "Aperçu d'hier. Le fichier a pu changer."
        );
        let versions = times.map(|time| plain(version(time, clock)));
        let wanted = ["11 h 05", "Hier, 17 h 05", "24 décembre", "26 novembre 2025"];
        assert_eq!(versions, wanted);
    }
}
