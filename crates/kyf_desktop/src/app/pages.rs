//! Les pages dans la fenêtre : aller à une autre, et ce que demandent leur liste, un renvoi et « Montrer aussi sur… ».

use super::App;
use crate::also;
use crate::bar::Bars;
use crate::pages::Ask;
use crate::theme::Palette;
use crate::widgets::announce;
use eframe::egui::{Context, Ui};
use kyf_app::model::ObjectId;
use kyf_app::session::Way;
use kyf_app::{Command, PageCommand, page_texts};

impl App {
    /// Regarde cette page, si ce n'est pas déjà elle. Ce qui est en main ou s'écrit est à celle que l'on quitte, et elle retrouve la vue
    /// d'avant le tiroir et le menu des ports.
    pub(super) fn turn_page(&mut self, page: usize, ctx: &Context) {
        if page == self.session().page() || page >= self.session().document().page_count() {
            return;
        }
        // Le second équipement d'une relation peut être sur l'autre page : elle reste en main.
        let own = self.tools.lay_relation();
        self.leave_plan(ctx);
        self.session_mut().go_to_page(page);
        self.arrive_page(ctx);
        self.tools.lift_relation(own);
        ctx.request_repaint();
    }

    /// La page voisine. Au bout, rien.
    pub(super) fn next_page(&mut self, forward: bool, ctx: &Context) {
        if let Some(page) = self.session().next_page(forward) {
            self.turn_page(page, ctx);
        }
    }

    /// La page où cet objet se voit.
    pub(super) fn page_of(&mut self, id: &ObjectId, ctx: &Context) {
        if let Some(page) = self.session().page_with(id) {
            self.turn_page(page, ctx);
        }
    }

    /// Si l'on regarde une autre page du même schéma depuis la dernière fois, ce qui glissait ou se montrait sur l'ancienne s'arrête.
    fn arrive_page(&mut self, ctx: &Context) {
        let now = (self.open.shown(), self.session().page_mark());
        let before = std::mem::replace(&mut self.page, now);
        if before == now {
            return;
        }
        if before.0 != now.0 {
            // La liste était celle de l'autre.
            self.pages.close(ctx, false);
            self.arrived.clear();
            return;
        }
        self.ports.stay();
        self.drawer.stay();
        self.pointed.clear();
        self.travel = None;
        self.arrived = self.session().spoken_page();
    }

    /// Au début d'une image : annuler ou rétablir a pu mener à une autre page.
    pub(super) fn settle_page(&mut self, ui: &Ui) {
        self.arrive_page(ui.ctx());
        announce(ui, "page", ui.max_rect().min, &self.arrived);
    }

    /// Suit un renvoi : sa page, et l'autre bout, choisi.
    pub(super) fn follow_exit(&mut self, way: &Way, bars: &Bars, ui: &Ui) {
        let had_keyboard = self.canvas.has_keyboard(ui);
        let rings = self.canvas.rings(ui);
        self.turn_page(way.page, ui.ctx());
        self.session_mut().arrive(&way.objects, bars.insets());
        if let Some(first) = way.objects.first().filter(|_| had_keyboard) {
            self.canvas.take_keyboard(ui, first);
            self.canvas.comes_back(rings);
        }
        ui.ctx().request_repaint();
    }

    /// Le bouton des pages : ouvre la liste, ou la ferme.
    pub(super) fn turn_pages(&mut self, ui: &Ui) {
        let by_key = !ui.input(|input| input.pointer.any_released());
        let was_open = self.pages.is_open();
        self.keep_typing(ui.ctx());
        if was_open {
            self.pages.close(ui.ctx(), by_key);
            return;
        }
        self.put_away();
        self.pages.open(ui.ctx(), self.open.session().page(), by_key);
    }

    /// Ouvre les actions de cette page, sur son onglet.
    pub(super) fn open_page_menu(&mut self, ui: &Ui, page: usize) {
        self.keep_typing(ui.ctx());
        self.pages.close(ui.ctx(), false);
        self.put_away();
        self.pages.open_lone(ui.ctx(), page);
    }

    /// Écrit le nom de cette page, dans la liste.
    pub(super) fn name_page(&mut self, ui: &Ui, page: usize) {
        if !self.pages.is_open() {
            self.turn_pages(ui);
        }
        self.pages.name(ui.ctx(), self.open.session(), page);
    }

    /// Une page de plus, après celle que l'on regarde : son nom s'écrit aussitôt.
    pub(super) fn new_page(&mut self, ui: &Ui) {
        if !self.pages.is_open() {
            self.turn_pages(ui);
        }
        let after = self.session().page();
        self.do_pages(Ask::Play(PageCommand::Add { after }), ui.ctx());
    }

    /// Les touches de la liste et des onglets, avant que le plan ne les voie.
    pub(super) fn page_keys(&mut self, ui: &Ui, bars: &Bars) {
        let asks = self.pages.listen_tabs(ui.ctx(), self.open.session());
        self.press_all(ui, asks, bars);
        for ask in self.pages.listen(ui.ctx(), self.open.session()) {
            self.do_pages(ask, ui.ctx());
        }
    }

    /// Pose la liste, et fait ce qu'elle demande.
    pub(super) fn show_pages(&mut self, ui: &Ui, palette: &Palette) {
        for ask in self.pages.show(ui, palette, self.open.session()) {
            self.do_pages(ask, ui.ctx());
        }
    }

    fn do_pages(&mut self, ask: Ask, ctx: &Context) {
        ctx.request_repaint();
        let command = match ask {
            Ask::Go(page) => return self.turn_page(page, ctx),
            Ask::Play(command) => command,
        };
        let turns = !matches!(command, PageCommand::Rename { .. } | PageCommand::Move { .. });
        if turns {
            self.leave_plan(ctx);
        }
        let report = match self.session_mut().play(&Command::Pages(command.clone())) {
            Ok(Some(report)) => report,
            Ok(None) => return,
            Err(refused) => return self.refuse(&refused, ctx),
        };
        self.arrive_page(ctx);
        let session = self.open.session();
        match command {
            PageCommand::Add { .. } => self.pages.name(ctx, session, session.page()),
            PageCommand::Duplicate { .. } => self.pages.go_line(ctx, session.page()),
            PageCommand::Move { to, .. } => self.pages.go_line(ctx, to),
            PageCommand::Remove { page } => {
                let last = session.document().page_count() - 1;
                self.pages.go_after(ctx, session.document(), page.min(last));
                let notice = page_texts::page_removed(&report, session.version());
                notice.into_iter().for_each(|notice| self.say(notice));
            }
            _ => {}
        }
    }

    /// Garde le nom d'une page qui s'écrit, comme un clic ailleurs.
    pub(super) fn keep_page_name(&mut self, ctx: &Context) {
        if let Some(command) = self.pages.leave_name() {
            let _ = self.session_mut().play(&Command::Pages(command));
            ctx.request_repaint();
        }
    }

    /// Montre aussi ce qui est choisi sur cette page, ou sur une neuve. On reste sur celle que l'on regarde.
    pub(super) fn show_also(&mut self, on: also::Page, ctx: &Context) {
        self.keep_field(ctx);
        let session = self.session();
        let show = PageCommand::Show {
            objects: session.selection().to_vec(),
            from: session.page(),
            on,
        };
        self.tell_pages(show, page_texts::also_shown, ctx);
    }

    /// Retire ce qui est choisi de toutes les pages.
    pub(super) fn erase(&mut self, ctx: &Context) {
        self.keep_field(ctx);
        // Un équipement verrouillé reste : même si rien ne part, cela se dit.
        let notice = match self.session_mut().erase_selection() {
            Ok(report) => page_texts::erased(&report, self.session().version()),
            Err(refused) => return self.refuse(&refused, ctx),
        };
        let notice = self.session().with_unseen(notice);
        notice.into_iter().for_each(|notice| self.say(notice));
        ctx.request_repaint();
    }

    fn tell_pages(
        &mut self,
        command: PageCommand,
        say: impl FnOnce(&kyf_app::Report, kyf_app::plan::Version) -> Option<kyf_app::texts::Notice>,
        ctx: &Context,
    ) {
        match self.session_mut().play(&Command::Pages(command)) {
            Ok(Some(report)) => {
                let notice = say(&report, self.session().version());
                notice.into_iter().for_each(|notice| self.say(notice));
            }
            Ok(None) => {}
            Err(refused) => self.refuse(&refused, ctx),
        }
        ctx.request_repaint();
    }
}
