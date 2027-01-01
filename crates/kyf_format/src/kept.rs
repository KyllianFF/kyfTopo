//! Ce qu'un fichier contient et que cette version ne connaît pas. Elle le garde, et le réécrit.

use crate::archive::Entry;
use crate::error::{FormatError, short};
use crate::json::{Json, Object, compact, is_sound};
use crate::words::Word;
use kyf_model::{ImageName, ObjectId};
use std::collections::{BTreeMap, HashMap};

/// Ce qu'une version ne connaît pas d'un fichier, rangé par identifiant à part du document : une commande n'en sait rien, un
/// objet rendu par « Annuler » le retrouve, et une copie ne le reçoit pas.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Kept {
    pub(crate) manifest: Extra,
    pub(crate) root: Extra,
    pub(crate) cabling: Extra,
    pub(crate) labels: Extra,
    /// Des pages, des VLAN, des équipements, des câbles, des agrégats, des zones, des notes et des relations : leurs identifiants sont
    /// tous différents.
    pub(crate) objects: HashMap<ObjectId, Extra>,
    /// Des interfaces, par équipement.
    pub(crate) ports: HashMap<ObjectId, HashMap<ObjectId, Extra>>,
    /// De ce qu'un équipement ou un câble a sur une autre page que la sienne : par objet, puis par page.
    pub(crate) elsewhere: HashMap<ObjectId, HashMap<ObjectId, Extra>>,
    /// Les entrées de l'archive, dans leur ordre.
    pub(crate) entries: Vec<Entry>,
    /// Les images que les notes montrent, ou ont montrées. Le document les cite : elles ne sont pas inconnues, mais ne se comptent et ne se
    /// gardent qu'avec le reste.
    pub(crate) images: BTreeMap<ImageName, Entry>,
    /// Vrai pour un fichier en lecture seule.
    pub(crate) is_locked: bool,
}

impl Kept {
    /// Vrai s'il n'y a rien à garder.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Vrai si le fichier a quelque chose que cette version ne connaît pas. Une image qu'une note montre n'en est pas.
    pub fn has_unknown(&self) -> bool {
        // Un mot remplacé peut laisser une place vide.
        !self.extras().all(Extra::is_empty) || !self.entries.is_empty()
    }

    fn extras(&self) -> impl Iterator<Item = &Extra> {
        let whole = [&self.manifest, &self.root, &self.cabling, &self.labels];
        let ports = self.ports.values().flat_map(HashMap::values);
        let elsewhere = self.elsewhere.values().flat_map(HashMap::values);
        let extras = whole.into_iter().chain(self.objects.values());
        extras.chain(ports).chain(elsewhere)
    }

    /// Vrai pour un fichier en lecture seule : [`crate::write`] refusera.
    pub fn is_locked(&self) -> bool {
        self.is_locked
    }

    /// Interdit de réécrire ce fichier : ce qui l'ouvre ne sait pas modifier tout ce qu'il contient.
    pub fn lock(&mut self) {
        self.is_locked = true;
    }

    /// Vrai s'il garde quelque chose de cet objet : l'ôter du document l'ôterait aussi du fichier.
    pub fn knows(&self, id: &ObjectId) -> bool {
        self.objects.contains_key(id)
    }

    /// Mémoire estimée, en octets.
    pub fn weight(&self) -> usize {
        let entries = self.entries.iter().chain(self.images.values()).map(Entry::weight);
        size_of::<Self>() + self.extras().map(Extra::weight).sum::<usize>() + entries.sum::<usize>()
    }

    /// Les noms des entrées inconnues, dans leur ordre.
    pub fn entries(&self) -> impl Iterator<Item = &str> {
        self.entries.iter().map(|entry| &*entry.name)
    }

    pub(crate) fn port(&self, device: &ObjectId, port: &ObjectId) -> Option<&Extra> {
        self.ports.get(device)?.get(port)
    }

    pub(crate) fn on_page(&self, object: &ObjectId, page: &ObjectId) -> Option<&Extra> {
        self.elsewhere.get(object)?.get(page)
    }
}

/// Ce qui est inconnu dans un objet.
#[derive(Clone, Debug, Default, Eq)]
pub struct Extra {
    /// Les champs inconnus et leur valeur, dans l'ordre du fichier.
    fields: Vec<(String, String)>,
    /// Les champs connus dont la valeur ne l'est pas. Le document a leur valeur par défaut.
    unknown: Vec<(&'static str, String)>,
    /// Ce qui est inconnu dans les objets qu'il contient.
    nested: Vec<(&'static str, Extra)>,
    /// Ce qui est inconnu dans les objets de ses listes qui n'ont pas d'identifiant.
    items: Vec<Item>,
}

/// Ce qui est inconnu dans un objet sans identifiant. On le reconnaît à ce qu'il dit : modifié, il le perd ; « Annuler » le lui rend.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Item {
    list: &'static str,
    /// Ses champs connus, tels qu'ils s'écrivent.
    known: String,
    extra: Extra,
}

/// Les mots remplacés puis rendus reviennent à la fin de leur liste. Leur ordre ne s'écrit pas : il ne compte pas.
impl PartialEq for Extra {
    fn eq(&self, other: &Self) -> bool {
        let Self {
            fields,
            unknown,
            nested,
            items,
        } = self;
        let has_same = |(key, value): &(&'static str, String)| other.unknown(key) == Some(value);
        *fields == other.fields
            && unknown.len() == other.unknown.len()
            && unknown.iter().all(has_same)
            && *nested == other.nested
            && *items == other.items
    }
}

impl Extra {
    pub fn is_empty(&self) -> bool {
        let Self {
            fields,
            unknown,
            nested,
            items,
        } = self;
        fields.is_empty() && unknown.is_empty() && nested.is_empty() && items.is_empty()
    }

    fn weight(&self) -> usize {
        let fields = self.fields.iter().map(|(key, value)| key.len() + value.len());
        let unknown = self.unknown.iter().map(|(_, value)| value.len());
        let nested = self.nested.iter().map(|(_, extra)| extra.weight());
        let items = self.items.iter().map(|item| {
            let around = size_of::<Item>() - size_of::<Self>();
            around + item.known.len() + item.extra.weight()
        });
        let lines = self.fields.len() + self.unknown.len();
        size_of::<Self>()
            + lines * size_of::<(String, String)>()
            + fields.chain(unknown).chain(nested).chain(items).sum::<usize>()
    }

    /// Ce qu'un objet de la liste `list` a d'inconnu, s'il dit `known`. Deux objets qui disent la même chose reprennent chacun le leur, dans
    /// l'ordre : `used` retient ceux qui sont déjà repris.
    pub fn of_item(&self, list: &str, known: &str, used: &mut Vec<usize>) -> Option<&Self> {
        let mut items = self.items.iter().enumerate();
        let is_own =
            |rank: usize, item: &Item| item.list == list && item.known == known && !used.contains(&rank);
        let (rank, item) = items.find(|(rank, item)| is_own(*rank, item))?;
        used.push(rank);
        Some(&item.extra)
    }

    pub fn nested(&self, key: &str) -> Option<&Self> {
        self.nested
            .iter()
            .find_map(|(own, extra)| (*own == key).then_some(extra))
    }

    pub fn nested_mut(&mut self, key: &str) -> Option<&mut Self> {
        self.nested
            .iter_mut()
            .find_map(|(own, extra)| (*own == key).then_some(extra))
    }

    /// Oublie la valeur gardée d'un champ connu.
    pub fn forget(&mut self, key: &str) {
        self.unknown.retain(|(own, _)| *own != key);
    }

    pub fn remember(&mut self, key: &'static str, value: &str) {
        self.forget(key);
        self.unknown.push((key, value.to_owned()));
    }

    /// Les champs inconnus, après ceux que nous connaissons.
    pub fn write(&self, json: &mut Json) {
        for (key, value) in &self.fields {
            json.raw(key, value);
        }
    }

    /// La valeur gardée d'un champ connu.
    pub fn unknown(&self, key: &str) -> Option<&str> {
        self.unknown
            .iter()
            .find_map(|(own, value)| (*own == key).then_some(value.as_str()))
    }
}

/// Écrit un mot. `None` pour la valeur par défaut : elle ne s'écrit pas, sauf si le fichier en avait une que nous ne connaissons
/// pas. Un mot choisi depuis la remplace, et [`Kept::forget`] l'oublie.
pub fn write_word(json: &mut Json, key: &'static str, word: Option<impl Word>, extra: Option<&Extra>) {
    match (word, extra.and_then(|extra| extra.unknown(key))) {
        (Some(word), _) => json.text_field(key, word.text()),
        (None, Some(value)) => json.raw(key, value),
        (None, None) => {}
    }
}

/// Un objet en cours de lecture, et ce qu'on y trouve d'inconnu.
pub struct Opened<'a> {
    pub object: Object<'a>,
    unknown: Vec<(&'static str, String)>,
    nested: Vec<(&'static str, Extra)>,
    items: Vec<Item>,
}

impl<'a> Opened<'a> {
    pub fn new(object: Object<'a>) -> Self {
        Self {
            object,
            unknown: Vec::new(),
            nested: Vec::new(),
            items: Vec::new(),
        }
    }

    pub fn word<W: Word>(&mut self, key: &'static str) -> Result<Option<W>, FormatError> {
        self.object.word(key, &mut self.unknown)
    }

    /// Le nom d'une image. D'une autre forme, il se garde comme un mot inconnu : ce sera peut-être une autre sorte d'image.
    pub fn image(&mut self) -> Result<Option<ImageName>, FormatError> {
        let Some(raw) = self.object.raw("image") else {
            return Ok(None);
        };
        let text: String = serde_json::from_str(raw.get()).map_err(|_| self.object.invalid("image"))?;
        let name = ImageName::parse(&text);
        if name.is_none() {
            self.keep("image", raw.get());
        }
        Ok(name)
    }

    /// Garde telle quelle la valeur d'un champ connu.
    pub fn keep(&mut self, key: &'static str, value: &str) {
        self.unknown.push((key, value.to_owned()));
    }

    pub fn nest(&mut self, key: &'static str, extra: Extra) {
        if !extra.is_empty() {
            self.nested.push((key, extra));
        }
    }

    /// Garde ce qu'un objet sans identifiant a d'inconnu : voir [`Extra::of_item`].
    pub fn keep_item(&mut self, list: &'static str, known: String, extra: Extra) {
        self.items.push(Item { list, known, extra });
    }

    /// Ce qui reste d'inconnu, une fois les champs connus pris.
    pub fn finish(self, room: &mut Room) -> Result<Extra, FormatError> {
        let mut extra = Extra {
            nested: self.nested,
            items: self.items,
            ..Extra::default()
        };
        for (key, raw) in self.object.rest() {
            let value = raw.get();
            if !room.take(key, value) {
                return Ok(extra);
            }
            if !is_sound(value) {
                return Err(self.object.invalid(&short(key)));
            }
            extra.fields.push((key.to_owned(), compact(value)));
        }
        for (key, value) in self.unknown {
            if room.take(key, &value) {
                extra.unknown.push((key, compact(&value)));
            }
        }
        Ok(extra)
    }
}

/// La place qui reste pour l'inconnu.
pub struct Room {
    left: usize,
    /// Vrai si tout n'a pas tenu : le fichier ne peut plus se réécrire.
    pub is_full: bool,
}

impl Room {
    pub fn new(most: usize) -> Self {
        Self {
            left: most,
            is_full: false,
        }
    }

    /// Compte ce qui entoure l'inconnu d'une autre page : il peut s'écrire seul, sans rien que le document compte.
    pub fn take_page(&mut self, page: &ObjectId) {
        let mut id = Json::default();
        id.text(page.as_str());
        self.take("elsewhere", "[{},]");
        self.take("page", &id.0);
    }

    /// Compte un objet qui peut ne contenir que de l'inconnu.
    pub fn take_empty(&mut self, key: &str) {
        self.take(key, "{}");
    }

    /// Compte un champ, tel qu'il s'écrira. Faux s'il ne tient pas.
    fn take(&mut self, key: &str, value: &str) -> bool {
        let mut json = Json::default();
        json.key(key);
        let size = json.0.len() + value.len();
        self.is_full |= size > self.left;
        if !self.is_full {
            self.left -= size;
        }
        !self.is_full
    }
}
