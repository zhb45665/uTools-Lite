use super::*;
impl App {
    pub(super) fn child_id(i: usize) -> ViewportId {
        ViewportId::from_hash_of(("tool", i))
    }
    pub(super) fn detach(&mut self, ctx: &Context, i: usize) {
        self.floating[i] = true;
        self.messages[i] = std::mem::take(&mut self.status);
        self.switch_root(ctx, HOME);
        ctx.request_repaint();
    }
    pub(super) fn ocr_status(&mut self, s: String) {
        if self.floating[4] {
            self.messages[4] = s
        } else {
            self.status = s
        }
    }
    pub(super) fn children(&mut self, ctx: &Context, bg: Color32) {
        for i in 0..self.floating.len() {
            if !self.floating[i] {
                continue;
            }
            let name = TOOLS[i].0;
            let root_page = self.page;
            let root_focus = self.focus;
            self.page = i;
            self.focus = false;
            std::mem::swap(&mut self.messages[i], &mut self.status);
            let builder = ViewportBuilder::default()
                .with_title(format!("{name} · uTools Lite"))
                .with_inner_size(if i == 0 || i == 6 {
                    [824., 560.]
                } else {
                    [980., 660.]
                })
                .with_min_inner_size([700., 475.])
                .with_decorations(false)
                .with_resizable(true)
                .with_drag_and_drop(true);
            ctx.show_viewport_immediate(Self::child_id(i), builder, |cx, _| {
                if cx.input(|s| s.viewport().close_requested() || s.key_pressed(Key::Escape)) {
                    self.go(cx, HOME);
                    if self.floating[i] {
                        cx.send_viewport_cmd(ViewportCommand::CancelClose)
                    } else {
                        return;
                    }
                }
                if i == 5 {
                    if cx.input(|s| s.viewport().minimized == Some(true)) {
                        self.vault.lock()
                    }
                    self.vault.tick(cx);
                }
                if i == 4 {
                    if let Some(p) =
                        cx.input(|s| s.raw.dropped_files.first().and_then(|f| f.path.clone()))
                    {
                        self.scan(cx, Job::Read(Some(p)))
                    }
                }
                CentralPanel::default()
                    .frame(Frame::new().fill(bg))
                    .show(cx, |ui| {
                        ui.push_id(("tool", i), |ui| self.tools(ui));
                    });
            });
            std::mem::swap(&mut self.messages[i], &mut self.status);
            self.page = root_page;
            self.focus = root_focus;
        }
    }
}
