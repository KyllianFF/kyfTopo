//! Les ports d'un seul VLAN (planche 2T, onglet Réseau) : un clic sur lui ne montre plus qu'eux, jusqu'à ce qu'on l'enlève ici.

use super::ports::{Holder, Ports};
use super::{Enter, Properties};
use crate::theme::{Palette, RADIUS_TOUCH, SMALL, strong};
use crate::widgets::{Glyph, SMALL_HEIGHT, announce, clip_node, focus_ring, written};
use eframe::egui::{CursorIcon, Id, Rect, Sense, Stroke, StrokeKind, Ui, WidgetInfo, accesskit::Role, vec2};
use kyf_app::details::{self, PortList, Shown};
use kyf_app::files::Work;
use kyf_app::model::{ObjectId, VlanId};

/// Avant le texte, et la place de la croix après lui.
const PAD: f32 = 8.0;
const CROSS: f32 = 24.0;

fn drop_id(key: &(Work, ObjectId)) -> Id {
    Id::unique(("VLAN des ports montrés", key.0, &key.1))
}

impl Ports {
    /// Ne montre plus que les ports de ce VLAN. Rien d'autre n'en cache ni n'en ajoute ; les ports choisis le restent.
    pub(super) fn only(&mut self, key: (Work, ObjectId), vlan: VlanId) {
        if self.key.as_ref() != Some(&key) {
            *self = Self::default();
            self.key = Some(key);
        }
        self.filter.clear();
        (self.shown, self.vlan) = (Shown::All, Some(vlan));
        (self.open, self.row) = (None, None);
    }

    /// Un autre équipement vient : le VLAN montré était pour celui d'avant.
    pub(super) fn follows(&mut self, device: Option<(Work, &ObjectId)>) {
        let own = self.key.as_ref().map(|(work, device)| (*work, device));
        if device.is_some() && device != own {
            self.vlan = None;
        }
    }

    /// Montre de nouveau les ports de tous les VLAN. `None` : c'était déjà le cas.
    pub(super) fn every_vlan(&mut self) -> Option<Enter> {
        self.vlan.take().map(|_| Enter::First)
    }

    /// Où va le clavier quand aucune ligne ne se voit, si un filtre les cache : à ce qui l'enlève.
    pub(super) fn way_out(&self, key: &(Work, ObjectId)) -> Option<Id> {
        if !self.filter.is_empty() {
            return Some(super::ports::filter_id(key));
        }
        let own = self.vlan.map(|_| drop_id(key));
        own.or_else(|| (self.shown != Shown::All).then(|| super::ports::filter_id(key)))
    }
}

impl Properties {
    /// Le VLAN dont seuls les ports se montrent, et sa croix. Il s'enlève d'un clic n'importe où sur lui.
    pub(super) fn only_vlan(
        &mut self,
        ui: &mut Ui,
        palette: &Palette,
        key: &(Work, ObjectId),
        (list, vlan, count): (&PortList, VlanId, usize),
    ) {
        let (_, line) = ui.allocate_space(vec2(ui.available_width(), SMALL_HEIGHT));
        let text = list.vlan_named(vlan);
        announce(ui, "VLAN montré", line.min, &details::vlan_shown(&text, count));
        let needs = PAD + super::ports::breadth(ui, &text, strong(SMALL)) + 1.0 + CROSS;
        let rect = Rect::from_min_size(line.min, vec2(needs.min(line.width()), line.height()));
        let id = drop_id(key);
        let response = ui.interact(rect, id, Sense::click());
        self.own.push(id);
        let spoken = details::drop_vlan(vlan);
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &spoken));
        clip_node(ui, &response);

        let ink = palette.on_active;
        ui.painter().rect_filled(rect, RADIUS_TOUCH, palette.active);
        if response.hovered() {
            let edge = Stroke::new(1.0, ink);
            ui.painter()
                .rect_stroke(rect, RADIUS_TOUCH, edge, StrokeKind::Inside);
        }
        let room = vec2(rect.width() - PAD - CROSS, rect.height());
        written(ui, &text, strong(SMALL), ink, rect.min + vec2(PAD, 0.0), room);
        let cross = rect.right_center() - vec2(CROSS / 2.0, 0.0);
        Glyph::Close.paint(ui.painter(), cross, ink);
        focus_ring(ui, &response, rect, palette);

        if response.has_focus() {
            self.ports.holder = Holder::Vlan;
        }
        if response.clicked() {
            // La liste n'est relue qu'à l'image suivante : le clavier y va alors.
            self.ports.returns = self.ports.every_vlan().is_some();
            self.ports.is_quiet = super::ports::is_pointed(ui);
            ui.ctx().request_repaint();
        }
        let is_cut = needs > line.width();
        let more = if is_cut {
            format!("{spoken} ({text})")
        } else {
            spoken
        };
        response
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(more);
    }
}
