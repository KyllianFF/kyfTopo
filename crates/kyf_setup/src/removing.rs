//! Ce que dit chaque page du désinstallateur.

use crate::installing::{Home, LOOK_FOR_IT, UNBOUND, blame, missed, raised, reasons, steps};
use crate::leaving::{Act, Leaving, Page};
use crate::sheet::{Block, Check, Plan, Press, Sheet, Tone, Word, plain, size};
use crate::trail;
use kyf_install::{Item, Kept, Removed, Step, Stop};
use kyf_ui::widgets::{Glyph, Look};
use std::path::Path;

const SAFE: &str = "Vos schémas ne sont pas touchés.";

const STEPS: [(Step, &str); 3] = [
    (Step::Shortcuts, "Raccourcis retirés"),
    (Step::Associations, "Liens avec les fichiers retirés"),
    (Step::Erase, "Retrait de kyfTopo"),
];

/// La page du désinstallateur, telle qu'elle est maintenant.
pub fn sheet(leaving: &Leaving, home: &Home) -> Sheet<Act> {
    let version = leaving.farewell.as_ref().and_then(|farewell| farewell.version);
    let version = version.map_or_else(
        || env!("CARGO_PKG_VERSION").to_owned(),
        |version| version.to_string(),
    );
    let page = |title: &str| Sheet::new(title, Plan::Wired(1.0), &version);
    let close = Press::new("Annuler", Act::Close);
    match &leaving.page {
        Page::Looking => page("Un instant")
            .text("kyfTopo regarde ce qu'il y a à retirer.")
            .press(close),
        Page::Ask => ask(leaving, home, page("Désinstaller kyfTopo")),
        Page::List => {
            let paths = leaving.schemas.paths.iter().map(|path| home.shown(path));
            let sheet = page("Vos schémas récents").text("Aucun ne sera supprimé.");
            let rows = paths.map(|path| Block::Text(vec![Word::Mono(path)]));
            rows.fold(sheet, Sheet::block)
                .press(Press::new("Retour", Act::Back))
        }
        Page::Working => {
            let progress = leaving.progress;
            let left = 1.0 - f32::from(progress.percent) / 100.0;
            let title = "Désinstallation en cours";
            let mut sheet = Sheet::new(title, Plan::Wired(left), &version);
            sheet.percent = Some(progress.percent);
            sheet
                .block(steps(&STEPS, progress.step))
                .block(Block::Rule)
                .text(SAFE)
        }
        Page::Waiting => missed(
            leaving.cannot_run,
            LOOK_FOR_IT,
            waiting(leaving, page("kyfTopo est ouvert")).block(Block::Strip(
                Glyph::Clock,
                Tone::Plain,
                plain("En attente de la fermeture"),
            )),
        )
        .press(close)
        .press(Press::main("Aller à kyfTopo", Act::Open)),
        Page::Done(removed) => done(leaving, home, removed, &version),
        Page::Stopped(stop) => stopped(stop, page),
        Page::Stuck => page("Windows n'a pas pu continuer")
            .with(Glyph::Alert, Tone::Alert)
            .text(format!("{UNBOUND} {SAFE}"))
            .press(Press::new("Fermer", Act::Close))
            .press(Press::main("Réessayer", Act::Remove)),
        Page::Raised => raised(
            page,
            "Le désinstallateur",
            "kyfTopo est installé pour vous seul : ces droits ne servent pas.",
        )
        .press(Press::main("Fermer", Act::Close)),
    }
}

/// `Documents\Schémas` : les deux derniers noms suffisent à le retrouver.
pub(crate) fn near(folder: &Path, home: &Home) -> String {
    let text = folder.to_string_lossy();
    let profile = home.profile.as_ref().map(|profile| profile.to_string_lossy());
    let inside = profile.and_then(|profile| trail::below(&text, &profile));
    match inside {
        // Le dossier du compte lui-même : pas de nom à dire.
        Some("") => home.shown(folder),
        inside => inside.unwrap_or(&text).to_owned(),
    }
}

fn ask(leaving: &Leaving, home: &Home, sheet: Sheet<Act>) -> Sheet<Act> {
    let data = leaving.farewell.as_ref().map(|farewell| &farewell.data);
    let bytes = data.map_or(0, |data| data.size);
    let is_elsewhere = data.is_some_and(|data| data.is_elsewhere);
    let is_known = leaving
        .farewell
        .as_ref()
        .is_none_or(|farewell| farewell.version.is_some());
    let drafts = leaving.drafts();
    let keeps = leaving.keeps;
    let note = match (is_elsewhere, bytes, keeps) {
        (true, ..) => "Leur dossier est un lien vers un autre endroit : ils y restent.".to_owned(),
        (_, 0, _) => "Il n'y en a pas encore.".to_owned(),
        (_, _, true) => format!("{}. Vous les retrouverez si vous réinstallez.", size(bytes)),
        _ => format!("{} seront supprimés pour de bon.", size(bytes)),
    };
    let mut sheet = sheet
        .block(Block::Head("Vos schémas restent où ils sont".into(), None))
        .block(Block::Text(schemas(leaving, home)))
        .block(Block::Rule)
        .block(Block::Head("Ce qui part".into(), None))
        .text(if is_known {
            "kyfTopo, ses raccourcis et ses liens avec les fichiers .kyftopo, .drawio et .vsdx."
        } else {
            "Ses raccourcis et ses liens avec les fichiers. kyfTopo ne reconnaît plus ses fichiers : ils restent dans leur dossier."
        })
        .block(Block::Rule)
        .block(Block::Checks(vec![Check {
            name: "Garder mes réglages, mes versions et mes brouillons".into(),
            note: Some(note),
            is_on: keeps,
            is_strong: true,
            act: Act::ToggleKeep,
        }]));
    if leaving.has_changed {
        sheet = sheet.block(Block::Strip(
            Glyph::Warning,
            Tone::Warning,
            vec![
                Word::Strong("Vos brouillons ont changé. ".into()),
                Word::Plain("Rien n'est encore retiré.".into()),
            ],
        ));
    }
    if !keeps && drafts > 0 {
        let (said, link) = match drafts {
            1 => (
                "Un brouillon n'a pas été repris. ".to_owned(),
                "Le reprendre d'abord",
            ),
            many => (
                format!("{many} brouillons n'ont pas été repris. "),
                "Les reprendre d'abord",
            ),
        };
        sheet = sheet.block(Block::Strip(
            Glyph::Warning,
            Tone::Warning,
            vec![Word::Strong(said), Word::Link(link.into(), Act::Open)],
        ));
    }
    sheet = missed(
        leaving.cannot_run,
        "Cochez la case pour garder vos brouillons.",
        sheet,
    );
    if keeps {
        sheet
            .press(Press::new("Annuler", Act::Close))
            .press(Press::main("Désinstaller", Act::Remove))
    } else {
        let mut remove = Press::new("Désinstaller et supprimer", Act::Remove);
        remove.look = Look::Danger;
        sheet.press(remove).press(Press::main("Annuler", Act::Close))
    }
}

/// kyfTopo se ferme sans rien demander : ce qui n'est pas enregistré devient un brouillon. Il part avec les réglages, après avoir été montré.
fn waiting(leaving: &Leaving, page: Sheet<Act>) -> Sheet<Act> {
    let is_elsewhere = leaving
        .farewell
        .as_ref()
        .is_some_and(|farewell| farewell.data.is_elsewhere);
    let page = page.with(Glyph::Screen, Tone::Warning);
    if leaving.keeps || is_elsewhere {
        page.text("Fermez-le quand vous voulez : votre travail est gardé.")
            .text("Le retrait reprendra tout seul.")
    } else {
        page.text("Enregistrez d'abord ce que vous voulez garder, puis fermez-le : les brouillons seront supprimés.")
            .text("Le retrait reprendra ensuite. Un nouveau brouillon vous sera d'abord montré.")
    }
}

fn schemas(leaving: &Leaving, home: &Home) -> Vec<Word<Act>> {
    let folders = leaving.schemas.folders();
    let Some(first) = folders.first() else {
        return plain("kyfTopo ne supprime jamais un schéma.");
    };
    let count = match leaving.schemas.paths.len() {
        1 => "1 schéma récent, dans ".to_owned(),
        many => format!("{many} schémas récents, dans "),
    };
    let more = match folders.len() - 1 {
        0 => ". ".to_owned(),
        1 => " et un autre dossier. ".to_owned(),
        more => format!(" et {more} autres dossiers. "),
    };
    vec![
        Word::Plain(count),
        Word::Mono(near(first, home)),
        Word::Plain(more),
        Word::Link("Voir la liste".into(), Act::List),
    ]
}

fn done(leaving: &Leaving, home: &Home, removed: &Removed, version: &str) -> Sheet<Act> {
    let paths = &leaving.schemas.paths;
    let folder = paths.first().and_then(|path| trail::folder(path));
    // Ceux du même dossier : son nom est écrit dessous.
    let beside = paths.iter().filter(|path| trail::folder(path) == folder);
    let names = beside.filter_map(|path| Some(trail::name(path)?.to_owned()));
    let plan = Plan::Files(
        names.take(3).collect(),
        folder.map_or_else(String::new, |folder| near(folder, home)),
    );
    let has = |kept: Kept| removed.kept.contains(&kept);
    let data = leaving.farewell.as_ref().map(|farewell| &farewell.data);
    let rest = match (leaving.keeps, has(Kept::PersonalData)) {
        // Il n'y en avait pas.
        _ if data.is_none_or(|data| data.size == 0 && !data.is_elsewhere) => "",
        (true, _) => " Vos réglages, vos versions et vos brouillons sont gardés.",
        (false, false) => " Vos réglages, vos versions et vos brouillons sont supprimés.",
        (false, true) if data.is_some_and(|data| data.is_elsewhere) => {
            " Vos réglages restent où ils sont : leur dossier est un lien vers un autre endroit."
        }
        (false, true) => " Une partie de vos réglages n'a pas pu être supprimée.",
    };
    let safe = format!("Vos schémas sont toujours dans leurs dossiers.{rest}");
    let mut sheet = if has(Kept::File(Item::Program)) {
        Sheet::new("Le programme kyfTopo reste là", plan, version)
            .with(Glyph::Warning, Tone::Warning)
            .text("kyfTopo ne reconnaît plus ses fichiers, et n'efface jamais un fichier inconnu. Le reste est retiré.")
            .text(safe)
    } else {
        Sheet::new("kyfTopo est retiré", plan, version).text(safe)
    };
    // Rien ne s'affirme au-delà de ce que le moteur a laissé.
    for (kept, place) in [
        (Kept::StartMenu, "dans le menu Démarrer"),
        (Kept::Desktop, "sur le Bureau"),
    ] {
        if has(kept) {
            let said =
                format!("Le raccourci reste {place} : Windows refuse de l'effacer. Supprimez-le vous-même.");
            sheet = sheet.block(Block::Strip(Glyph::Info, Tone::Plain, plain(said)));
        }
    }
    let files = Item::ALL.into_iter().filter(|item| has(Kept::File(*item)));
    let files: Vec<_> = files.map(Item::name).collect();
    let said = match &files[..] {
        [] if has(Kept::Folder) => {
            "Son dossier contient autre chose, ou ne répond pas : il reste là.".to_owned()
        }
        [] => String::new(),
        [one] => format!("{one} n'est pas reconnu : il reste dans son dossier."),
        [all @ .., last] => format!(
            "{} et {last} ne sont pas reconnus : ils restent dans leur dossier.",
            all.join(", ")
        ),
    };
    if !said.is_empty() {
        sheet = sheet.block(Block::Strip(Glyph::Info, Tone::Plain, plain(said)));
        if let Some(farewell) = &leaving.farewell {
            let folder = home.shown(&farewell.folder);
            sheet = sheet.block(Block::Rows(vec![("Dossier".into(), vec![Word::Mono(folder)])]));
        }
    }
    if let Some(folder) = folder.filter(|_| leaving.cannot_show) {
        let path = Word::Mono(home.shown(folder));
        sheet = sheet.trouble("Windows n'a pas pu ouvrir ce dossier.", path);
    }
    if !leaving.schemas.paths.is_empty() {
        sheet = sheet.press(Press::new("Ouvrir mes schémas", Act::Folder).with(Glyph::Folder));
    }
    sheet.press(Press::main("Fermer", Act::Close))
}

fn stopped(stop: &Stop, page: impl Fn(&str) -> Sheet<Act>) -> Sheet<Act> {
    let close = Press::new("Fermer", Act::Close);
    let only_close = Press::main("Fermer", Act::Close);
    let again = Press::main("Réessayer", Act::Remove);
    match stop {
        Stop::NotInstalled => page("kyfTopo n'est plus installé ici")
            .with(Glyph::Info, Tone::Plain)
            .text(format!("Il a sans doute déjà été retiré. {SAFE}"))
            .press(only_close),
        Stop::Busy => page("Une installation est en cours")
            .with(Glyph::Clock, Tone::Warning)
            .text("Un autre programme installe ou retire kyfTopo. Laissez-le finir, puis réessayez.")
            .press(close)
            .press(again),
        Stop::Failed(failure) => {
            let (why, _) = reasons(failure.error.cause);
            page("Le retrait n'a pas abouti")
                .with(Glyph::Alert, Tone::Alert)
                .text(format!("{why} Réessayer retire ce qui reste. {SAFE}"))
                .block(blame(failure))
                .press(Press::aside("Copier le détail", Act::CopyDetail).with(Glyph::Copy))
                .press(close)
                .press(again)
        }
        _ => page("Le retrait ne peut pas se faire")
            .with(Glyph::Alert, Tone::Alert)
            .text(format!(
                "Relancez-le depuis les Paramètres de Windows, « Applications installées ». {SAFE}"
            ))
            .press(only_close),
    }
}
