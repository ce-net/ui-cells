use super::{egui, AMBER, BG_PANEL, BORDER, CYAN, EMERALD, INK_DIM};
use ops_earnings::{estimate, now, peer::Roster, Counters, Fleet, Money, ASSUMPTIONS, STOPS};
use std::{fs, path::Path};

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub local: Counters,
    pub fleet: Fleet,
}

impl Snapshot {
    pub fn read() -> Self {
        let ts = now();
        let local = Counters::read(Path::new("/var/lib/ce-os"), ts);
        let org = fs::read_to_string("/etc/ce-os/ops-identity/owner-root.pub").unwrap_or_default();
        let node = fs::read_to_string("/etc/ce-os/ops-identity/sovereign.pub").unwrap_or_default();
        let mut fleet = Fleet::default();
        if let Some(roster) =
            Roster::read(Path::new("/etc/ce-os/ops-fleet.json")).filter(|r| r.org == org.trim())
        {
            if let Some(name) = roster.members.get(node.trim()) {
                fleet = roster.collect(Path::new("/home/defab/ce-os/synced/ops-earnings"), &[], ts);
                // The direct local read always supersedes the replicated copy.
                fleet.nodes.insert(name.clone(), local.clone());
            }
        }
        Self { local, fleet }
    }
}

fn metric(ui: &mut egui::Ui, label: &str, value: &str, color: egui::Color32) {
    ui.label(egui::RichText::new(label).size(12.).color(INK_DIM));
    ui.label(egui::RichText::new(value).size(17.).strong().color(color));
}

fn balances(ui: &mut egui::Ui, balances: Option<(Money, Money)>) {
    if let Some((available, paid)) = balances {
        ui.label(format!("Payable   {}", available.display()));
        ui.label(format!("Paid out   {}", paid.display()));
    } else {
        ui.colored_label(INK_DIM, "Ledger unavailable");
    }
}

fn work(ui: &mut egui::Ui, w: Option<&ops_earnings::Work>) {
    if let Some(w) = w {
        ui.label(format!(
            "{} active   ·   {} queued   ·   {} recent completions",
            w.active, w.queued, w.done
        ));
    } else {
        ui.colored_label(INK_DIM, "Work log unavailable");
    }
}

pub fn panel(ui: &mut egui::Ui, snap: &Snapshot, count: &mut u32) {
    let f = &snap.fleet;
    let n = f.nodes.len() as u32;
    let t = f.totals();
    egui::Frame::new()
        .fill(BG_PANEL)
        .stroke(egui::Stroke::new(1.0_f32, BORDER))
        .inner_margin(egui::Margin::same(16))
        .corner_radius(10.)
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.heading("Business & earnings");
                ui.colored_label(
                    CYAN,
                    if f.members == 0 {
                        "Waiting for organization roster".into()
                    } else {
                        format!("{n} / {} laptops reporting", f.members)
                    },
                );
                ui.label(format!("Next milestone   {n} / {}", f.goal()));
            });
            ui.add(
                egui::ProgressBar::new(n as f32 / f.goal() as f32)
                    .desired_height(4.)
                    .fill(CYAN),
            );
            ui.add_space(6.);
            ui.columns(2, |cols| {
                let one = estimate(1);
                metric(
                    &mut cols[0],
                    "This laptop   ·   estimated owner share / month",
                    &one.owner.display(),
                    EMERALD,
                );
                cols[0].label(format!("Gross   {}", one.gross.display()));
                balances(
                    &mut cols[0],
                    snap.local
                        .ledger
                        .as_ref()
                        .map(|l| (Money::recorded(l.payable), Money::recorded(l.paid))),
                );
                work(&mut cols[0], snap.local.work.as_ref());
                if let Some(l) = &snap.local.ledger {
                    cols[0].small(format!(
                        "{} paid jobs   ·   {} internal jobs",
                        l.paid_jobs, l.internal_jobs
                    ));
                }
                if n > 0 {
                    let all = estimate(n);
                    metric(
                        &mut cols[1],
                        "Organization   ·   estimated owner pool / month",
                        &all.owner.display(),
                        CYAN,
                    );
                    cols[1].label(format!("Gross   {}", all.gross.display()));
                    balances(&mut cols[1], (t.ledgers > 0).then_some((t.payable, t.paid)));
                    work(&mut cols[1], (t.jobs > 0).then_some(&t.work));
                    cols[1].small(format!(
                        "{} / {n} ledgers   ·   {} / {n} work logs",
                        t.ledgers, t.jobs
                    ));
                } else {
                    cols[1].label("Organization");
                    cols[1].colored_label(INK_DIM, "Waiting for CE-Net reports");
                }
            });
            ui.add_space(6.);
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                ui.strong("Monthly revenue scenario");
                ui.add(
                    egui::DragValue::new(count)
                        .range(0..=5000)
                        .suffix(" laptops"),
                );
                for n in STOPS {
                    if ui
                        .selectable_label(
                            *count == n,
                            if n == 5000 {
                                "5,000".to_owned()
                            } else {
                                n.to_string()
                            },
                        )
                        .clicked()
                    {
                        *count = n;
                    }
                }
            });
            ui.spacing_mut().slider_width = ui.available_width();
            ui.add(egui::Slider::new(count, 0..=5000).show_value(false));
            let scenario = estimate(*count);
            ui.columns(2, |cols| {
                metric(
                    &mut cols[0],
                    "Gross revenue",
                    &scenario.gross.display(),
                    AMBER,
                );
                metric(
                    &mut cols[1],
                    "Combined owner share",
                    &scenario.owner.display(),
                    EMERALD,
                );
            });
            ui.small(format!("Estimate only   ·   {ASSUMPTIONS}"));
        });
    ui.add_space(12.);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ops_home_renders_at_minimum_size_and_preserves_selection() {
        let ctx = egui::Context::default();
        let mut count = 500;
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(820., 520.),
            )),
            ..Default::default()
        };
        let out = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let mut s = Snapshot::default();
                s.fleet.nodes.insert("local".into(), Counters::default());
                panel(ui, &s, &mut count);
                assert!(ui.min_rect().width() <= 820.);
            });
        });
        assert!(out.shapes.len() > 15);
        assert_eq!(count, 500);
    }
}
