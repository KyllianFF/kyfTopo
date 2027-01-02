//! Exporter le schéma : le masquer, l'écrire dans un autre format hors du fil de la fenêtre, puis le poser sur le disque.
//!
//! Rien ici ne touche le schéma ouvert, son fichier ni l'historique : tout part d'une copie. Les valeurs masquées sont remplacées avant
//! d'écrire, voir [`mask`]. Les phrases sont dans [`texts`].

mod apart;
mod back;
mod drawing;
mod gravity;
mod lacks;
pub mod mask;
mod picture;
mod ranges;
mod readable;
pub mod sheets;
pub mod table;
pub mod texts;
mod told;

use crate::files::{self, Folders, Saving, Unfinished, Version};
use crate::session::Session;
use crate::session::relations::Relations;
use kyf_exchange::to_drawio::{Loss, Place, WriteError};
use kyf_exchange::to_kyfrev;
use kyf_format::{FormatError, Kept};
use kyf_layout::Hints;
use kyf_model::{Document, ModelError, VlanId};
use kyf_scene::theme::Theme;
use kyf_storage::{Cause, Disk, OpenFile, SystemDisk, Versions, Work, safe_stem};
pub use kyf_storage::{Secrecy, StorageError};
pub use lacks::Lacks;
use mask::{Hidden, Left, Mask, Renamed, Sort};
pub use picture::{LEAST_ZOOM, MAX_SIDE, Shot, Sight};
use readable::Readable;
use sheets::{Album, Sheets};
use std::collections::HashSet;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
pub(crate) use table::guarded;
use table::{Listing, Table};

/// Dans quoi l'on exporte.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Format {
    /// Le nôtre.
    Kyftopo,
    /// Celui de kyfRev, pour y revenir. Toujours un nouveau fichier.
    KyfRev,
    /// draw.io.
    DrawIo,
    /// Visio, encore à l'essai.
    Visio,
    /// Une image faite de traits et de textes.
    Svg,
    /// Une image faite de pixels.
    Png,
    /// Des feuilles à imprimer.
    Pdf,
    /// Les équipements, en lignes et en colonnes.
    Csv,
}

impl Format {
    /// Tous, dans l'ordre de la fenêtre.
    pub const ALL: [Self; 8] = [
        Self::Kyftopo,
        Self::KyfRev,
        Self::DrawIo,
        Self::Visio,
        Self::Svg,
        Self::Png,
        Self::Pdf,
        Self::Csv,
    ];

    /// La fin du nom, sans son point.
    pub fn extension(self) -> &'static str {
        match self {
            Self::Kyftopo => files::EXTENSION,
            Self::KyfRev => "json",
            Self::DrawIo => "drawio",
            Self::Visio => "vsdx",
            Self::Svg => "svg",
            Self::Png => "png",
            Self::Pdf => "pdf",
            Self::Csv => "csv",
        }
    }

    /// Vrai pour une image : elle se regarde, et ne se modifie pas.
    pub fn is_picture(self) -> bool {
        matches!(self, Self::Svg | Self::Png)
    }

    /// Vrai s'il ne prend jamais la place d'un fichier : celui d'où vient le schéma a ce que l'import n'a pas repris.
    pub fn is_always_new(self) -> bool {
        self == Self::KyfRev
    }

    /// Vrai si l'on y choisit les pages, toutes cochées d'office.
    pub fn has_pages(self) -> bool {
        matches!(self, Self::DrawIo | Self::Visio | Self::Pdf)
    }

    /// Ce chemin, avec l'extension de ce format. Vrai si elle manquait : Windows a donc parlé d'un autre fichier.
    pub fn complete(self, path: &Path) -> (PathBuf, bool) {
        let end = path.extension();
        if end.is_some_and(|end| end.eq_ignore_ascii_case(self.extension())) {
            return (path.to_owned(), false);
        }
        let mut name = path.as_os_str().to_owned();
        name.push(".");
        name.push(self.extension());
        (name.into(), true)
    }
}

/// Ce qu'une image a derrière elle.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Backdrop {
    /// Le plan en clair, quel que soit le thème de la fenêtre.
    #[default]
    Light,
    /// Le plan dans ce thème, celui de la fenêtre.
    Screen(Theme),
    /// Rien : les couleurs du clair, et l'on voit au travers.
    Clear,
}

/// Ce que l'on demande.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wish {
    /// Le format.
    pub format: Format,
    /// Ce qui ne doit pas sortir.
    pub hidden: Hidden,
    /// Le fond d'une image. Les autres formats n'en tiennent pas compte.
    pub backdrop: Backdrop,
    /// Le VLAN que suivent une image et un PDF : le reste y pâlit. Les autres formats restent entiers, mais un dessin n'a alors pas les
    /// relations, comme l'écran.
    pub following: Option<VlanId>,
    /// Ce qu'un dessin, une image ou un PDF montre des relations. `None` : comme l'écran.
    pub relations: Option<Relations>,
    /// Comment un PDF s'imprime. Un dessin n'en lit que les pages, et les autres formats rien.
    pub sheets: Sheets,
    /// Vrai si les numéros de série et d'inventaire ne doivent pas sortir non plus, ceux des membres d'une pile compris.
    pub hides_numbers: bool,
    /// Ce que liste un tableau. Les autres formats n'en tiennent pas compte.
    pub listing: Listing,
}

impl Wish {
    /// Ce format, avec ceci de masqué et le reste comme au départ. Qui masque les noms ou les adresses masque aussi les numéros : ils disent
    /// de quel équipement il s'agit aussi sûrement qu'eux.
    pub fn new(format: Format, hidden: Hidden) -> Self {
        Self {
            format,
            hidden,
            backdrop: Backdrop::default(),
            following: None,
            relations: None,
            sheets: Sheets::default(),
            hides_numbers: hidden.any(),
            listing: Listing::default(),
        }
    }

    /// Vrai si quelque chose ne doit pas sortir.
    pub fn hides(&self) -> bool {
        self.hidden.any() || self.hides_numbers
    }
}

/// Ce que l'on exporte, tel qu'il est maintenant.
#[derive(Clone)]
pub struct Subject {
    /// Le schéma.
    pub saving: Saving,
    /// Le nom de son onglet.
    pub name: String,
}

/// Pourquoi un schéma ne s'exporte pas.
#[derive(Clone, Debug)]
pub enum Unmade {
    /// Dans un dessin.
    Write(WriteError),
    /// Dans un dessin de ce format : tant de pages n'y tiennent pas.
    TooLarge(Format, usize),
    /// Ses relations, tant que cela, rendent ce dessin trop gros : sans elles, il s'écrit.
    TooManyRelations(Format, usize),
    /// Dans notre format.
    Format(Arc<FormatError>),
    /// Pour kyfRev : une de ses limites est dépassée.
    KyfRev(to_kyfrev::Refusal),
    /// Une fois masqué.
    Model(ModelError),
    /// Rien ne se voit sur le plan : il n'y a pas d'image à en faire.
    Empty,
    /// L'image, avec le code de ce qui n'a pas marché.
    Image(&'static str),
    /// On y a renoncé en chemin. Ne se dit pas.
    Stopped,
    /// Le programme a échoué, sans gêner le schéma.
    Crash,
}

/// Un export prêt, que l'on peut encore changer.
pub struct Made {
    /// Ce qui était demandé.
    pub wish: Wish,
    /// Le schéma tel qu'il sortira.
    pub session: Session,
    /// Le fichier.
    pub bytes: Arc<[u8]>,
    /// Le nom à proposer, valeurs masquées remplacées, sans extension.
    pub name: String,
    /// Combien d'adresses le fichier montre, ou montrerait sans masque.
    pub addresses: usize,
    /// Combien de noms d'équipement.
    pub names: usize,
    /// Ce qui change dans ce format, en phrases.
    pub changes: Vec<String>,
    /// Combien de relations l'écran cache et que l'on peut montrer ici, en une phrase : voir [`Wish::relations`].
    pub relations: Option<String>,
    /// Ce que ce format ne porte pas et que ce schéma a, en une phrase de plus.
    pub lacks: Option<Lacks>,
    /// Vrai si l'une d'elles demande que l'on s'y arrête.
    pub warns: bool,
    /// L'image telle qu'elle sortira. `None` pour les formats qui n'en sont pas.
    pub shot: Option<Shot>,
    /// Les feuilles d'un PDF.
    pub album: Option<Arc<Album>>,
    /// La page que montre l'aperçu d'un fichier qui en a plusieurs : son rang parmi elles, à partir de 0, et leur nombre.
    pub page: Option<(usize, usize)>,
    /// Le tableau d'un CSV.
    pub table: Option<Arc<Table>>,
    /// Combien de numéros de série et d'inventaire le fichier montre, ou montrerait sans masque. Zéro pour un format qui n'en a pas le champ.
    pub numbers: usize,
    /// Ce qui ressemble encore à une valeur masquée.
    pub left: Vec<Left>,
    /// Ce que l'on ne masque pas, en une phrase. À ne montrer que si l'on masque quelque chose.
    pub stays: String,
    /// La même, sans rien abréger : pour le survol et le lecteur d'écran.
    pub stays_whole: String,
}

/// Un export en préparation, sur son fil.
///
/// L'abandonner l'arrête : une grande image prend plusieurs secondes et beaucoup de mémoire.
pub struct Making {
    wish: Wish,
    stops: Arc<AtomicBool>,
    answer: Receiver<Result<Made, Unmade>>,
}

impl Making {
    /// Commence. `sight` : l'écran qui montrera l'aperçu. `wake` est appelé à la fin.
    pub fn start(subject: Subject, wish: Wish, sight: Sight, wake: impl Fn() + Send + 'static) -> Self {
        let (sender, answer) = channel();
        let stops = Arc::new(AtomicBool::new(false));
        let own = Arc::clone(&stops);
        let asked = wish.clone();
        // Sans fil, la réponse est abandonnée avec lui : voir [`Self::answer`].
        let _ = std::thread::Builder::new()
            .name("exporter".to_owned())
            .spawn(move || {
                let stops = || own.load(Ordering::Relaxed);
                let made = catch_unwind(AssertUnwindSafe(|| make(&subject, asked, sight, &stops)));
                // Personne n'écoute plus si l'on a changé d'avis.
                let _ = sender.send(made.unwrap_or(Err(Unmade::Crash)));
                wake();
            });
        Self { wish, stops, answer }
    }

    /// Ce qui est demandé.
    pub fn wish(&self) -> &Wish {
        &self.wish
    }

    /// Ce qu'il a donné, une fois fini.
    pub fn answer(&self) -> Option<Result<Made, Unmade>> {
        match self.answer.try_recv() {
            Ok(answer) => Some(answer),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(Unmade::Crash)),
        }
    }
}

impl Drop for Making {
    fn drop(&mut self) {
        self.stops.store(true, Ordering::Relaxed);
    }
}

/// Une copie masquée, ses étiquettes placées d'après leurs nouveaux textes, qui suit ce VLAN. Par où il passe se relit sur elle : ses
/// étiquettes nomment des équipements. `whole` : le même schéma masqué, avec toutes ses pages ; un VLAN d'une autre page se suit aussi.
fn redrawn(
    (document, whole): (&Document, &Document),
    memory: &Hints,
    following: Option<VlanId>,
    saving: &Saving,
) -> Session {
    let mut own = Session::copied(document.clone(), memory, saving);
    own.follow_in(whole, following);
    if let Some(draft) = own.draft() {
        own.receive(draft.compute());
    }
    own
}

/// Prépare un export. Prend du temps : à appeler hors du fil de la fenêtre. `stops` : vrai si l'on y renonce, demandé à chaque étape.
///
/// # Errors
/// Voir [`Unmade`].
pub fn make(subject: &Subject, wish: Wish, sight: Sight, stops: &dyn Fn() -> bool) -> Result<Made, Unmade> {
    let own;
    let saving = match wish.relations {
        None => &subject.saving,
        asked => {
            own = Saving {
                relations: asked,
                ..subject.saving.clone()
            };
            &own
        }
    };
    let carried;
    let whole = if wish.format == Format::KyfRev {
        carried = Arc::new(back::carried(saving.document()).map_err(Unmade::Model)?);
        &carried
    } else {
        saving.document()
    };
    // Un nom d'une autre page peut se lire sur celle-ci, dans une étiquette ou un titre : on masque ceux de tout le schéma.
    let mut mask = Mask::new(whole, wish.hidden);
    // Ce que l'on compte et ce que l'on propose de masquer se reconnaissent de la même façon.
    let all = Hidden {
        names: false,
        addresses: true,
    };
    going(stops)?;
    let mut probe = Mask::new(whole, all);
    let all_numbers = mask::numbers(whole).count();
    if wish.hides_numbers && all_numbers > 0 {
        mask = mask.with_numbers(whole);
    }
    // Sans numéro dans ce schéma, les masquer seuls ne change rien.
    let is_masked = wish.hidden.any() || wish.hides_numbers && all_numbers > 0;
    going(stops)?;
    // D'ici à la fin, ce qui n'est que sur une page laissée n'existe plus : ni écrit, ni compté, ni dit.
    let apart = apart::left(whole, &wish, saving.page);
    let whole = &apart::reduced(whole, &apart, &wish).map_err(Unmade::Model)?;
    // Seule une image n'a que la page que l'on regarde.
    let has_all = !wish.format.is_picture();
    let sheet;
    let original = if has_all {
        whole
    } else {
        sheet = whole.on_page(saving.page);
        &sheet
    };
    // Un renvoi dit un équipement et une page qui ne sont pas sur celle que l'on dessine : tout se masque, puis on prend la page.
    let entire = if is_masked {
        Arc::new(mask.document(whole, stops)?)
    } else {
        Arc::clone(whole)
    };
    let document = if has_all {
        Arc::clone(&entire)
    } else {
        entire.on_page(saving.page)
    };

    let mut names = original.devices().len();
    let addresses;
    // Où ce format écrit un texte.
    let mut places: HashSet<Place> = HashSet::new();
    let mut has_types = false;
    let (mut shot, mut warns) = (None, wish.format != Format::Kyftopo);
    let (mut album, mut table, mut numbers, mut said) = (None, None, 0, None);
    let (mut session, mut closer) = (None, (false, false));
    let (mut readable, mut page) = (Readable::default(), saving.page);
    let has_numbers;
    let mut named_apart = 0;
    let (mut unseen, offers) = (0, drawing::can_show(saving, &wish, whole));
    let (bytes, mut changes) = match wish.format {
        Format::Kyftopo | Format::KyfRev => {
            let fields = mask::addresses(original).filter(|text| !text.trim().is_empty());
            let fields = fields.count();
            addresses = fields
                + mask::free_texts(original)
                    .filter(|(_, text)| probe.has_address(text))
                    .count();
            // Une adresse qui sert de nom, elle, se voit sur le plan.
            let is_unseen = !original.labels().addresses || mask::has_unseen_address(original);
            let hides = fields > 0 && !wish.hidden.addresses && is_unseen;
            for (place, _) in mask::free_texts(original).filter(|(_, text)| !text.trim().is_empty()) {
                has_types |= place.is_none();
                places.extend(place);
            }
            has_numbers = mask::has_vlan_numbers(original);
            numbers = all_numbers;
            readable = Readable::in_file(original);
            if wish.format == Format::KyfRev {
                let (bytes, mut all) = back::write(saving.document(), &document, is_masked)?;
                if hides {
                    all.insert(0, texts::HIDDEN.to_owned());
                }
                (bytes, all)
            } else {
                let bytes = if is_masked {
                    masked(saving, &document, &mut mask)?
                } else {
                    saving.copied().map_err(unmade)?
                };
                let has_more = saving.kept.is_locked() || has_more(&saving.kept, whole);
                let has_images = original.notes().iter().any(|note| note.image.is_some());
                (
                    bytes,
                    texts::kept(
                        is_masked,
                        has_more,
                        hides,
                        has_images,
                        !original.ignored().is_empty(),
                        whole.page_count(),
                    ),
                )
            }
        }
        Format::DrawIo | Format::Visio => {
            // Tout est déjà masqué : ce qui écrit n'a plus rien à cacher, et rien à laisser passer.
            let drawn = drawing::draw(saving, (whole, &entire), &wish, stops)?;
            page = drawn.page;
            // Seuls comptent les textes que ce dessin écrit : ni les ports qu'il tait, ni une adresse qu'il ne montre pas.
            mask.forget();
            let mut count = 0;
            for (place, text) in drawn.texts() {
                let is_field = place == Place::DeviceAddress;
                count += usize::from(is_field || probe.has_address(text));
                if !text.trim().is_empty() {
                    places.insert(place);
                }
                let is_whole =
                    is_field && wish.hidden.addresses || place == Place::DeviceName && wish.hidden.names;
                if matches!(place, Place::AreaName | Place::NoteText | Place::RelationName) {
                    mask.replacing(|own| own.text(text));
                } else if !is_whole {
                    mask.text(text);
                }
            }
            addresses = count;
            let report = &drawn.report;
            names = report.shown.devices;
            has_numbers = report.shown.numbers > 0;
            let mut more = told::missing(&drawn.sources, report.shown.voices > 0);
            more.extend(crate::relations::left_out(&drawn.sources));
            unseen = drawn.unseen;
            if !offers {
                more.extend(crate::relations::unseen(unseen));
            }
            // Le document la dit non précisée : ce qui écrit ne peut pas la compter.
            let newer = drawn.count_aggregates(|group| !saving.kept.unknown_negotiation(group).is_empty());
            more.extend(texts::newer_negotiations(newer));
            if !wish.hidden.names {
                named_apart = report.count(Loss::DeadExit);
            }
            (drawn.bytes, gravity::sorted(report, more))
        }
        Format::Svg | Format::Png => {
            // Les étiquettes se placent d'après leur texte masqué : leur largeur ne dit rien du vrai.
            let own = redrawn((&document, &entire), &saving.memory, wish.following, saving);
            mask.forget();
            let all = ((&**whole, &**original), &own, &*saving.memory);
            let drawn = picture::draw(all, (&wish, &apart), sight, (&mut mask, &mut probe), stops)?;
            session = Some(own);
            let told = drawn.told;
            unseen = told.unseen();
            named_apart = told.apart;
            (addresses, names) = (told.addresses(), told.names());
            (has_numbers, places) = (told.has_numbers, told.places);
            (shot, warns) = (Some(drawn.shot), drawn.warns);
            closer = (told.has_ports, told.has_speeds);
            let mut all = drawn.changes;
            if !offers {
                all.extend(crate::relations::unseen(unseen));
            }
            (drawn.bytes, all)
        }
        Format::Pdf => {
            mask.forget();
            let printed = sheets::print(saving, (whole, &document), &wish, (&mut mask, &mut probe), stops)?;
            let told = printed.told;
            unseen = told.unseen();
            named_apart = told.apart;
            (addresses, names) = (told.addresses(), told.names());
            (has_numbers, places) = (told.has_numbers, told.places);
            (album, said) = (Some(Arc::new(printed.album)), Some(printed.stays));
            closer = (told.has_ports, told.has_speeds);
            let mut all = texts::lacking(told.waiting, told.cut);
            if !offers {
                all.extend(crate::relations::unseen(unseen));
            }
            (printed.bytes, all)
        }
        Format::Csv if wish.listing == Listing::Addresses => {
            let probes = (&mut mask, &mut probe);
            let own = ranges::list(whole, &document, wish.hidden, probes, stops)?;
            (names, addresses, places) = (own.names, own.addresses, own.places);
            (has_numbers, warns) = (own.has_numbers, false);
            let bytes = own.table.bytes();
            let mut all = own.changes;
            all.extend(texts::risky(own.table.risky()));
            table = Some(Arc::new(own.table));
            (bytes, all)
        }
        Format::Csv => {
            mask.forget();
            let probes = (&mut mask, &mut probe);
            (names, addresses) = table::count(whole, wish.hidden, wish.hides_numbers, probes, stops)?;
            numbers = table::numbers(whole);
            let own = Table::of(&document);
            let bytes = own.bytes();
            let risky = texts::risky(own.risky());
            (table, has_numbers, warns) = (Some(Arc::new(own)), false, false);
            readable = Readable::in_table(whole);
            has_types = whole
                .devices()
                .iter()
                .any(|own| kyf_catalog::find(&own.kind).is_none());
            if whole.pages().iter().any(|page| !page.name.trim().is_empty()) {
                places.insert(Place::PageName);
            }
            let hides = !original.labels().addresses && addresses > 0 && !wish.hidden.addresses;
            // Une adresse qui sert de nom, elle, se voit sur le plan.
            let hides = hides && whole.devices().iter().any(|own| own.shown_address().is_some());
            let mut all: Vec<String> = hides.then(|| texts::HIDDEN.to_owned()).into_iter().collect();
            all.push(texts::LISTED.to_owned());
            all.extend(risky);
            (bytes, all)
        }
    };
    if !has_all && whole.page_count() > 1 {
        changes.insert(0, texts::one_page(&kyf_edit::page_name(whole, saving.page)));
    }
    // Avant tout le reste : c'est ce que l'on montrerait sans le vouloir.
    let named = texts::named_apart(named_apart, wish.format.is_picture());
    changes.splice(0..0, named);
    let lacks = Lacks::of(original, &wish, closer);
    // Le nom proposé est un texte comme un autre : ce qui y reste se dit aussi.
    let name = safe_stem(&mask.text(&subject.name));
    let mut left = mask.left();
    // Seuls les premiers se lisent sans rien ouvrir : les adresses, puis les noms les plus rares. Un nom fréquent se remarque déjà.
    left.sort_by_key(|one| (one.sort != Sort::Address, one.count));
    let names_left = [
        (names > 0 && !wish.hidden.names, "d'équipements"),
        (places.contains(&Place::PortName), "de ports"),
        (places.contains(&Place::AggregateName), "d'agrégats"),
        (places.contains(&Place::VlanName), "de VLAN"),
        (places.contains(&Place::PageName), "de pages"),
        (places.contains(&Place::AreaName), "de zones"),
        (places.contains(&Place::RelationName), "de relations"),
        (has_types, "de types inconnus"),
    ];
    let names_left: Vec<&str> = names_left
        .iter()
        .filter(|(is, _)| *is)
        .map(|(_, own)| *own)
        .collect();
    let has_addresses = addresses > 0 && !wish.hidden.addresses;
    // Ni une image ni un tableau ne portent le titre du schéma, ni un dessin où chaque page a son nom.
    let is_drawing = matches!(wish.format, Format::DrawIo | Format::Visio);
    let is_untitled = is_drawing && whole.page_count() > 1;
    let title = if wish.format.is_picture() || wish.format == Format::Csv || is_untitled {
        ""
    } else {
        document.title()
    };
    let has_notes = places.contains(&Place::NoteText);
    readable.hides_numbers = wish.hides_numbers;
    let details = readable.said();
    let say = |details: &[String]| {
        let notes = (has_notes, details);
        texts::stays(title, &names_left, notes, has_numbers, has_addresses)
    };
    // Un PDF a déjà la sienne, entière : son cartouche et sa légende n'écrivent aucun de ces détails.
    let (stays, stays_whole) = match said {
        Some(said) => (said.clone(), said),
        None => (
            say(&readable::shortened(&details)),
            say(&details.iter().map(|own| (*own).to_owned()).collect::<Vec<_>>()),
        ),
    };
    let pages = match wish.format {
        Format::DrawIo | Format::Visio => drawing::chosen(whole, &wish.sheets.apart),
        Format::KyfRev => (0..whole.page_count()).collect(),
        _ => Vec::new(),
    };
    let rank = pages.iter().position(|own| *own == page);
    let shown = rank
        .filter(|_| whole.page_count() > 1)
        .map(|rank| (rank, pages.len()));
    let session = session.unwrap_or_else(|| {
        // L'aperçu montre la page que l'on regarde, ou la première de celles qui sortent.
        let sheet = Arc::unwrap_or_clone(entire.on_page(page));
        Session::copied(sheet, &saving.drawing(page), saving)
    });
    let relations = crate::relations::unseen(unseen).filter(|_| offers);
    Ok(Made {
        relations,
        wish,
        session,
        bytes: bytes.into(),
        name,
        addresses,
        names,
        changes,
        lacks,
        warns,
        shot,
        album,
        page: shown,
        table,
        numbers,
        left,
        stays,
        stays_whole,
    })
}

/// Arrête tout si l'on y a renoncé.
fn going(stops: &dyn Fn() -> bool) -> Result<(), Unmade> {
    if stops() { Err(Unmade::Stopped) } else { Ok(()) }
}

fn unmade(error: FormatError) -> Unmade {
    Unmade::Format(Arc::new(error))
}

/// Vrai si ce fichier a de l'inconnu en plus des sortes de ses relations, qu'un fichier masqué garde.
fn has_more(kept: &Kept, document: &Document) -> bool {
    if !kept.has_unknown() {
        return false;
    }
    let mut other = kept.clone();
    for own in document.relations() {
        other.forget(&kept.unknown_relation(&own.id));
    }
    other.has_unknown()
}

/// Un fichier de kyfTopo sans les valeurs masquées. Il part du schéma masqué seul : ni les octets du fichier d'avant, ni ce que cette
/// version n'y connaît pas, n'y entrent. Sauf la sorte d'une relation : sans elle, la relation en dirait une autre.
fn masked(saving: &Saving, document: &kyf_model::Document, mask: &mut Mask) -> Result<Vec<u8>, Unmade> {
    let renamed = Renamed::new(document).map_err(Unmade::Model)?;
    let ids = || document.relations().iter().map(|own| &own.id);
    // Un mot que l'on ne connaît pas peut en cacher un que l'on masque : seul passe celui qui a l'air d'une sorte.
    let is_kind =
        |word: &str| word.len() <= 40 && word.bytes().all(|byte| byte.is_ascii_lowercase() || byte == b'-');
    let kinds = saving.kept.kinds(ids());
    let kinds = kinds.without(|word| is_kind(word) && mask.text(word) == word);
    let mut kept = Kept::default();
    kept.forget(&kinds.given(ids().zip(renamed.document.relations().iter().map(|own| &own.id))));
    let document = &renamed.document;
    let mut routes = kyf_format::Routes::new();
    for (page, id, route) in saving.drawn_routes().iter() {
        if let Some(id) = renamed.links.get(id) {
            routes.set(page, id.clone(), *route);
        }
    }
    let bytes = kyf_format::write(document, &kept, &routes, None).map_err(unmade)?;
    if kyf_format::read(&bytes).map_err(unmade)?.document != *document.explicit() {
        return Err(unmade(FormatError::NotWritten));
    }
    Ok(bytes)
}

/// Un fichier à poser.
#[derive(Clone)]
pub struct Order {
    /// Où, extension comprise.
    pub path: PathBuf,
    /// Son contenu.
    pub bytes: Arc<[u8]>,
    /// Le schéma qu'il raconte.
    pub version: Version,
    /// Les fichiers des schémas ouverts, et de ceux que l'on peut rouvrir.
    pub open: Vec<PathBuf>,
    /// Les dessins d'où viennent des schémas.
    pub imported: Vec<PathBuf>,
    /// L'utilisateur accepte de remplacer ce qui porte ce nom.
    pub replaces: bool,
    /// Il ne prend la place d'aucun fichier, même après un oui.
    pub is_always_new: bool,
    /// Si le système chiffre le schéma.
    pub secrecy: Secrecy,
    /// L'utilisateur accepte que le fichier ne soit pas chiffré.
    pub in_clear: bool,
}

/// Pourquoi rien n'est écrit.
#[derive(Clone, Debug)]
pub enum Unwritten {
    /// C'est le fichier d'un schéma ouvert, ou que l'on peut rouvrir.
    Open,
    /// C'est le dessin d'où vient un schéma.
    Imported,
    /// Un fichier porte ce nom, et personne n'a dit de le remplacer.
    Exists,
    /// Un fichier porte ce nom, et cet export n'en remplace aucun.
    Taken,
    /// Le schéma est chiffré, et ce fichier ne le serait pas.
    Unprotected,
    /// Le disque refuse.
    Storage(StorageError),
    /// Le programme a échoué.
    Crash,
}

impl From<StorageError> for Unwritten {
    fn from(error: StorageError) -> Self {
        match error.cause {
            Cause::Exists => Self::Exists,
            Cause::Exposed => Self::Unprotected,
            _ => Self::Storage(error),
        }
    }
}

/// Ce que l'on dit d'un fichier écrit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Done {
    /// Ce qui y est masqué.
    pub hidden: Hidden,
    /// Vrai si ses numéros de série et d'inventaire le sont aussi.
    pub hides_numbers: bool,
    /// Combien de noms, d'adresses, puis de numéros s'y lisent peut-être encore.
    pub left: [usize; 3],
    /// Combien de feuilles. Zéro : il n'en a pas.
    pub sheets: usize,
}

/// Ce qui pose un fichier. Appelé hors du fil de la fenêtre.
pub type Writer = Arc<dyn Fn(&Order) -> Result<(), Unwritten> + Send + Sync>;

/// Le disque de ce poste. Un fichier remplacé va d'abord dans les versions de `folders` ; sans elles, rien ne se remplace.
pub fn writer(folders: Option<Folders>) -> Writer {
    let versions = folders.map(|folders| folders.versions);
    Arc::new(move |order| write(&SystemDisk, versions.as_deref(), order))
}

/// Pose un fichier par le même chemin que les nôtres : écrit à côté, relu, puis mis à sa place. `versions` : leur dossier.
///
/// Un effacement coupé a pu laisser sa marque à cette place : un fichier y est de nouveau, et ses versions ne doivent pas s'effacer.
fn write<D: Disk>(disk: &D, versions: Option<&Path>, order: &Order) -> Result<(), Unwritten> {
    let path = &order.path;
    spare(disk, order)?;
    let secrecy = if order.in_clear {
        Secrecy::Ordinary
    } else {
        order.secrecy
    };
    let (work, revision) = (Work::start(), order.version.number());
    let there = match OpenFile::open(disk, path, work) {
        Ok((file, _)) => Some(file),
        Err(error) if matches!(error.cause, Cause::Missing | Cause::Unreachable) => None,
        Err(error) => return Err(Unwritten::Storage(error)),
    };
    let Some(mut file) = there else {
        spare(disk, order)?;
        let made = OpenFile::create(disk, path, &order.bytes, revision, work, secrecy);
        return match made {
            Ok((file, _)) => {
                if let Some(versions) = versions {
                    Unfinished::new(versions.to_owned()).seen(disk, file.target());
                }
                Ok(())
            }
            Err(error) if error.cause == Cause::RightsLost && secrecy == Secrecy::Encrypted => {
                Err(Unwritten::Unprotected)
            }
            Err(error) => Err(error.into()),
        };
    };
    if order.is_always_new {
        return Err(Unwritten::Taken);
    }
    let Some(versions) = versions.filter(|_| order.replaces) else {
        return Err(Unwritten::Exists);
    };
    // Un schéma chiffré ne part pas en clair : l'écriture s'y refuse d'elle-même.
    file.protect(order.secrecy, order.in_clear);
    // Lire le fichier a pu prendre du temps : un lien a pu changer depuis.
    spare(disk, order)?;
    // Avant d'écrire : ce fichier-là va dans les versions, et un arrêt juste après l'y perdrait.
    Unfinished::new(versions.to_owned()).seen(disk, file.target());
    file.save(disk, &Versions::new(versions.to_owned()), &order.bytes, revision)?;
    Ok(())
}

/// Refuse la place d'un schéma ouvert, et celle du dessin d'où il vient.
fn spare<D: Disk>(disk: &D, order: &Order) -> Result<(), Unwritten> {
    let holds = |all: &[PathBuf]| all.iter().any(|own| is_same(disk, own, &order.path));
    if holds(&order.open) {
        return Err(Unwritten::Open);
    }
    if holds(&order.imported) {
        return Err(Unwritten::Imported);
    }
    Ok(())
}

/// Vrai si ces deux chemins mènent au même fichier, même par un lien ou un autre nom.
fn is_same<D: Disk>(disk: &D, one: &Path, other: &Path) -> bool {
    let lower = |path: &Path| files::shown_path(path).to_string_lossy().to_lowercase();
    if lower(one) == lower(other) {
        return true;
    }
    // Un nom libre n'est le fichier de personne.
    let Ok(identity) = disk.identity(other) else {
        return false;
    };
    disk.identity(one).is_ok_and(|own| own == identity)
        || disk
            .resolve(one)
            .is_ok_and(|own| disk.resolve(other).is_ok_and(|other| own == other))
}

/// Une écriture en cours, sur son fil. L'abandonner ne l'arrête pas : un fichier ne reste pas à moitié écrit.
pub struct Writing {
    order: Order,
    answer: Receiver<Result<(), Unwritten>>,
}

impl Writing {
    /// Commence. `wake` est appelé à la fin.
    pub fn start(order: Order, writer: Writer, wake: impl Fn() + Send + 'static) -> Self {
        let (sender, answer) = channel();
        let own = order.clone();
        let _ = std::thread::Builder::new()
            .name("écrire".to_owned())
            .spawn(move || {
                let done = catch_unwind(AssertUnwindSafe(|| writer(&own)));
                let _ = sender.send(done.unwrap_or(Err(Unwritten::Crash)));
                wake();
            });
        Self { order, answer }
    }

    /// Ce qui s'écrit.
    pub fn order(&self) -> &Order {
        &self.order
    }

    /// Ce que cela a donné, une fois fini.
    pub fn answer(&self) -> Option<Result<(), Unwritten>> {
        match self.answer.try_recv() {
            Ok(answer) => Some(answer),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(Unwritten::Crash)),
        }
    }
}

#[cfg(test)]
mod tests;
