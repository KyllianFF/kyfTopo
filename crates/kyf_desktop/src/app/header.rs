//! L'en-tête et le pied dans la fenêtre : ce qu'ils montrent, et ce que font leurs boutons. Leur dessin est dans [`crate::title`] et
//! [`crate::foot`].

use super::App;
use crate::bar::{self, Ask, Bars};
use crate::foot::{self, Near};
use crate::pages::tab_id;
use crate::theme::Palette;
use crate::title::Enter;
use eframe::egui::{Id, LayerId, Order, Ui};
use kyf_app::Command;
use kyf_app::bar_texts as texts;
use kyf_app::shortcuts::Action;
use kyf_app::texts::Notice;

/// Les parties de la fenêtre, pour F6 et Maj+F6.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Region {
    Header,
    Plan,
    Panel,
    Foot,
}

impl App {
    /// BRANCHEMENT du nombre de la Revue : les points non ignorés de tout le schéma. `None` : pas encore su, et il n'y a pas de nombre.
    pub(super) fn review_points(&self) -> Option<usize> {
        None
    }

    /// BRANCHEMENT de « Voisinage » : s'il est enfoncé, pourquoi il ne sert pas, et ce qu'il dit dans le pied.
    pub(super) fn near(&self) -> Near {
        Near {
            why: Some(texts::NOT_YET.to_owned()),
            ..Near::default()
        }
    }

    /// BRANCHEMENT de « Voisinage » : son bouton, ou N. Il l'allume, ou l'éteint. S'il ne sert pas, il dit pourquoi.
    pub(super) fn turn_near(&mut self, ui: &Ui) {
        if let Some(why) = self.near().why {
            self.say(Notice {
                before: "",
                name: None,
                text: why,
                undoes: None,
                removes: false,
            });
        }
        ui.ctx().request_repaint();
    }

    /// Une saisie n'est pas encore écrite : « Annuler » la garde, puis la défait.
    pub(super) fn is_typing(&self) -> bool {
        self.properties.is_typing()
            || self.vlans.is_typing()
            || self.relation_bar.is_typing()
            || self.rename.is_typing()
            || self.writing.is_typing()
    }

    /// Pose le pied, et fait ce qu'il demande. Devant un aperçu, seul le zoom répond.
    pub(super) fn show_foot(&mut self, ui: &Ui, palette: &Palette, bars: &Bars) {
        let is_still = self.tidying.holds(self.open.session()).is_some();
        let near = self.near();
        let see = foot::See {
            session: self.open.session(),
            zoom: if is_still {
                self.tidying.zoom()
            } else {
                self.open.session().view().zoom
            },
            legend: self.legend.is_on(),
            near: &near,
            is_still,
        };
        let asks = foot::show(ui, palette, &mut self.pages, &see);
        if !is_still {
            return self.press_all(ui, asks, bars);
        }
        for ask in asks {
            if let Ask::Do(action @ (Action::ZoomIn | Action::ZoomOut | Action::ZoomReset | Action::Fit)) =
                ask
            {
                self.tidying.act(action);
                ui.ctx().request_repaint();
            }
        }
    }

    /// Pose l'en-tête d'un schéma, les résultats de la recherche, et fait ce qu'ils demandent.
    pub(super) fn show_header(&mut self, ui: &Ui, palette: &Palette, bars: &Bars) {
        let (file, points, mut asks) = (self.file_state(ui.ctx()), self.review_points(), Vec::new());
        let mut menu = |ui: &mut Ui, fold| bar::top_menu(ui, palette, &file, (fold, points), &mut asks);
        let asked = self.show_title(ui, palette, true, Some(&mut menu));
        asks.extend(asked);
        let finder = self.files.title_bar.finder();
        if let Some(id) = self.search.show(ui, palette, finder, self.open.session()) {
            // On va ailleurs : le menu ouvert ne sert plus, le câble reste en main.
            self.tools.close_ports();
            self.ports.stay();
            if !self.go_to_area(&id, ui.ctx()) && !self.go_to_note(&id, ui.ctx()) {
                self.page_of(&id, ui.ctx());
                self.session_mut().reveal(&id);
            }
            self.search.close();
            // Suppr et les flèches agissent sur lui, pas sur ce qui avait le clavier.
            self.give_keyboard(ui, &id, bars);
            ui.ctx().request_repaint();
        }
        self.press_all(ui, asks, bars);
    }

    /// Fait ce que demandent les barres.
    pub(super) fn press_all(&mut self, ui: &Ui, asks: Vec<Ask>, bars: &Bars) {
        for ask in asks {
            self.press_one(ui, ask, bars);
            ui.ctx().request_repaint();
        }
    }

    fn press_one(&mut self, ui: &Ui, ask: Ask, bars: &Bars) {
        let ctx = ui.ctx();
        match ask {
            // Il défait ce qui est tapé, pas le pas d'avant.
            Ask::Do(Action::Undo) if std::mem::take(&mut self.undid) || self.gives_up(ctx) => {}
            Ask::Do(action) => self.act(action, bars, ui),
            Ask::Home => self.go_home(ctx),
            Ask::Import => self.import(ctx),
            Ask::Export => self.export(ctx),
            Ask::Pages => self.turn_pages(ui),
            Ask::Page(page) => self.turn_page(page, ctx),
            Ask::PageMenu(page) => self.open_page_menu(ui, page),
            Ask::PageName(page) => self.name_page(ui, page),
            Ask::NewPage => self.new_page(ui),
            Ask::Versions => self.show_history(ctx),
            Ask::Review => self.turn_review(ui),
            Ask::Near => self.turn_near(ui),
            Ask::Cable(medium) => self.take_cable(ui, medium, bars),
            Ask::Relation(pick) => self.take_relation(ui, pick, bars),
            Ask::Relations(how) => self.session_mut().show_relations(how),
            Ask::Area(pick) => self.take_area(ui, pick, bars),
            Ask::Note(pick) => self.take_note(ui, pick, bars),
            Ask::Cables => {
                if self.tools.swaps().is_some() {
                    self.tools.close_ports();
                }
                self.cable_bar.close_list(ctx, None);
            }
            Ask::Arrange(how) => self.arrange(how, ctx),
            Ask::Tidy(how) => self.tidy(how, ctx),
            Ask::Legend(is_on) => self.legend.turn(is_on, ui.max_rect().width()),
            Ask::Follow(vlan) => self.session_mut().follow(vlan),
            Ask::Vlans => self.open_vlans(ui),
            Ask::Addressing => self.turn_addressing(ui),
            Ask::View(setting) => {
                if let Err(refused) = self.session_mut().play(&Command::SetView(setting)) {
                    self.refuse(&refused, ctx);
                }
            }
        }
    }

    /// F6 et Maj+F6, même depuis un champ : avant que personne ne les voie.
    pub(super) fn region_keys(&mut self, ui: &Ui, bars: &Bars) {
        use eframe::egui::{Key, Modifiers, Popup};
        let (back, next) = ui.input_mut(|input| {
            let back = input.consume_key(Modifiers::SHIFT, Key::F6);
            (back, input.consume_key(Modifiers::NONE, Key::F6))
        });
        if (back || next) && !self.tools.is_busy() {
            Popup::close_all(ui.ctx());
            self.next_region(ui, next, bars);
        }
    }

    /// Mène le clavier à la partie suivante de la fenêtre, ou à la précédente.
    pub(super) fn next_region(&mut self, ui: &Ui, forward: bool, bars: &Bars) {
        let ctx = ui.ctx();
        let panel = self.panel_entry(ui);
        let all = [Region::Header, Region::Plan, Region::Panel, Region::Foot];
        let all: Vec<Region> = all
            .into_iter()
            .filter(|region| *region != Region::Panel || panel.is_some())
            .collect();
        let count = all.len();
        let here = self.region(ui);
        let rank = all.iter().position(|region| *region == here).unwrap_or(0);
        let step = if forward { 1 } else { count - 1 };
        match all[(rank + step) % count] {
            Region::Header => self.files.title_bar.enters = Some(Enter::Menu),
            Region::Plan => {
                self.keep_typing(ctx);
                match self.session().stops(self.has_line()).current {
                    Some(entry) => self.give_keyboard(ui, &entry.id, bars),
                    // Un plan vide n'a pas d'arrêt : ses touches n'en ont pas besoin.
                    None => ctx.memory_mut(|memory| {
                        if let Some(id) = memory.focused() {
                            memory.surrender_focus(id);
                        }
                    }),
                }
                self.canvas.comes_back(true);
            }
            Region::Panel => {
                if let Some(id) = panel {
                    ctx.memory_mut(|memory| memory.request_focus(id));
                }
            }
            Region::Foot => {
                let own = tab_id(self.session().page());
                ctx.memory_mut(|memory| memory.request_focus(own));
            }
        }
        ctx.request_repaint();
    }

    /// Là où est le clavier. Les outils sont du plan, comme ce qui n'a pas le clavier.
    fn region(&self, ui: &Ui) -> Region {
        let ctx = ui.ctx();
        let Some(id) = ctx.memory(|memory| memory.focused()) else {
            return Region::Plan;
        };
        let layer = ctx.read_response(id).map(|own| own.layer_id.id);
        if layer == Some(Id::unique(texts::HEADER)) {
            Region::Header
        } else if layer == Some(Id::unique(texts::FOOTER)) {
            Region::Foot
        } else if self.in_panel(id) {
            Region::Panel
        } else {
            Region::Plan
        }
    }

    fn in_panel(&self, id: Id) -> bool {
        self.properties.holds(id)
            || self.review.holds(id)
            || self.vlans.holds(id)
            || self.addressing.holds(id)
            || self.all_relations.holds(id)
    }

    /// Le premier arrêt du tiroir ou du panneau ouvert.
    fn panel_entry(&self, ui: &Ui) -> Option<Id> {
        let layers: Vec<LayerId> = ui.memory(|memory| memory.layer_ids().collect());
        ui.ctx().viewport(|viewport| {
            let widgets = &viewport.prev_pass.widgets;
            let layers = layers.into_iter().filter(|layer| layer.order == Order::Middle);
            let mut all = layers.flat_map(|layer| widgets.get_layer(layer));
            let found = all.find(|own| own.enabled && own.sense.is_focusable() && self.in_panel(own.id));
            found.map(|own| own.id)
        })
    }
}
