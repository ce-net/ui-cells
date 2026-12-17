use crate::{
    account,
    control::{self, Action},
    design::Ink,
    mesh, Community, Event, Page, Twin,
};
use eframe::egui::*;
use ops_earnings::{estimate, Money, STOPS};
use std::{process::Command, thread};

impl Twin {
    pub fn revenue(&mut self, ui: &mut Ui, p: Ink) {
        let f = &self.mesh.fleet;
        let totals = f.totals();
        let n = f.nodes.len() as u32;
        ui.horizontal(|ui| {
            ui.label(RichText::new("Business & earnings").size(18.).strong());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(p.cap("30 DAYS  /  EST."));
            });
        });
        let capacity = self.mesh.capacity.unwrap_or(self.last_limit);
        ui.label(p.label(if cfg!(target_os = "linux") {
            format!("Est. owner share · this laptop at {capacity}% · before costs")
        } else {
            "Est. owner share per laptop · before costs".into()
        }));
        ui.label(
            RichText::new(ops_earnings::at_capacity(capacity).display())
                .color(p.blue)
                .size(22.)
                .strong(),
        );
        ui.label(p.label(format!("Gross at 100%   {}", estimate(1).gross.display())));
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(if f.members == 0 {
                    "No roster connected".into()
                } else {
                    format!("{n} / {} reporting", f.members)
                })
                .strong(),
            );
            ui.label(p.cap(format!("NEXT   {}", f.goal())));
            ui.add(
                ProgressBar::new(n as f32 / f.goal() as f32)
                    .desired_width(ui.available_width().max(40.))
                    .desired_height(5.)
                    .fill(p.good),
            )
            .on_hover_text(format!("Next milestone · {} laptops", f.goal()));
        });
        if n > 0 {
            ui.label(p.label(format!("Est. owner pool   {}", estimate(n).owner.display())));
            ui.label(p.label(format!("Est. org gross   {}", estimate(n).gross.display())));
        }
        if let Some(l) = &self.mesh.local.ledger {
            ui.label(p.label(format!(
                "This laptop payable   {}",
                Money::recorded(l.payable).display()
            )));
        }
        if totals.ledgers > 0 {
            ui.label(p.label(format!(
                "Payable   {}   ·   {} ledgers",
                totals.payable.display(),
                totals.ledgers
            )));
            ui.label(p.label(format!(
                "Paid   {}    ·   {} paid jobs",
                totals.paid.display(),
                totals.paid_jobs
            )));
        } else {
            ui.label(p.label("Waiting for signed organization balances"));
        }
        if totals.jobs > 0 {
            ui.label(p.label(format!(
                "{} active   ·   {} queued   ·   {} completed recently",
                totals.work.active, totals.work.queued, totals.work.done
            )));
        }
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(RichText::new("Monthly projection").strong());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label("laptops");
                ui.add(DragValue::new(&mut self.scenario).range(0..=5000));
            });
        });
        let mut pos = slider_position(self.scenario);
        ui.spacing_mut().slider_width = ui.available_width();
        if ui
            .add(Slider::new(&mut pos, 0.0..=3.).show_value(false))
            .changed()
        {
            self.scenario = laptop_count(pos)
        }
        ui.columns(4, |cols| {
            for (i, n) in STOPS.into_iter().enumerate() {
                let title = if n == 5000 {
                    "5,000".into()
                } else {
                    n.to_string()
                };
                let width = cols[i].available_width();
                if cols[i]
                    .add_sized([width, 23.], p.button(&title, n == self.scenario))
                    .clicked()
                {
                    self.scenario = n
                }
            }
        });
        let forecast = estimate(self.scenario);
        for (name, amount, color) in [
            ("Gross", forecast.gross, p.ink),
            ("Owners", forecast.owner, p.good),
        ] {
            ui.horizontal(|ui| {
                ui.label(p.label(name));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(amount.display())
                            .strong()
                            .color(color)
                            .size(15.),
                    );
                });
            });
        }
        ui.label(p.label(ops_earnings::ASSUMPTIONS).size(11.5));
    }
    pub fn send(&mut self) {
        if self.busy || self.prompt.trim().is_empty() {
            return;
        }
        let Some(device) = &self.device else {
            self.status = "Device identity unavailable".into();
            return;
        };
        if !self.model.1.is_loopback() && !self.mesh.models.contains(&self.model) {
            self.status = "The selected peer is offline. Choose Local Qwen.".into();
            return;
        }
        let (target, ip) = self.model.clone();
        match device.write("message", &target, &self.prompt) {
            Ok(sent) => {
                self.prompt.clear();
                self.busy = true;
                self.history.push(sent.record.clone());
                let tx = self.tx.clone();
                let home = self.home.clone();
                let history = self.history.clone();
                let owner = self.owner.clone();
                let ctx = self.ctx.clone();
                thread::spawn(move || {
                    let _ = tx.send(Event::Reply(
                        account::ask(&home, &sent, &history, &owner, ip),
                        target,
                    ));
                    ctx.request_repaint();
                });
            }
            Err(e) => self.status = e.to_string(),
        }
    }
    pub fn kindly(&mut self, ui: &mut Ui, p: Ink) {
        ui.label(RichText::new("Kindly").size(27.).strong());
        ui.label(p.label(format!(
            "AI and Foreman on CE-Net   /   {} · human owner",
            self.owner
        )));
        ui.horizontal_wrapped(|ui| {
            ui.label(p.cap("CONVERSATION"));
            ui.selectable_value(
                &mut self.model,
                ("Local Qwen".into(), std::net::Ipv4Addr::LOCALHOST),
                "Local Qwen",
            );
            for peer in &self.mesh.models {
                ui.selectable_value(&mut self.model, peer.clone(), format!("Qwen · {}", peer.0));
            }
            if !self.model.1.is_loopback() {
                ui.label(p.label("Sending to this LAN worker over local HTTP"));
            }
        });
        ui.add_space(8.);
        let height = (ui.available_height() - 172.).clamp(270., 520.);
        ui.horizontal_top(|ui|{
        let w=ui.available_width();
        ui.allocate_ui_with_layout(vec2(w*0.68,0.),Layout::top_down(Align::Min),|ui|{
            p.card().show(ui,|ui|{
                ui.set_width(w*0.68-38.);
                ScrollArea::vertical().id_salt("thread").max_height(height).auto_shrink([false,false]).stick_to_bottom(true).show(ui,|ui|{
                    ui.label(p.cap("KINDLY   /   AI"));
                    ui.label("What would you like to build? I can help you plan it, find open-source tools and connect with builders on CE-Net.");
                    for r in self.history.iter().filter(|r|r.target==self.model.0){
                        let mine=r.kind=="message";
                        ui.add_space(6.);
                        Frame::new().fill(if mine{p.tint}else{p.bg}).corner_radius(8).inner_margin(12).show(ui,|ui|{
                            ui.set_width(ui.available_width());
                            ui.label(p.cap(if mine{format!("{}   /   HUMAN",self.owner.to_uppercase())}else if r.kind=="notice"{"FOREMAN   /   DELIVERY".into()}else{"KINDLY   /   AI".into()}));
                            ui.label(mesh::clean(&r.text));
                        });
                    }
                    if self.busy{ui.spinner();ui.label(p.label("Kindly is checking Qwen…"));}
                });
                ui.separator();
                let response=ui.add(TextEdit::singleline(&mut self.prompt).desired_width(f32::INFINITY).hint_text("Message Kindly").margin(Margin::same(10)));
                ui.horizontal_wrapped(|ui|{
                    let enter=response.lost_focus()&&ui.input(|i|i.key_pressed(Key::Enter));
                    if ui.add_enabled(!self.busy && !self.prompt.trim().is_empty(),p.primary("Send")).clicked()||enter{self.send()}
                    ui.label(p.label("Qwen   /   Foreman queue when offline"));
                });
            });
        });
        ui.vertical(|ui|{
            p.card().show(ui,|ui|{
                ui.set_width(ui.available_width());
                ui.label(RichText::new("Open-source community").strong().size(17.));
                ui.label(p.label("Discover builders and contribute to the tools you use."));
                for slot in self.mesh.slots.iter().filter(|s|s.open).take(4){
                    ui.separator();
                    ui.label(&slot.title);
                    if ui.link("Ask about this project").clicked(){
                        self.prompt=format!("Help me contribute to {} and find the builders behind it.",slot.title)
                    }
                }
                if ui.add(p.button("Explore community",true)).clicked(){self.page=Page::Community}
                if ui.add(p.button("Vote or request a feature",false)).clicked(){self.page=Page::Market}
            });
        });
    });
    }
    fn search_all(&mut self) {
        if self.query.trim().is_empty() || self.query.starts_with('-') {
            return;
        }
        let q = self.query.clone();
        let tx = self.tx.clone();
        self.search = "Searching CE-Net…".into();
        let ctx = self.ctx.clone();
        thread::spawn(move || {
            let raw = Command::new("ce-find")
                .arg(q)
                .output()
                .ok()
                .filter(|o| o.status.success())
                .map(|o| mesh::clean(&String::from_utf8_lossy(&o.stdout)))
                .unwrap_or_else(|| "CE search unavailable · local capabilities below".into());
            let _ = tx.send(Event::Search(raw));
            ctx.request_repaint();
        });
    }
    pub fn catalog(&mut self, ui: &mut Ui, p: Ink) {
        let market = self.page == Page::Market;
        let community = self.page == Page::Community;
        let title = if community {
            "Open-source community"
        } else if market {
            "Marketplace"
        } else {
            "Capability explorer"
        };
        ui.label(RichText::new(title).strong().size(26.));
        ui.label(p.label(if market {
            "Vote with your device account or submit a feature to the CE shared drive."
        } else if community {
            "Projects with a local license file come first. Check the project license before reuse."
        } else {
            "Live manifest slots, local apps and global CE-Net search"
        }));
        ui.add_space(5.);
        ui.horizontal(|ui| {
            let edit = ui.add(
                TextEdit::singleline(&mut self.query)
                    .hint_text("Find a capability, project or builder")
                    .margin(Margin::same(9))
                    .desired_width(ui.available_width() - 300.),
            );
            if self.focus {
                edit.request_focus();
                self.focus = false;
            }
            if edit.changed() {
                self.search.clear()
            }
            if ui.add(p.primary("Search CE-Net")).clicked()
                || edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
            {
                self.search_all()
            }
            if ui.add(p.button("Ask Kindly", true)).clicked() {
                self.prompt = self.query.clone();
                self.page = Page::Kindly
            }
            if ui.button("Clear").clicked() {
                self.query.clear();
                self.search.clear()
            }
        });
        if !self.search.is_empty() {
            ui.label(p.label(&self.search));
        }
        if market {
            p.card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.strong(if self.feature_target.is_empty() {
                    "New feature".into()
                } else {
                    format!("For {}", self.feature_target)
                });
                ui.horizontal(|ui| {
                    let edit = ui.add(
                        TextEdit::singleline(&mut self.feature)
                            .hint_text("What should the community build?")
                            .desired_width((ui.available_width() - 165.).max(100.)),
                    );
                    if self.focus_feature {
                        edit.request_focus();
                        edit.scroll_to_me(Some(Align::Center));
                        self.focus_feature = false;
                    }
                    if ui
                        .add_enabled(
                            !self.feature.trim().is_empty() && self.device.is_some(),
                            p.primary("Submit request"),
                        )
                        .clicked()
                    {
                        if let Some(d) = &self.device {
                            match d.write("feature", &self.feature_target, &self.feature) {
                                Ok(_) => {
                                    self.feature.clear();
                                    self.feature_target.clear();
                                    self.status = "Signed request saved to CE drive".into();
                                    self.community = Community::read(&self.home)
                                }
                                Err(e) => self.status = e.to_string(),
                            }
                        }
                    }
                });
                for r in self.community.requests.iter().rev().take(6) {
                    ui.label(p.label(format!(
                        "{}   /   {}   {}",
                        &r.account[..10],
                        mesh::clean(&r.target),
                        mesh::clean(&r.text)
                    )));
                }
            });
        }
        let filter = self.query.to_lowercase();
        let mut count = 0;
        let mut seen = std::collections::BTreeSet::new();
        for (idx, s) in self.mesh.slots.iter().enumerate() {
            if !filter.is_empty()
                && ![&s.title, &s.cap, &s.source, &s.node]
                    .iter()
                    .any(|v| v.to_lowercase().contains(&filter))
            {
                continue;
            }
            if community && !s.open && s.source.is_empty() {
                continue;
            }
            if (market || community) && (s.project.is_empty() || !seen.insert(s.project.clone())) {
                continue;
            }
            count += 1;
            ui.push_id(idx, |ui| {
                Frame::new()
                    .fill(p.paper)
                    .stroke(Stroke::new(1.0_f32, p.line))
                    .inner_margin(12)
                    .corner_radius(6)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("•").color(if s.status == "live" {
                                p.good
                            } else {
                                p.sub
                            }));
                            ui.label(
                                RichText::new(s.title.chars().take(47).collect::<String>())
                                    .strong(),
                            );
                            ui.label(p.cap(&s.node));
                            if s.open {
                                ui.label(p.cap("LICENSE").color(p.good));
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if market {
                                    if ui.add(p.button("Request", false)).clicked() {
                                        self.feature_target = s.project.clone();
                                        self.focus_feature = true;
                                        ui.ctx().request_repaint();
                                    }
                                    if let Some(d) = &self.device {
                                        let voted = self
                                            .community
                                            .votes
                                            .get(&(s.project.clone(), d.public.clone()))
                                            == Some(&true);
                                        if ui
                                            .add(p.button(
                                                &format!(
                                                    "{}   {}",
                                                    if voted { "Voted" } else { "Vote" },
                                                    self.community.count(&s.project)
                                                ),
                                                voted,
                                            ))
                                            .clicked()
                                        {
                                            match d.write(
                                                "vote",
                                                &s.project,
                                                if voted { "undo" } else { "up" },
                                            ) {
                                                Ok(_) => {
                                                    self.community = Community::read(&self.home);
                                                    self.status =
                                                        "Signed vote saved to CE drive".into()
                                                }
                                                Err(e) => self.status = e.to_string(),
                                            }
                                        }
                                    }
                                } else if community
                                    && ui.add(p.button("Ask Kindly", true)).clicked()
                                {
                                    self.prompt = format!(
                                        "Find the builders and contribution guide for {}.",
                                        s.title
                                    );
                                    self.page = Page::Kindly;
                                }
                                if !s.site.is_empty()
                                    && ui
                                        .link(&s.site)
                                        .on_hover_text("Copy capability URI")
                                        .clicked()
                                {
                                    ui.ctx().copy_text(s.site.clone());
                                    self.status = "Copied capability URI".into();
                                }
                            });
                        });
                        ui.label(p.label(format!("{}   /   {}   {}", s.cap, s.status, s.source)));
                        if !s.data.is_empty() && !market && !community {
                            ui.collapsing("Inspect slot", |ui| {
                                ui.monospace(&s.data);
                            });
                        }
                    });
            });
        }
        if count == 0 {
            ui.label(p.label("No matching capabilities. Try global search or ask Kindly."));
        }
    }
    pub fn island_amount(&self) -> String {
        if let Some(l) = &self.mesh.local.ledger {
            return format!("Payable   {}", Money::recorded(l.payable).display());
        }
        let capacity = if control::enabled() {
            self.mesh.capacity.unwrap_or(self.last_limit)
        } else {
            100
        };
        let amount = ops_earnings::at_capacity(capacity).display();
        format!("Per laptop   {amount}  est. / mo")
    }
    fn dispatch(&mut self, action: Action) {
        if self.pending {
            return;
        }
        self.pending = true;
        self.status = "Applying CE worker policy…".into();
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        thread::spawn(move || {
            let _ = tx.send(Event::Policy(control::execute(action)));
            ctx.request_repaint();
        });
    }
    pub fn island(&mut self, ctx: &Context, p: Ink) {
        Window::new("Corner island")
            .anchor(Align2::RIGHT_BOTTOM, [-22., -56.])
            .default_width(365.)
            .auto_sized()
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.set_max_width(365.);
                ui.label(p.cap("UI.CORNER.ISLAND@1   /   THIS DEVICE"));
                ui.label(
                    RichText::new(self.island_amount())
                        .size(17.)
                        .strong()
                        .color(p.blue),
                );
                if let Some(l) = &self.mesh.local.ledger {
                    ui.label(format!("Paid out   {}", Money::recorded(l.paid).display()));
                } else {
                    ui.label(p.label("Projection per laptop · before power costs"));
                }
                ui.separator();
                ui.label("Local worker capacity");
                let enabled = control::enabled();
                ui.add_enabled_ui(enabled && !self.pending, |ui| {
                    ui.spacing_mut().slider_width = 255.;
                    let r = ui.add(Slider::new(&mut self.limit, 0..=100).show_value(false));
                    ui.label(format!("{}% of CPU across CE workers", self.limit));
                    if r.drag_stopped() || r.changed() && !r.dragged() {
                        self.dispatch(Action::Limit(self.limit))
                    }
                    ui.horizontal(|ui| {
                        for n in [100, 75, 50, 25, 0] {
                            if ui
                                .selectable_label(
                                    n == self.limit,
                                    if n == 0 {
                                        "Pause".to_string()
                                    } else {
                                        format!("{n}%")
                                    },
                                )
                                .clicked()
                            {
                                self.limit = n;
                                self.dispatch(Action::Limit(n))
                            }
                        }
                    });
                    if ui
                        .add(Button::new(
                            RichText::new("Stop heavy tasks").strong().color(p.warn),
                        ))
                        .on_hover_text("Stop the local ce-ai and ce-untrusted slices")
                        .clicked()
                    {
                        self.limit = 0;
                        self.dispatch(Action::Stop)
                    }
                });
                if !enabled {
                    ui.label(p.label("Throttle and Stop are local to Linux CE workers."));
                }
                if !self.status.is_empty() {
                    ui.label(p.label(&self.status));
                }
                if ui.add(p.button("Search the mesh", true)).clicked() {
                    self.quick_search()
                }
            });
    }
}

fn slider_position(n: u32) -> f64 {
    let i = if n <= 50 {
        0
    } else if n <= 500 {
        1
    } else {
        2
    };
    i as f64 + (n.min(5000) - STOPS[i]) as f64 / (STOPS[i + 1] - STOPS[i]) as f64
}
fn laptop_count(x: f64) -> u32 {
    let x = x.clamp(0., 3.);
    let i = (x as usize).min(2);
    STOPS[i] + ((x - i as f64) * (STOPS[i + 1] - STOPS[i]) as f64).round() as u32
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn each_laptop_count_round_trips() {
        for n in 0..=5000 {
            assert_eq!(laptop_count(slider_position(n)), n)
        }
    }
}
