//! Dessine une feuille : la barre de titre, le plan à gauche ou en bandeau, la page, et ses boutons.
//!
//! Le texte agrandi de Windows agrandit toute la fenêtre, comme un zoom. Ce qui ne doit pas grandir se divise par lui.

mod blocks;
mod pictures;
mod plan;

use crate::sheet::{Block, Press, Sheet, Tone};
use eframe::egui::{
    self, Align, Color32, Context, CornerRadius, Event, Key, Layout, Rect, Response, RichText, ScrollArea,
    Sense, Ui, UiBuilder, WidgetInfo, WidgetText, accesskit::Role, pos2, vec2,
};
use kyf_scene::theme::Theme as Scene;
use kyf_ui::theme::{self, Palette, TEXT, regular, strong};
use kyf_ui::title::{self, CONTROL, Control, Hover, Zones};
use kyf_ui::widgets::{Button, HEIGHT, Look, announce, bound_to, scroll_edge, scroll_style};
use pictures::Pictures;

/// La fenêtre des planches.
pub const SIZE: [f32; 2] = [710.0, 520.0];
/// La plus petite.
pub const LEAST: [f32; 2] = [470.0, 420.0];

/// Le plan de la planche, et son trait.
const PLAN: f32 = 337.0;
/// Plus étroite, la fenêtre met le plan en bandeau.
const WIDE: f32 = 620.0;
/// Plus large, une ligne se lit mal.
const MOST: f32 = 560.0;
const PAD: f32 = 24.0;
const GAP: f32 = 14.0;
/// Le bas du plan.
const CARTOUCHE: f32 = 28.0;
/// Les marges autour des boutons.
const FOOT: f32 = 13.0;
const BETWEEN: f32 = 8.0;

/// Un bouton qui vient d'arriver ne sert pas encore : le second clic d'un double-clic ne lui était pas destiné. C'est le délai d'un double-clic
/// de Windows.
const CALM: f64 = 0.5;

/// Depuis quand ce que l'on voit est là, et depuis quand la souris ou la touche est enfoncée. Un geste ne vaut que s'il a commencé après.
#[derive(Default)]
struct Calm {
    /// Le titre, et son arrivée.
    page: (String, f64),
    /// Les boutons du bas, ceux qui servent, et leur arrivée. Décocher une case peut les changer sans changer de page.
    feet: (String, f64),
    /// Le début du dernier geste.
    began: f64,
    /// Il a déjà servi. Tenue, une touche presse à chaque répétition : un geste ne vaut qu'une fois.
    is_spent: bool,
}

impl Calm {
    /// Regarde cette image : ce qu'elle montre, et ce que la main vient de faire.
    fn look<A>(&mut self, ui: &Ui, sheet: &Sheet<A>) {
        let feet = sheet.presses.iter().filter(|press| press.why_not.is_none());
        let feet = feet.map(|press| press.name).collect::<Vec<_>>().join("\n");
        ui.input(|input| {
            if self.page.0 != sheet.title {
                self.page = (sheet.title.clone(), input.time);
                self.feet.1 = input.time;
            }
            if self.feet.0 != feet {
                self.feet = (feet, input.time);
            }
            let is_start = |event: &Event| match event {
                Event::PointerButton { pressed, .. } => *pressed,
                // Tenue, une touche se répète : son geste a commencé avant.
                Event::Key {
                    key: Key::Enter | Key::Space,
                    pressed,
                    repeat,
                    ..
                } => *pressed && !repeat,
                // Le lecteur d'écran presse d'un seul coup.
                Event::AccessKitActionRequest(_) => true,
                _ => false,
            };
            if input.events.iter().any(is_start) {
                self.began = input.time;
                self.is_spent = false;
            }
        });
    }

    /// Le geste en cours a commencé assez longtemps après cette arrivée, et n'a pas encore servi.
    fn is_over(&self, since: f64) -> bool {
        self.began - since >= CALM && !self.is_spent
    }
}

/// Ce que la fenêtre garde d'une image à l'autre.
#[derive(Default)]
pub struct View {
    pictures: Pictures,
    /// La page de l'image d'avant.
    page: String,
    calm: Calm,
    /// L'image d'avant disait déjà cet échec.
    was_troubled: bool,
    /// Rien ne bouge : Windows le demande.
    pub is_still: bool,
    zones: Zones,
    asks_menu: bool,
}

impl View {
    /// Dessine cette feuille, et rend ce que l'on vient de presser.
    pub fn show<A: Copy>(&mut self, ui: &mut Ui, sheet: &Sheet<A>) -> Option<A> {
        let palette = Palette::now(ui.ctx());
        let whole = ui.ctx().content_rect();
        ui.set_clip_rect(whole);
        ui.painter().rect_filled(whole, 0, palette.surface);
        let arrives = self.page != sheet.title;
        if arrives {
            self.page.clone_from(&sheet.title);
        }
        self.calm.look(ui, sheet);
        announce(ui, "page", whole.min, &sheet.said);

        let bar = whole.with_max_y(whole.top() + bar_height(ui.ctx()));
        self.title(ui, &palette, bar);
        let below = whole.with_min_y(bar.bottom());
        let page = if whole.width() >= WIDE {
            let width = PLAN.max((whole.width() * 0.42).min(whole.width() - PAD * 2.0 - MOST));
            let (left, right) = below.split_left_right_at_x(whole.left() + width.round());
            let (field, foot) = left.split_top_bottom_at_y(left.bottom() - CARTOUCHE);
            self.plan(ui, &palette, sheet, field.with_max_x(field.right() - 1.0), false);
            cartouche(ui, &palette, sheet, foot);
            let edge = Rect::from_min_max(pos2(left.right() - 1.0, left.top()), left.max);
            ui.painter().rect_filled(edge, 0, palette.outline);
            right
        } else {
            let scale = ui.ctx().zoom_factor();
            let (band, page) = below.split_top_bottom_at_y(below.top() + plan::band_height(scale) + 1.0);
            self.plan(ui, &palette, sheet, band.with_max_y(band.bottom() - 1.0), true);
            let edge = band.with_min_y(band.bottom() - 1.0);
            ui.painter().rect_filled(edge, 0, palette.outline);
            page
        };
        let (pressed, top) = foot(ui, &palette, sheet, page, arrives);
        let found = self.page(ui, &palette, sheet, page.with_max_y(top));
        let pressed = pressed.filter(|_| self.calm.is_over(self.calm.feet.1));
        let pressed = pressed.or(found.filter(|_| self.calm.is_over(self.calm.page.1)));
        self.calm.is_spent |= pressed.is_some();
        pressed
    }

    /// Ce que la barre de titre laisse à Windows.
    pub fn zones(&self) -> &Zones {
        &self.zones
    }

    /// Sa hauteur.
    pub fn bar_height(ctx: &Context) -> f32 {
        bar_height(ctx)
    }

    /// Vrai si l'on vient de demander le menu de la fenêtre.
    pub fn take_menu(&mut self) -> bool {
        std::mem::take(&mut self.asks_menu)
    }

    /// Le signe, le nom, et les deux boutons : cette fenêtre ne s'agrandit pas.
    fn title(&mut self, ui: &mut Ui, palette: &Palette, bar: Rect) {
        let scale = ui.ctx().zoom_factor();
        title::ground(ui.painter(), bar, palette);
        let width = (CONTROL / scale).max(28.0);
        let place = |rank: f32| {
            let right = bar.right() - rank * width;
            Rect::from_min_max(pos2(right - width, bar.top()), pos2(right, bar.bottom()))
        };
        let (close, minimize) = (place(0.0), place(1.0));
        let side = 18.0 / scale.sqrt();
        let middle = bar.center().y - 0.5;
        title::sign(ui.painter(), pos2(bar.left() + 11.0 + side / 2.0, middle), side);
        let galley = ui
            .painter()
            .layout_no_wrap("kyfTopo".to_owned(), regular(TEXT), palette.ink);
        let at = pos2(bar.left() + 11.0 + side + 8.0, middle - galley.size().y / 2.0);
        ui.painter().galley(at, galley, palette.ink);
        let controls = [(Control::Minimize, minimize), (Control::Close, close)];
        title::controls(ui, palette, &controls, Hover::Away, false);
        let empty = bar.with_max_x(minimize.left());
        self.zones = Zones {
            drag: title::drag(ui.ctx(), empty),
            maximize: None,
        };
        // Sans Windows, et au clavier : Alt+Espace.
        self.asks_menu = ui.input(|input| input.modifiers.alt && input.key_pressed(Key::Space));
    }

    fn plan<A>(&mut self, ui: &mut Ui, palette: &Palette, sheet: &Sheet<A>, place: Rect, is_band: bool) {
        let painter = ui.painter().with_clip_rect(place);
        let mut drawing = plan::Drawing {
            painter: &painter,
            palette,
            pictures: &mut self.pictures,
            is_still: self.is_still,
        };
        drawing.show(&sheet.plan, place, is_band);
        let response = ui.interact(place, ui.scope_id().with("plan"), Sense::hover());
        let said = format!("Plan. {}", plan::said(&sheet.plan));
        response.widget_info(|| WidgetInfo::labeled(Role::Image, true, &said));
    }

    /// Ce qui est au-dessus des boutons. Trop long, il défile.
    fn page<A: Copy>(&mut self, ui: &mut Ui, palette: &Palette, sheet: &Sheet<A>, place: Rect) -> Option<A> {
        let mut pressed = None;
        let is_new = !std::mem::replace(&mut self.was_troubled, sheet.trouble.is_some());
        let mut inner = ui.new_child(UiBuilder::new().id_salt("page").max_rect(place));
        scroll_style(&mut inner, palette, 8.0);
        inner.spacing_mut().scroll.bar_outer_margin = 4.0;
        let shown = ScrollArea::vertical()
            .id_salt(&sheet.title)
            .auto_shrink(false)
            .show(&mut inner, |ui| {
                let width = (place.width() - 2.0 * PAD).min(MOST);
                let scrolled = ui.available_rect_before_wrap();
                let content = Rect::from_min_size(
                    pos2(place.left() + PAD, scrolled.top() + PAD),
                    vec2(width, f32::INFINITY),
                );
                let builder = UiBuilder::new()
                    .max_rect(content)
                    .layout(Layout::top_down(Align::Min));
                let used = ui.scope_builder(builder, |ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, GAP);
                    self.head(ui, palette, sheet);
                    for (rank, block) in sheet.blocks.iter().enumerate() {
                        // Un titre tient à ce qu'il annonce, et deux cases de suite l'une à l'autre.
                        let before = rank.checked_sub(1).and_then(|rank| sheet.blocks.get(rank));
                        match (before, block) {
                            (Some(Block::Head(..)), _) => ui.add_space(5.0 - GAP),
                            (Some(Block::Checks(_)), Block::Checks(_)) => ui.add_space(8.0 - GAP),
                            _ => {}
                        }
                        let shown = ui.push_id(rank, |ui| {
                            pressed = blocks::show(ui, palette, block).or(pressed);
                        });
                        if is_new && sheet.trouble == Some(rank) {
                            // Plus haut que la place, il se lit depuis son début.
                            let is_tall = shown.response.rect.height() > place.height();
                            let side = if is_tall { Align::Min } else { Align::Max };
                            shown.response.scroll_to_me(Some(side));
                        }
                    }
                });
                // La marge du bas défile aussi.
                let bottom = used.response.rect.bottom() + PAD;
                ui.allocate_rect(scrolled.with_max_y(bottom.max(scrolled.top())), Sense::hover());
            });
        scroll_edge(&inner, palette, &shown);
        bound_to(&inner, place);
        pressed
    }

    fn head<A>(&mut self, ui: &mut Ui, palette: &Palette, sheet: &Sheet<A>) {
        let scale = ui.ctx().zoom_factor();
        if sheet.has_sign {
            let side = 64.0 / scale.sqrt();
            let (place, _) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
            self.pictures
                .paint(ui.painter(), pictures::Picture::Sign, place, false, 1.0);
        }
        if let Some(percent) = sheet.percent {
            let size = 72.0 / scale;
            let text = RichText::new(format!("{percent}\u{a0}%"))
                .font(strong(size))
                .line_height(Some(size))
                .color(palette.ink);
            ui.label(text);
        }
        // Plus le texte de Windows est grand, moins le titre a besoin de le dépasser.
        let size = 23.0 * (1.0 + (scale - 1.0) / 2.0) / scale;
        let name = tidy(&sheet.title);
        let title = RichText::new(&name)
            .font(strong(size))
            .line_height(Some((size * 1.26).round()))
            .color(palette.ink);
        let text = WidgetText::from(title);
        let response = match sheet.glyph {
            None => ui.label(text),
            Some((glyph, tone)) => {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    let (place, _) = ui.allocate_exact_size(vec2(24.0, size * 1.26), Sense::hover());
                    glyph.paint_in(ui.painter(), place.center(), 24.0, tint(palette, tone));
                    ui.add(egui::Label::new(text).wrap())
                })
                .inner
            }
        };
        heading(ui, &response, &name);
    }
}

/// Fait de ce texte un titre, pour un lecteur d'écran. Un simple texte a son nom dans sa valeur ; un titre, non : il faut le lui donner.
fn heading(ui: &Ui, text: &Response, name: &str) {
    ui.ctx().accesskit_node_builder(text.id, |node| {
        node.set_role(Role::Heading);
        node.set_label(name);
        node.clear_value();
    });
}

fn bar_height(ctx: &Context) -> f32 {
    title::HEIGHT.min(48.0 / ctx.zoom_factor()).round()
}

/// La couleur d'un sens.
fn tint(palette: &Palette, tone: Tone) -> Color32 {
    match tone {
        Tone::Warning => palette.warning,
        Tone::Alert => palette.alert,
        Tone::Plain => palette.ink,
    }
}

/// Une espace qui ne se coupe pas devant « : » et dans les guillemets : aucune ligne ne commence par un signe.
fn tidy(text: &str) -> String {
    let mut text = text.to_owned();
    for (loose, tied) in [
        (" :", "\u{a0}:"),
        (" ;", "\u{a0};"),
        (" ?", "\u{a0}?"),
        (" !", "\u{a0}!"),
        ("« ", "«\u{a0}"),
        (" »", "\u{a0}»"),
        (" Mo", "\u{a0}Mo"),
        (" Go", "\u{a0}Go"),
    ] {
        text = text.replace(loose, tied);
    }
    text
}

/// Sous le plan : la version, et où l'on en est.
fn cartouche<A>(ui: &Ui, palette: &Palette, sheet: &Sheet<A>, place: Rect) {
    let painter = ui.painter();
    painter.rect_filled(place, 0, palette.surface);
    painter.rect_filled(place.with_max_y(place.top() + 1.0), 0, palette.outline);
    let middle = place.center().x.round();
    let edge = Rect::from_min_max(pos2(middle, place.top()), pos2(middle + 1.0, place.bottom()));
    painter.rect_filled(edge, 0, palette.outline);
    let write = |left: f32, words: &[(&str, bool)]| {
        let mut at = left + 12.0;
        for (text, is_strong) in words {
            let font = if *is_strong {
                strong(theme::SMALL)
            } else {
                regular(theme::SMALL)
            };
            let galley = painter.layout_no_wrap((*text).to_owned(), font, palette.ink);
            let top = place.center().y + 0.5 - galley.size().y / 2.0;
            let next = at + galley.size().x;
            painter.galley(pos2(at, top), galley, palette.ink);
            at = next;
        }
    };
    write(
        place.left(),
        &[("kyfTopo", true), (&format!(" {}", sheet.version), false)],
    );
    match plan::count(&sheet.plan) {
        Some(count) => write(middle, &[("Câbles ", false), (&format!("{count} sur 9"), true)]),
        None => write(middle, &[(plan::said(&sheet.plan).as_str(), false)]),
    }
}

/// Les boutons, à droite, sur une ligne ; empilés s'ils n'y tiennent pas. Rend celui que l'on presse, et le haut de leur bande.
fn foot<A: Copy>(
    ui: &mut Ui,
    palette: &Palette,
    sheet: &Sheet<A>,
    page: Rect,
    arrives: bool,
) -> (Option<A>, f32) {
    if sheet.presses.is_empty() {
        return (None, page.bottom());
    }
    let button = |press: &Press<A>| {
        let mut button = Button::text(press.name, press.look).enabled(press.why_not.is_none());
        if let Some(glyph) = press.glyph {
            button = button.with(glyph);
        }
        match press.why_not {
            Some(why) => button.tip(why),
            None => button,
        }
    };
    // Un peu plus larges que leur texte, comme sur les planches.
    let widths: Vec<f32> = sheet
        .presses
        .iter()
        .map(|press| button(press).needs(ui) + 8.0)
        .collect();
    let needed = widths.iter().sum::<f32>() + BETWEEN * (widths.len() - 1) as f32;
    let room = page.width() - 2.0 * PAD;
    let is_stacked = needed > room;
    let lines = if is_stacked { widths.len() } else { 1 } as f32;
    let height = lines * HEIGHT + (lines - 1.0) * BETWEEN + 2.0 * FOOT + 1.0;
    let band = page.with_min_y(page.bottom() - height);
    let edge = band.with_max_y(band.top() + 1.0);
    let line = if palette.scene == Scene::Contrast {
        palette.border
    } else {
        palette.outline
    };
    ui.painter().rect_filled(edge, CornerRadius::ZERO, line);

    let mut pressed = None;
    let mut left = page.right() - PAD - needed;
    let mut top = band.top() + 1.0 + FOOT;
    for (press, width) in sheet.presses.iter().zip(widths) {
        let is_aside = press.look == Look::Bare && !is_stacked;
        let place = if is_stacked {
            Rect::from_min_size(pos2(page.left() + PAD, top), vec2(room, HEIGHT))
        } else {
            let left = if is_aside { page.left() + PAD } else { left };
            Rect::from_min_size(pos2(left, top), vec2(width, HEIGHT))
        };
        let builder = UiBuilder::new().id_salt(("bouton", press.name)).max_rect(place);
        let response = ui
            .scope_builder(builder, |ui| button(press).width(place.width()).show(ui, palette))
            .inner;
        if arrives && press.is_first && press.why_not.is_none() {
            response.request_focus();
        }
        if response.clicked() {
            pressed = Some(press.act);
        }
        left += width + BETWEEN;
        if is_stacked {
            top += HEIGHT + BETWEEN;
        }
    }
    // Rien ne garde le clavier d'une page partie.
    if arrives && !sheet.presses.iter().any(|press| press.is_first) {
        ui.memory_mut(|memory| {
            if let Some(focused) = memory.focused() {
                memory.surrender_focus(focused);
            }
        });
    }
    (pressed, band.top())
}

#[cfg(test)]
mod tests {
    use super::tidy;

    #[test]
    fn aucune_ligne_ne_commence_par_un_signe() {
        assert_eq!(
            tidy("Le plan : « Siège » ; 24 Mo ?"),
            "Le plan\u{a0}: «\u{a0}Siège\u{a0}»\u{a0}; 24\u{a0}Mo\u{a0}?"
        );
    }
}
