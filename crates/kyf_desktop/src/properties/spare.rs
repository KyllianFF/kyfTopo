//! Dans l'onglet Réseau (planche 2R) : la prochaine adresse libre quand la sienne est en double, hors de sa plage ou pas encore notée, et le
//! lien vers « Adressage ».

use super::addresses::part;
use super::cable::link;
use super::panel::See;
use super::{Ask, Enter, Entry, Properties, Tab};
use crate::theme::{Palette, SMALL, TEXT, regular, strong, written as letters};
use crate::widgets::{Button, Look, SMALL_HEIGHT, clip_node};
use eframe::egui::{
    Id, Rect, Sense, TextFormat, Ui, WidgetInfo, accesskit::Role, pos2, text::LayoutJob, vec2,
};
use kyf_app::addressing::{Addressing, Offer, texts};
use kyf_app::files::Work;
use kyf_app::model::ObjectId;
use kyf_scene::font::Face;
use std::collections::HashMap;
use std::sync::Arc;

/// Lettres du nom d'un équipement dans le bouton, au plus.
const NAME: usize = 24;

/// Une adresse à donner.
#[derive(Clone)]
struct Spare {
    /// « Prochaine libre dans Bureaux : ».
    text: String,
    offer: Offer,
}

/// Ce que l'onglet sait de l'adressage.
#[derive(Default)]
pub(super) struct Spares {
    known: Option<Arc<Addressing>>,
    /// Le schéma vient de changer, et l'adressage se relit.
    is_late: bool,
    /// Ce qui se montrait à l'image d'avant, et laquelle. Rien n'y change tant que l'adressage se relit, qu'un bouton est enfoncé, ni à
    /// l'image où il se relâche : le bouton visé partirait avant le clic, pour revenir aussitôt. La proposition se refait au
    /// clic : voir `App::give_address`.
    laid: HashMap<(Work, ObjectId, Entry), (Spare, u64)>,
}

impl Spares {
    /// Ce que l'on sait des plages, si c'est à jour.
    pub(super) fn addressing(&self) -> Option<&Arc<Addressing>> {
        self.known.as_ref().filter(|_| !self.is_late)
    }

    /// Vrai si l'adressage se relit.
    pub(super) fn is_late(&self) -> bool {
        self.is_late
    }
}

fn link_id() -> Id {
    Id::unique("Adressage, de l'onglet Réseau")
}

/// À qui va une proposition.
fn key(work: Work, device: &ObjectId, port: Option<&ObjectId>) -> (Work, ObjectId, Entry) {
    let field = port.map_or(Entry::Address, |port| Entry::PortAddress(port.clone()));
    (work, device.clone(), field)
}

impl Properties {
    /// Vrai si l'on y lit des adresses : le calcul de l'adressage sert alors ici aussi.
    pub fn reads_addresses(&self) -> bool {
        let only = self.target.as_ref().and_then(super::Target::only);
        self.room.is_some() && self.tab == Tab::Network && only.is_some()
    }

    /// Ce que l'on sait des adresses de ce schéma, s'il est à jour. `is_late` : le calcul va venir.
    pub fn set_addressing(&mut self, known: Option<Arc<Addressing>>, is_late: bool) {
        (self.spares.known, self.spares.is_late) = (known, is_late);
    }

    /// Le clavier revient au lien, si le tiroir qui revient le montre. Faux sinon.
    pub fn back_to_addressing(&mut self) -> bool {
        let only = self.target.as_ref().and_then(super::Target::only);
        let has_link = self.is_open && self.tab == Tab::Network && only.is_some();
        if has_link {
            self.enters = Some(Enter::At(link_id()));
        }
        has_link
    }

    /// « Adressage… », au bout de la ligne qui commence à cette hauteur.
    pub(super) fn addressing_link(&mut self, ui: &Ui, palette: &Palette, top: f32, asks: &mut Vec<Ask>) {
        let galley = ui
            .painter()
            .layout_no_wrap(texts::OPEN.to_owned(), strong(TEXT), palette.ink);
        let right = ui.max_rect().right();
        let corner = pos2(right - galley.size().x.ceil(), top - 2.0);
        let rect = Rect::from_min_size(corner, vec2(right - corner.x, 20.0));
        let response = link(ui, palette, rect, (link_id(), texts::OPEN, texts::OPEN));
        self.own.push(response.id);
        if self.enters == Some(Enter::At(response.id)) && !ui.is_sizing_pass() {
            self.enters = None;
            response.request_focus();
            ui.scroll_to_rect(rect, None);
        }
        if response.clicked() {
            asks.push(Ask::Addressing);
        }
    }

    /// Ce qui se propose pour cet équipement, ou pour ce port.
    fn proposed(
        &mut self,
        ui: &Ui,
        work: Work,
        (device, port): (&ObjectId, Option<&ObjectId>),
    ) -> Option<Spare> {
        let key = key(work, device, port);
        // La liste des ports tient à son bouton : il ne bouge pas tant qu'elle est ouverte.
        let is_held = ui.input(|input| input.pointer.any_down() || input.pointer.any_released());
        let pass = ui.ctx().cumulative_pass_nr();
        // Ce qui ne se montrait plus est d'un autre moment.
        self.spares.laid.retain(|_, (_, last)| *last + 1 >= pass);
        if self.network.has_list() || is_held || self.spares.is_late {
            let (spare, last) = self.spares.laid.get_mut(&key)?;
            *last = pass;
            return Some(spare.clone());
        }
        let known = self.spares.known.as_ref();
        let spare = known.and_then(|own| {
            let (range, address) = own.spare(device, port)?;
            let range = own.ranges.get(range)?;
            Some(Spare {
                text: texts::next_in(range),
                offer: Offer::new(range, address),
            })
        });
        match &spare {
            Some(spare) => _ = self.spares.laid.insert(key, (spare.clone(), pass)),
            None => _ = self.spares.laid.remove(&key),
        }
        spare
    }

    /// La prochaine libre, et le bouton qui la donne. En lecture seule, elle se lit seulement.
    pub(super) fn spare(
        &mut self,
        ui: &mut Ui,
        see: &See<'_>,
        (device, port): (&ObjectId, Option<&ObjectId>),
        asks: &mut Vec<Ask>,
    ) {
        let Some(spare) = self.proposed(ui, see.work, (device, port)) else {
            return;
        };
        let palette = see.palette;
        ui.add_space(6.0);
        let address = spare.offer.address.to_string();
        let mut job = LayoutJob::default();
        job.wrap.max_width = ui.available_width();
        let plain = TextFormat::simple(regular(SMALL), palette.ink);
        job.append(&format!("{} ", spare.text), 0.0, plain);
        let digits = TextFormat::simple(letters(Face::Mono, SMALL), palette.ink);
        job.append(&address, 0.0, digits);
        let galley = ui.painter().layout_job(job);
        let size = vec2(ui.available_width(), galley.size().y);
        let (rect, node) = ui.allocate_exact_size(size, Sense::hover());
        node.widget_info(|| WidgetInfo::labeled(Role::Label, true, format!("{} {address}", spare.text)));
        clip_node(ui, &node);
        ui.painter().galley(rect.min, galley, palette.ink);
        if !see.session.changes() {
            return;
        }
        let Some(known) = see.session.document().device(device) else {
            return;
        };
        ui.add_space(6.0);
        let name = kyf_app::model::shorten(&kyf_app::model::one_line(&known.name), NAME).0;
        let text = texts::give(name.trim());
        let button = Button::text(&text, Look::Framed)
            .small()
            .most(ui.available_width());
        // Son nom à lui : garder ce qui est tapé retire ou ajoute une phrase au-dessus, et un nom compté changerait avant le clic.
        let size = vec2(button.needs(ui).min(ui.available_width()), SMALL_HEIGHT);
        let (place, _) = ui.allocate_exact_size(size, Sense::hover());
        let button = button.show(
            &mut part(ui, place, ("Donner une adresse", see.work, device, port)),
            palette,
        );
        clip_node(ui, &button);
        self.own.push(button.id);
        if button.clicked() {
            asks.push(Ask::Give(device.clone(), port.cloned(), spare.offer));
            // Donnée, elle ne se propose plus, même si l'adressage met du temps à le savoir.
            self.spares.laid.remove(&key(see.work, device, port));
        }
    }
}
