//! Les agrégats d'un équipement, en tête de l'onglet Ports (planche 2M, figure 10) : chacun se déplie pour changer de nom, de ports
//! ou de négociation, ou se défait.

use super::addresses::shortened;
use super::cable::Deed;
use super::panel::{ROWS, Row, See, UNDER_LABEL};
use super::pieces::{Note, Tone, choice, label};
use super::ports::{BETWEEN, breadth, chevron, part};
use super::{Ask, Enter, Entry, Properties};
use crate::bar::menu_frame;
use crate::theme::{Palette, SMALL, TEXT, regular, strong};
use crate::widgets::{
    Button, Glyph, Line, Look, SMALL_HEIGHT, bound_to, clip_node, focus_ring, scroll_aside, written,
};
use eframe::egui::{
    Color32, Id, Popup, PopupCloseBehavior, Rect, ScrollArea, Sense, Stroke, Ui, UiBuilder, WidgetInfo,
    accesskit::Role, pos2, vec2,
};
use kyf_app::Command;
use kyf_app::details::{self, Agreement, BundleLine};
use kyf_app::files::Work;
use kyf_app::model::{Lacp, ObjectId};
use kyf_app::plan::Version;
use std::sync::Arc;

/// La ligne d'un agrégat.
const LINE: f32 = 30.0;
/// Le titre de la rubrique.
const TITLE: f32 = 26.0;
/// L'anneau, et la place qu'il prend.
const RING: (f32, f32) = (18.0, 26.0);
/// La flèche au bout de la ligne.
const CHEVRON: f32 = 16.0;
/// La liste des ports : sa largeur, celle d'une ligne, et combien s'en voient.
const MENU: (f32, f32, usize) = (230.0, 30.0, 9);

/// Ce que l'onglet garde des agrégats.
#[derive(Default)]
pub(super) struct Bundles {
    seen: Option<Arc<Seen>>,
    /// La rubrique est dépliée. Elle le reste d'un équipement à l'autre.
    is_shown: bool,
    /// Celui qui est déplié.
    open: Option<ObjectId>,
    /// Il vient de l'être par une autre vue : il se montre.
    reveals: bool,
}

struct Seen {
    key: (Work, ObjectId, Version),
    lines: Vec<BundleLine>,
    /// Ce qu'ils disent de celui d'en face.
    agreements: Vec<Agreement>,
}

fn line_id(bundle: &ObjectId) -> Id {
    Id::unique(("Agrégat", bundle))
}

fn negotiation_id(bundle: &ObjectId) -> Id {
    Id::unique(("Négociation d'un agrégat", bundle))
}

impl Properties {
    /// Montre cet agrégat dans l'onglet Ports, déplié, avec le clavier.
    pub fn show_bundle(&mut self, bundle: ObjectId) {
        self.tab = super::Tab::Ports;
        self.enters = Some(Enter::At(line_id(&bundle)));
        self.links.bundles.open = Some(bundle);
        self.links.bundles.is_shown = true;
        self.links.bundles.reveals = true;
    }

    /// La même chose, le clavier sur sa négociation.
    pub fn show_negotiation(&mut self, bundle: ObjectId, lacp: Option<Lacp>) {
        let rank = details::NEGOTIATIONS.iter().position(|(own, _)| *own == lacp);
        let choice = negotiation_id(&bundle).with(rank.unwrap_or_default());
        self.show_bundle(bundle);
        self.enters = Some(Enter::At(choice));
    }

    /// La rubrique, si l'équipement a des agrégats.
    pub(super) fn bundles(
        &mut self,
        ui: &mut Ui,
        see: &See<'_>,
        device: &(Work, ObjectId),
        asks: &mut Vec<Ask>,
    ) {
        let key = (device.0, device.1.clone(), see.session.version());
        if self
            .links
            .bundles
            .seen
            .as_ref()
            .is_none_or(|seen| seen.key != key)
        {
            let lines = details::bundles(see.session.document(), &key.1);
            let agreements = details::agreements(see.session.document(), &key.1);
            self.links.bundles.seen = Some(Arc::new(Seen {
                key,
                lines,
                agreements,
            }));
        }
        let Some(seen) = self.links.bundles.seen.clone() else {
            return;
        };
        if seen.lines.is_empty() {
            return;
        }
        ui.add_space(ROWS);
        if self.bundles_title(ui, see.palette, &seen.lines) {
            for line in &seen.lines {
                self.bundle(ui, see, &device.1, line, asks);
            }
        }
    }

    /// « Agrégats 2 », et leurs noms tant que la rubrique est repliée. Rend vrai si elle est dépliée.
    fn bundles_title(&mut self, ui: &mut Ui, palette: &Palette, lines: &[BundleLine]) -> bool {
        let (_, rect) = ui.allocate_space(vec2(ui.available_width(), TITLE));
        let response = ui.interact(rect, Id::unique("Rubrique des agrégats"), Sense::click());
        self.own.push(response.id);
        let is_shown = self.links.bundles.is_shown ^ response.clicked();
        self.links.bundles.is_shown = is_shown;
        let (count, names) = (lines.len().to_string(), lines.iter().map(|line| &*line.title));
        let names = names.collect::<Vec<_>>().join(", ");
        response
            .widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{} {count}", details::BUNDLES)));
        ui.ctx().accesskit_node_builder(response.id, |node| {
            node.set_expanded(is_shown);
            if !is_shown {
                node.set_description(names.clone());
            }
        });
        clip_node(ui, &response);
        if response.hovered() {
            palette.hover(ui.painter(), rect.expand2(vec2(8.0, 0.0)));
        }
        let put = |text: &str, font, color, left: f32| {
            let galley = ui.painter().layout_no_wrap(text.to_owned(), font, color);
            let place = pos2(left, rect.center().y - galley.size().y / 2.0);
            let right = left + galley.size().x;
            ui.painter().galley(place, galley, color);
            right
        };
        let right = put(details::BUNDLES, strong(SMALL), palette.ink, rect.left());
        let right = put(&count, regular(SMALL), palette.second, right + 4.0);
        if !is_shown {
            let end = rect.right() - CHEVRON - 4.0;
            let wide = breadth(ui, &names, regular(SMALL)).min(end - right - BETWEEN);
            let at = pos2(end - wide, rect.top());
            let (font, color) = (regular(SMALL), palette.second);
            written(ui, &names, font, color, at, vec2(wide, TITLE));
        }
        let middle = pos2(rect.right() - CHEVRON / 2.0, rect.center().y);
        chevron(ui, palette.second, middle, is_shown);
        focus_ring(ui, &response, rect.expand2(vec2(3.0, -1.0)), palette);
        is_shown
    }

    fn bundle(
        &mut self,
        ui: &mut Ui,
        see: &See<'_>,
        device: &ObjectId,
        line: &BundleLine,
        asks: &mut Vec<Ask>,
    ) {
        let palette = see.palette;
        let id = line_id(&line.id);
        let is_open = self.links.bundles.open.as_ref() == Some(&line.id);
        let (_, rect) = ui.allocate_space(vec2(ui.available_width(), LINE));
        let response = ui.interact(rect, id, Sense::click());
        self.own.push(id);
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, line.spoken()));
        ui.ctx()
            .accesskit_node_builder(id, |node| node.set_expanded(is_open));
        clip_node(ui, &response);
        if response.clicked() {
            self.links.bundles.open = (!is_open).then(|| line.id.clone());
            ui.ctx().request_repaint();
        }
        if response.hovered() {
            palette.hover(ui.painter(), rect);
        }
        let center = pos2(rect.left() + RING.0 / 2.0 + 1.0, rect.center().y);
        Glyph::Bundle.paint_in(ui.painter(), center, RING.0, palette.ink);
        let breadth = |text: &str, font| {
            let galley = ui
                .painter()
                .layout_no_wrap(text.to_owned(), font, Color32::PLACEHOLDER);
            galley.size().x.ceil() + 1.0
        };
        let (left, right) = (rect.left() + RING.1, rect.right() - CHEVRON - 2.0);
        let size = breadth(&line.size, regular(SMALL));
        let towards = breadth(&line.towards, regular(SMALL));
        let room = right - left - size - BETWEEN;
        // Le nom dit quel agrégat c'est : il garde au moins la moitié.
        let whole = breadth(&line.title, strong(SMALL));
        let name = whole.min((room - towards - BETWEEN).max(room / 2.0).floor());
        let at = |x: f32| pos2(x, rect.top());
        written(
            ui,
            &line.title,
            strong(SMALL),
            palette.ink,
            at(left),
            vec2(name, LINE),
        );
        let next = left + name + BETWEEN;
        written(
            ui,
            &line.size,
            regular(SMALL),
            palette.ink,
            at(next),
            vec2(size, LINE),
        );
        let rest = (right - next - size - BETWEEN).max(0.0);
        let shown = towards.min(rest);
        if shown > 16.0 {
            let room = vec2(shown, LINE);
            written(
                ui,
                &line.towards,
                regular(SMALL),
                palette.second,
                at(right - shown),
                room,
            );
        }
        let middle = pos2(rect.right() - CHEVRON / 2.0, rect.center().y);
        chevron(ui, palette.second, middle, is_open);
        focus_ring(ui, &response, rect.expand2(vec2(5.0, -2.0)), palette);
        if is_open {
            self.unfolded_bundle(ui, see, device, line, asks);
        }
        let end = ui.cursor().top();
        ui.painter()
            .hline(rect.x_range(), end - 0.5, Stroke::new(1.0, palette.rule));
        if is_open && std::mem::take(&mut self.links.bundles.reveals) {
            ui.scroll_to_rect(rect.with_max_y(end), None);
        }
        if name < whole || shown < towards {
            response.on_hover_text(line.spoken());
        }
    }

    /// Son nom, ses ports, sa négociation, et de quoi le défaire.
    fn unfolded_bundle(
        &mut self,
        ui: &mut Ui,
        see: &See<'_>,
        device: &ObjectId,
        line: &BundleLine,
        asks: &mut Vec<Ask>,
    ) {
        let palette = see.palette;
        let whole = ui.available_rect_before_wrap();
        let inside = whole
            .with_min_x(whole.left() + 2.0)
            .with_max_x(whole.right() - 2.0);
        let builder = UiBuilder::new()
            .max_rect(inside.with_min_y(inside.top() + 4.0))
            .scope_id(Id::unique(("Agrégat déplié", &line.id)))
            .accessibility_role(Role::Group)
            .accessibility_label(format!("Agrégat {}", line.title));
        let mut child = ui.new_child(builder);
        let inner = &mut child;
        let place = inner.available_rect_before_wrap();
        let width = ((place.width() - BETWEEN) / 2.0).floor();
        let column = |rank: f32| {
            let left = place.left() + rank * (width + BETWEEN);
            Rect::from_min_max(pos2(left, place.top()), pos2(left + width, place.bottom()))
        };
        let mut first = part(inner, column(0.0), ("Nom d'un agrégat", &line.id));
        let row = Row {
            device,
            field: Entry::BundleName(line.id.clone()),
            name: Entry::Name.label(),
            value: &line.name,
            hint: "",
            font: regular(TEXT),
        };
        self.entry(&mut first, see, row, Vec::new(), asks);
        let mut second = part(inner, column(1.0), ("Ports d'un agrégat", &line.id));
        label(&mut second, palette, details::MEMBERS);
        second.add_space(UNDER_LABEL);
        self.members(&mut second, see, line, asks);
        let bottom = first.min_rect().bottom().max(second.min_rect().bottom());
        inner.advance_cursor_after_rect(Rect::from_min_max(place.min, pos2(place.right(), bottom)));
        inner.add_space(ROWS);
        label(inner, palette, details::NEGOTIATION);
        inner.add_space(UNDER_LABEL);
        // Une valeur que cette version ne connaît pas n'est aucune de celles-ci : rien n'est retenu, et elle demeure tant que l'on ne
        // choisit pas.
        let is_newer = see.session.has_newer_negotiation(&line.id);
        let mut all = details::NEGOTIATIONS.iter();
        let chosen = all.position(|(lacp, _)| *lacp == line.lacp && !is_newer);
        let parts = details::NEGOTIATIONS.map(|(_, name)| name);
        let what = (details::NEGOTIATION, negotiation_id(&line.id));
        let changes = see.session.changes();
        let asked = choice(inner, palette, what, &parts, chosen, changes, &mut self.own);
        if let Some((lacp, _)) = asked.and_then(|rank| details::NEGOTIATIONS.get(rank)) {
            asks.push(Ask::Play(Command::SetLacp {
                bundle: line.id.clone(),
                lacp: *lacp,
            }));
        }
        if is_newer {
            inner.add_space(5.0);
            Note::new(Tone::Plain, details::NEWER_NEGOTIATION.to_owned()).show(inner, palette);
        }
        let seen = self.links.bundles.seen.clone();
        let all = seen.iter().flat_map(|seen| &seen.agreements);
        for own in all.filter(|own| own.bundle == line.id) {
            inner.add_space(5.0);
            let note = Note {
                tone: if own.is_wrong { Tone::Warning } else { Tone::Agreed },
                parts: [String::new(), own.name.clone(), own.text.to_owned()],
                to: Some(own.device.clone()),
            };
            let response = note.show(inner, palette);
            self.own.push(response.id);
            if response.clicked() {
                asks.push(Ask::Go(own.device.clone()));
            }
        }
        if changes {
            inner.add_space(ROWS);
            let button = Button::text(details::UNBUNDLE, Look::Danger).small();
            let place = Rect::from_min_size(inner.cursor().min, vec2(button.needs(inner), SMALL_HEIGHT));
            let response = self.button(inner, palette, (details::UNBUNDLE, button), place);
            inner.advance_cursor_after_rect(place);
            if response.clicked() {
                asks.push(Ask::Deed(Deed::Unbundle(line.id.clone())));
            }
        }
        inner.add_space(ROWS);
        let all = Rect::from_min_max(whole.min, pos2(whole.right(), child.min_rect().bottom()));
        bound_to(&child, all.intersect(ui.clip_rect()));
        ui.advance_cursor_after_rect(all);
    }

    /// « 1/3, 1/4 » : la liste où chaque port entre ou sort. Chacun est un pas, et la liste reste ouverte.
    fn members(&mut self, ui: &mut Ui, see: &See<'_>, line: &BundleLine, asks: &mut Vec<Ask>) {
        let palette = see.palette;
        let width = ui.available_width();
        let short = shortened(ui, &line.ports, width - 2.0 * 10.0 - 22.0, &regular(TEXT));
        let spoken = format!("{} de l'agrégat : {}", details::MEMBERS, line.ports);
        let mut button = Button::text(&spoken, Look::Framed)
            .shows(short.as_deref().unwrap_or(&line.ports))
            .small()
            .opens_list()
            .width(width);
        if short.is_some() {
            button = button.tip(&spoken);
        }
        if !see.session.changes() {
            button = button.because(ui, details::READ_ONLY).width(width);
        }
        let (_, place) = ui.allocate_space(vec2(width, SMALL_HEIGHT));
        let response = self.button(ui, palette, (details::MEMBERS, button), place);
        if !see.session.changes() {
            return;
        }
        let is_open = Popup::is_id_open(ui.ctx(), Popup::default_response_id(&response));
        ui.ctx()
            .accesskit_node_builder(response.id, |node| node.set_expanded(is_open));
        let mut turned = None;
        Popup::menu(&response)
            .accessible_name(details::MEMBERS)
            .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
            .gap(3.0)
            .frame(menu_frame(palette))
            .show(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                scroll_aside(ui, palette);
                let all = details::members(see.session.document(), &line.id);
                let most = MENU.1 * all.len().min(MENU.2) as f32;
                let most = most.min(ui.ctx().content_rect().height() - 120.0);
                ScrollArea::vertical()
                    .max_height(most)
                    .min_scrolled_height(most)
                    .show_rows(ui, MENU.1, all.len(), |ui, range| {
                        for one in all.get(range).into_iter().flatten() {
                            let mut row = Line::new(Role::ListBoxOption, &one.name, MENU.0);
                            row = row.on(one.is_in).aside();
                            row = if one.is_in {
                                row.with(Glyph::Check)
                            } else {
                                row.indent(22.0)
                            };
                            if let Some(why) = &one.why {
                                row = row.because(why).beside();
                            }
                            if row.show(ui, palette).clicked() {
                                turned = Some(details::turn_member(&line.id, &all, &one.id));
                            }
                        }
                    });
            });
        asks.extend(turned.map(|command| Ask::Deed(Deed::Members(command))));
    }
}
