//! Le schéma en image : tout le plan, tel qu'il se voit à 100 %.
//!
//! L'image part de la copie masquée, étiquettes replacées d'après leurs nouveaux textes. Ce que l'on en dit se compte sur les étiquettes
//! qu'elle écrit vraiment.

use super::mask::Mask;
use super::{Backdrop, Format, Unmade, Wish, going, texts};
use crate::following::Passing;
use crate::session::Session;
use kyf_exchange::to_drawio::Place;
use kyf_layout::{Hints, Signs, Texts, cable_labels_of, device_label};
use kyf_model::{Document, ObjectId};
use kyf_render::{Ground, Picture, Pixels, RenderError};
use kyf_scene::exit::{FULL_FROM, Form};
use kyf_scene::font::Face;
use kyf_scene::label::{Owner, TEXT_SIZE};
use kyf_scene::theme::Theme;
use kyf_scene::{Point, Scene, Shape, View};
use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap, HashSet};

/// Le plus grand côté d'un PNG, en pixels. Au-delà, des programmes courants ne l'ouvrent plus.
pub const MAX_SIDE: u32 = 8_000;
/// Pixels d'un PNG pour un du plan à 100 % : net aussi sur un écran dense, et sur le papier.
const DENSITY: f64 = 2.0;
/// En dessous de cette hauteur, en pixels, un texte ne se lit plus.
const READABLE: f64 = 6.0;
/// Le plus petit zoom de l'aperçu où les noms se lisent. En dessous, il montre une partie du plan.
pub const LEAST_ZOOM: f64 = 0.55;
/// Pixels de l'aperçu, au plus : 32 Mo.
const MOST: f64 = 8_000_000.0;
/// Le zoom de l'image.
const ZOOM: f64 = 1.0;

/// L'écran où l'aperçu se montrera.
#[derive(Clone, Copy, Debug)]
pub struct Sight {
    /// Pixels de l'écran pour un pixel logique.
    pub density: f64,
    /// Le plus grand côté d'une image qu'il sait montrer.
    pub side: u32,
    /// La place de l'aperçu, en pixels logiques.
    pub room: (f64, f64),
}

impl Default for Sight {
    fn default() -> Self {
        Self {
            density: 1.0,
            side: 2_048,
            room: (420.0, 188.0),
        }
    }
}

/// L'image telle qu'elle sortira, à la taille de l'aperçu.
#[derive(Clone, Debug)]
pub struct Shot {
    /// Ses pixels.
    pub pixels: Pixels,
    /// La taille du plan à 100 %.
    pub plan: (u32, u32),
    /// La couleur derrière elle. `None` : rien, on voit au travers.
    pub ground: Option<Theme>,
}

/// Une image prête, et ce que l'on en dit.
pub(super) struct Drawn {
    pub bytes: Vec<u8>,
    pub shot: Shot,
    pub changes: Vec<String>,
    pub warns: bool,
    pub told: Told,
}

/// Ce texte d'un câble, avec le nom d'équipement que l'étiquette du VLAN suivi abrège.
fn whole<'a>(text: &'a str, cable: &str, signs: Option<&Signs>) -> Cow<'a, str> {
    let sign = signs.and_then(|signs| signs.get(&ObjectId::new(cable)));
    let full = sign.and_then(|sign| sign.full.as_deref().zip(text.find(&format!("{}, ", sign.short))));
    match full {
        Some((full, at)) => Cow::Owned(format!("{}{full}", text.get(..at).unwrap_or_default())),
        None => Cow::Borrowed(text),
    }
}

/// Ce que l'image écrit : les seules étiquettes qui se voient à 100 %.
#[derive(Default)]
struct Written<'a> {
    /// Pour chaque équipement, vrai si son nom s'y lit, puis son adresse.
    devices: HashMap<&'a str, (bool, bool)>,
    /// Les lignes posées sur les câbles.
    cables: Vec<Cow<'a, str>>,
    /// Les équipements dont le nom y est coupé.
    cut: HashSet<&'a str>,
    /// Ce que montre le cadre de chaque renvoi, dans l'ordre de ceux du schéma.
    exits: Vec<Option<Form>>,
    /// Les VLAN écrits sur leurs traits.
    tags: Vec<Cow<'a, str>>,
    /// Les zones dont le titre s'y lit.
    titles: HashSet<&'a str>,
    /// Ceux qui y sont coupés.
    cut_titles: usize,
    /// Les notes dont le texte s'y lit : tout entier, son cadre est à sa taille.
    notes: HashSet<&'a str>,
}

impl<'a> Written<'a> {
    /// `signs` : ce que disent les câbles du VLAN suivi. Un nom qui y est coupé se rend en entier : ses morceaux ne sont le nom de rien.
    fn of(scene: &'a Scene, document: &Document, signs: Option<&Signs>) -> Self {
        let mut own = Self::default();
        // Le premier câble de chaque renvoi, dans l'ordre où la scène les donne : seul, il a une étiquette.
        let beyond = document.beyond().into_iter();
        let mut leaving = beyond.flat_map(|beyond| {
            let first = |lead: &kyf_model::Lead| beyond.document.links().get(*lead.links.first()?);
            beyond
                .leads
                .iter()
                .map(move |lead| first(lead).map(|link| link.id.as_str()))
        });
        for item in &scene.items {
            let label = match &item.shape {
                Shape::Label(label) => label,
                Shape::Exit(exit) => {
                    own.exits
                        .push(exit.form(ZOOM).filter(|form| *form != Form::Arrow));
                    let cable = leaving.next().flatten().unwrap_or_default();
                    let tag = exit.tag.as_ref().filter(|_| ZOOM >= FULL_FROM);
                    own.tags.extend(tag.map(|tag| {
                        let is_whole = ZOOM >= tag.whole_from;
                        let line = if is_whole { &tag.whole } else { &tag.short };
                        whole(line.text(), cable, signs)
                    }));
                    continue;
                }
                Shape::Title(title) => {
                    let view = View {
                        zoom: ZOOM,
                        origin: Point::default(),
                    };
                    if let Some(placed) = view.title(title, false) {
                        own.titles.insert(&item.object);
                        own.cut_titles += usize::from(placed.name.text() != title.name.text());
                    }
                    continue;
                }
                Shape::Note(note) => {
                    if !note.text.is_empty() {
                        own.notes.insert(&item.object);
                    }
                    continue;
                }
                _ => continue,
            };
            if !label.shows(ZOOM) {
                continue;
            }
            if label.owner == Owner::Device && label.full.is_some() {
                own.cut.insert(&item.object);
            }
            for line in label.lines.iter() {
                match label.owner {
                    Owner::Cable => own.cables.push(whole(line.text(), &item.object, signs)),
                    Owner::Device => {
                        let device = own.devices.entry(&item.object).or_default();
                        let is_address = line.face() == Face::Mono;
                        (device.0, device.1) = (device.0 || !is_address, device.1 || is_address);
                    }
                }
            }
        }
        own
    }

    fn has_name(&self, id: &ObjectId) -> bool {
        self.devices.get(id.as_str()).is_some_and(|own| own.0)
    }

    fn has_address(&self, id: &ObjectId) -> bool {
        self.devices.get(id.as_str()).is_some_and(|own| own.1)
    }
}

/// Ce que l'on dit des plans qu'un fichier montre, un ou plusieurs.
#[derive(Default)]
pub(super) struct Told {
    /// Les équipements dont le nom s'y lit, puis ceux dont l'adresse s'y lit.
    names: HashSet<ObjectId>,
    shown: HashSet<ObjectId>,
    /// Les noms des pages où mènent les renvois.
    pub pages: BTreeSet<String>,
    /// Les adresses qui se lisent ailleurs : dans un nom, ou sur un câble.
    pub others: usize,
    pub places: HashSet<Place>,
    /// Un câble écrit le numéro d'un VLAN. Jamais son nom.
    pub has_numbers: bool,
    /// Les étiquettes qui n'ont pas trouvé leur place.
    pub waiting: usize,
    /// Les noms coupés, que rien n'y montre en entier.
    pub cut: usize,
    /// Les pages que ce fichier n'a pas, et combien de renvois les nomment.
    left: BTreeSet<usize>,
    pub apart: usize,
    /// Un câble a des ports, puis des débits, que le plan n'écrit que de plus près.
    pub has_ports: bool,
    pub has_speeds: bool,
    /// Les relations de ces pages, puis celles que l'on y voit.
    relations: HashSet<ObjectId>,
    drawn: HashSet<ObjectId>,
}

impl Told {
    /// Rien encore, d'un fichier qui n'a pas ces pages.
    pub fn without(left: BTreeSet<usize>) -> Self {
        Self {
            left,
            ..Self::default()
        }
    }

    /// Combien de noms d'équipement se lisent.
    pub fn names(&self) -> usize {
        self.names.len()
    }

    /// Combien d'adresses.
    pub fn addresses(&self) -> usize {
        self.shown.len() + self.others
    }

    /// Combien de relations ne se voient sur aucun de ces plans : l'écran ne les montre pas toutes, ou elles vont à une autre page.
    pub fn unseen(&self) -> usize {
        self.relations.difference(&self.drawn).count()
    }

    /// Les relations d'un plan : leurs noms s'y lisent, sauf si un arc en réunit plusieurs.
    fn relate(
        &mut self,
        (whole, original): (&Document, &Document),
        session: &Session,
        (mask, probe): (&mut Mask, &mut Mask),
    ) {
        let is_here = |id| original.device(id).is_some();
        let all = whole.relations().iter();
        let all = all.filter(|own| is_here(&own.a) || is_here(&own.b));
        self.relations.extend(all.map(|own| own.id.clone()));
        for arc in &session.pictured().relations {
            let own = arc
                .relations
                .iter()
                .filter_map(|rank| original.relations().get(*rank));
            self.drawn.extend(own.map(|own| own.id.clone()));
            self.waiting += usize::from(arc.word.is_none());
            let only = match &*arc.relations {
                [only] => original.relations().get(*only),
                _ => None,
            };
            let name = only.filter(|own| arc.word.is_some() && !own.name.trim().is_empty());
            if let Some(own) = name {
                self.places.insert(Place::RelationName);
                self.others += usize::from(probe.has_address(&own.name));
                mask.replacing(|mask| mask.text(&own.name));
            }
        }
    }

    /// Ajoute un plan. `original` dit ce qui se lisait avant d'être masqué, et `whole` ce qu'il était avec toutes ses pages ; un
    /// équipement de deux plans ne compte qu'une fois.
    pub fn add(
        &mut self,
        ((whole, original), session, memory): ((&Document, &Document), &Session, &Hints),
        wish: &Wish,
        (mask, probe): (&mut Mask, &mut Mask),
        stops: &dyn Fn() -> bool,
    ) -> Result<(), Unmade> {
        let (document, scene) = (session.document(), session.scene());
        let hidden = wish.hidden;
        let written = Written::of(scene, document, None);
        // Sur les câbles, ce que disait l'original : un texte déjà remplacé n'apprend plus rien.
        let following = wish.following.filter(|_| wish.hides());
        let following = following.and_then(|vlan| Passing::of(whole, original, vlan));
        let signs = following.as_ref().map(|own| own.signs());
        let before = wish.hides().then(|| {
            let texts = Texts {
                signs: signs.cloned(),
                ..Texts::of(original)
            };
            kyf_layout::layout_after(original, memory).write(original, &texts)
        });
        going(stops)?;
        let before = before
            .as_ref()
            .map(|drawing| Written::of(&drawing.scene, original, signs.map(|own| &**own)));
        let told = before.as_ref().unwrap_or(&written);
        for device in original.devices() {
            going(stops)?;
            if written.has_name(&device.id) && self.names.insert(device.id.clone()) {
                self.others += usize::from(probe.has_address(&device.name));
                if !hidden.names {
                    mask.text(&device.name);
                }
            }
            if written.has_address(&device.id) {
                let is_new = self.shown.insert(device.id.clone());
                if let Some(address) = device.shown_address().filter(|_| is_new && !hidden.addresses) {
                    mask.text(address);
                }
            }
        }
        for text in told.cables.iter().chain(&told.tags) {
            going(stops)?;
            self.others += usize::from(probe.has_address(text));
            mask.text(text);
        }
        let titles = original.areas().iter();
        for area in titles.filter(|area| written.titles.contains(area.id.as_str())) {
            going(stops)?;
            self.places.insert(Place::AreaName);
            self.others += usize::from(probe.has_address(&area.name));
            mask.replacing(|own| own.text(&area.name));
        }
        let notes = original.notes().iter();
        for note in notes.filter(|note| written.notes.contains(note.id.as_str())) {
            going(stops)?;
            self.places.insert(Place::NoteText);
            self.others += usize::from(probe.has_address(&note.text));
            mask.replacing(|own| own.text(&note.text));
        }
        // Un renvoi écrit l'équipement et la page où il mène : ils ne sont pas sur celle-ci.
        let leads = original.beyond().into_iter();
        let leads = leads.flat_map(|beyond| beyond.leads.iter().map(move |lead| (beyond, lead)));
        for ((beyond, lead), form) in leads.zip(&written.exits) {
            let Some(form) = form else { continue };
            let rank = whole.page_rank(Some(&lead.page.id)).unwrap_or_default();
            // Masqué, il n'en nomme plus aucune : son équipement et sa page ont un nom de remplacement.
            let is_apart = self.left.contains(&rank);
            self.apart += usize::from(is_apart && !hidden.names);
            if let [only] = &*lead.others
                && let Some(other) = beyond.document.device(only)
                && !other.name.trim().is_empty()
                && self.names.insert(only.clone())
            {
                self.others += usize::from(probe.has_address(&other.name));
                if !hidden.names {
                    mask.text(&other.name);
                }
            }
            if *form == Form::Full && !(is_apart && hidden.names) {
                self.places.insert(Place::PageName);
                let name = kyf_edit::page_name(whole, rank);
                if self.pages.insert(name.clone()) {
                    self.others += usize::from(probe.has_address(&name));
                    mask.text(&name);
                }
            }
        }

        let signs = session.following().map(|own| &**own.signs());
        let labels = cable_labels_of(document, &kyf_layout::layout_after(document, memory), signs);
        // Un plan compact n'écrit que le nom de ses agrégats, sauf s'il suit un VLAN.
        let is_compact = document.labels().compact && signs.is_none();
        let vlans = labels.iter().filter_map(|own| own.vlan.as_ref());
        let says = |name: &str| !name.is_empty() && written.cables.iter().any(|text| text.contains(name));
        // Le nom d'un port n'est là que si l'étiquette qui le porte a trouvé sa place.
        if vlans.clone().any(|vlan| vlan.prefix.as_deref().is_some_and(says)) {
            self.places.insert(Place::PortName);
        }
        if is_compact && document.aggregates().iter().any(|group| says(&group.name)) {
            self.places.insert(Place::AggregateName);
        }
        // Un plan compact n'écrit aucun numéro : le « 1 » de « Po1 · Trunk » est celui d'un agrégat.
        let has_digit = |text: &str| text.contains(|sign: char| sign.is_ascii_digit());
        self.has_numbers |= written.tags.iter().any(|text| has_digit(text))
            || !is_compact
                && vlans
                    .clone()
                    .any(|vlan| has_digit(&vlan.text) && says(&vlan.text));
        let is_told = |text: &str| !text.trim().is_empty();
        let missing = document.devices().iter().map(|device| {
            let own = device_label(document, device);
            let name = is_told(own.name) && !written.has_name(&device.id);
            let address = own.address.is_some_and(is_told) && !written.has_address(&device.id);
            usize::from(name) + usize::from(address)
        });
        self.waiting += missing.sum::<usize>() + vlans.count().saturating_sub(written.cables.len());
        // Un nom masqué n'a rien à retrouver ailleurs.
        self.cut += if hidden.names { 0 } else { written.cut.len() } + written.cut_titles;
        self.relate((whole, original), session, (mask, probe));
        going(stops)?;
        self.has_ports |= labels.iter().any(|own| own.ports.iter().any(Option::is_some));
        self.has_speeds |= labels.iter().any(|own| own.says_speed);
        Ok(())
    }
}

/// Pourquoi une image ne se dessine pas.
pub(super) fn failed(error: RenderError) -> Unmade {
    match error {
        RenderError::Stopped => Unmade::Stopped,
        error => Unmade::Image(error.code()),
    }
}

/// Dessine. `original` ne sert qu'à dire ce qui reste lisible ; l'image ne vient que de `session`, le schéma masqué. `whole` : avec
/// toutes ses pages. `left` : celles que l'image n'a pas.
pub(super) fn draw(
    ((whole, original), session, memory): ((&Document, &Document), &Session, &Hints),
    (wish, left): (&Wish, &BTreeSet<usize>),
    sight: Sight,
    (mask, probe): (&mut Mask, &mut Mask),
    stops: &dyn Fn() -> bool,
) -> Result<Drawn, Unmade> {
    let (theme, ground) = match wish.backdrop {
        Backdrop::Light => (Theme::Light, Ground::Plan),
        Backdrop::Screen(theme) => (theme, Ground::Plan),
        Backdrop::Clear => (Theme::Light, Ground::Nothing),
    };
    let scene = session.pictured();
    let pale = session.plan().pale();
    let picture = Picture::new(&scene, theme, ground).ok_or(Unmade::Empty)?;
    let picture = picture.paling(&pale);
    going(stops)?;

    let mut told = Told::without(left.clone());
    told.add(((whole, original), session, memory), wish, (mask, probe), stops)?;

    let size = picture.size();
    let side = f64::from(size.0.max(size.1));
    let density = DENSITY.min(f64::from(MAX_SIDE) / side);
    let is_png = wish.format == Format::Png;
    let is_readable = !is_png || TEXT_SIZE * density >= READABLE;
    let ink = picture.ink(stops).map_err(failed)?;
    going(stops)?;
    let (width, height) = (f64::from(size.0), f64::from(size.1));
    let fit = (sight.room.0 / width)
        .min(sight.room.1 / height)
        .clamp(LEAST_ZOOM, 1.0);
    let caps = [
        // Jamais plus fin que le fichier : l'aperçu ne promet pas un texte qui n'y sera pas.
        if is_png { density } else { f64::INFINITY },
        f64::from(sight.side) / side,
        (MOST / (width * height)).sqrt(),
    ];
    let shown = caps.into_iter().fold(fit * sight.density, f64::min);
    let shot = Shot {
        pixels: ink.pixels(shown, stops).map_err(failed)?,
        plan: size,
        ground: (ground == Ground::Plan).then_some(theme),
    };
    let bytes = if is_png {
        ink.png(density, stops).map_err(failed)?
    } else {
        picture.svg().into_bytes()
    };
    let pixels = is_png.then(|| (ink.size(density), density < DENSITY));
    Ok(Drawn {
        bytes,
        shot,
        changes: texts::pictured(pixels, is_readable, told.waiting, told.cut),
        warns: told.waiting > 0 || !is_readable,
        told,
    })
}
