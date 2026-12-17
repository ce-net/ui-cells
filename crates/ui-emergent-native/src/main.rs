#![forbid(unsafe_code)]
mod account;
mod control;
mod design;
mod mesh;
mod panels;
mod stream;
use account::{Community, Device, Record};
use design::Ink;
use eframe::egui::*;
use mesh::Mesh;

use std::{
    env, fs,
    path::PathBuf,
    sync::{mpsc, Arc},
    thread,
    time::Duration,
};

#[derive(PartialEq, Eq, Clone, Copy)]
enum Page {
    Overview,
    Slots,
    Kindly,
    Community,
    Market,
}
enum Event {
    Snapshot(Box<Mesh>, Community),
    Reply(Result<String, String>, String),
    Search(String),
    Policy(Result<String, String>),
}
struct Twin {
    home: PathBuf,
    device: Option<Arc<Device>>,
    dark: bool,
    mesh: Mesh,
    page: Page,
    community: Community,
    tx: mpsc::Sender<Event>,
    rx: mpsc::Receiver<Event>,
    prompt: String,
    history: Vec<Record>,
    busy: bool,
    query: String,
    search: String,
    feature: String,
    feature_target: String,
    scenario: u32,
    island: bool,
    limit: u32,
    status: String,
    focus: bool,
    local: String,
    pending: bool,
    capture: Option<PathBuf>,
    ready: bool,
    owner: String,
    ctx: Context,
    shot_pending: bool,
    last_limit: u32,
    focus_feature: bool,
    model: (String, std::net::Ipv4Addr),
}
impl Twin {
    fn new(cc: &eframe::CreationContext<'_>, home: PathBuf) -> Self {
        let dark = fs::read_to_string(home.join(".local/share/ce-chat/twin/theme"))
            .is_ok_and(|v| v.trim() == "dark");
        Ink::new(dark).apply(&cc.egui_ctx, dark);
        let device = Device::load(&home).ok().map(Arc::new);
        let history = device.as_ref().map(|d| d.history()).unwrap_or_default();
        let (tx, rx) = mpsc::channel();
        let sender = tx.clone();
        let dir = home.clone();
        let ctx = cc.egui_ctx.clone();
        let mut load = mesh::LoadSampler::default();
        let updates = stream::subscribe();
        let mut snapshot = None;
        thread::spawn(move || loop {
            match updates.recv_timeout(Duration::from_secs(4)) {
                Ok(next) => snapshot = next,
                Err(mpsc::RecvTimeoutError::Timeout) => (),
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
            let mut snap = Mesh::load(&dir, snapshot.as_ref());
            load.fill(&mut snap.thermal);
            let community = Community::read(&dir);
            if sender
                .send(Event::Snapshot(Box::new(snap), community))
                .is_err()
            {
                break;
            }
            ctx.request_repaint();
        });
        let page = match env::args().nth(1).as_deref() {
            Some("kindly") => Page::Kindly,
            Some("marketplace") => Page::Market,
            Some("community") => Page::Community,
            Some("slots") => Page::Slots,
            _ => Page::Overview,
        };
        let owner = device
            .as_ref()
            .map(|d| d.owner())
            .unwrap_or_else(|| "Local user".into());
        let local = if cfg!(target_os = "macos") {
            if owner == "Device owner" {
                "This Mac".to_owned()
            } else {
                format!("{owner}’s Mac")
            }
        } else {
            fs::read_to_string("/etc/hostname")
                .unwrap_or_else(|_| "This laptop".into())
                .trim()
                .to_owned()
        };
        Self {
            home,
            owner,
            ctx: cc.egui_ctx.clone(),
            shot_pending: false,
            last_limit: 100,
            focus_feature: false,
            model: ("Local Qwen".into(), std::net::Ipv4Addr::LOCALHOST),
            device,
            dark,
            mesh: Mesh::default(),
            page,
            community: Community::default(),
            tx,
            rx,
            prompt: String::new(),
            history,
            busy: false,
            query: String::new(),
            search: String::new(),
            feature: String::new(),
            feature_target: String::new(),
            scenario: 50,
            island: env::args().any(|s| s == "island"),
            limit: 100,
            status: String::new(),
            focus: false,
            local,
            pending: false,
            capture: env::var_os("CE_TWIN_CAPTURE").map(Into::into),
            ready: false,
        }
    }
    fn read_events(&mut self) {
        while let Ok(event) = self.rx.try_recv() {
            match event {
                Event::Snapshot(m, c) => {
                    if !self.pending && !self.island {
                        if let Some(n) = m.capacity {
                            self.limit = n;
                            self.last_limit = n;
                        }
                    }
                    self.mesh = *m;
                    self.community = c;
                    self.ready = true
                }
                Event::Reply(result, target) => {
                    let (kind, text) = match result {
                        Ok(s) => ("reply", s),
                        Err(s) => ("notice", s),
                    };
                    self.busy = false;
                    if let Some(d) = &self.device {
                        match d.write(kind, &target, &text) {
                            Ok(msg) => self.history.push(msg.record),
                            Err(e) => self.status = format!("Cannot save reply · {e}"),
                        }
                    }
                }
                Event::Search(results) => self.search = results,
                Event::Policy(status) => {
                    self.pending = false;
                    self.status = match status {
                        Ok(msg) => {
                            self.last_limit = self.limit;
                            msg
                        }
                        Err(msg) => {
                            self.limit = self.last_limit;
                            msg
                        }
                    }
                }
            }
        }
    }
    fn header(&mut self, ctx: &Context, p: Ink) {
        TopBottomPanel::top("header")
            .frame(
                Frame::new()
                    .fill(p.paper)
                    .inner_margin(Margin::symmetric(23, 13)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.set_height(35.);
                    design::logo(ui, p);
                    ui.label(RichText::new("CE-Net").strong().size(21.));
                    ui.add_space(17.);
                    for (page, title) in [
                        (Page::Overview, "Digital twin"),
                        (Page::Slots, "Capabilities"),
                        (Page::Kindly, "Kindly"),
                        (Page::Community, "Community"),
                        (Page::Market, "Marketplace"),
                    ] {
                        if ui.add(p.button(title, self.page == page)).clicked() {
                            self.page = page;
                            self.query.clear();
                            self.search.clear();
                            self.status.clear();
                            self.island = false;
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add(
                                p.button(if self.dark { "Light mode" } else { "Dark mode" }, false),
                            )
                            .clicked()
                        {
                            self.dark = !self.dark;
                            Ink::new(self.dark).apply(ctx, self.dark);
                            let _ = fs::create_dir_all(self.home.join(".local/share/ce-chat/twin"));
                            if fs::write(
                                self.home.join(".local/share/ce-chat/twin/theme"),
                                if self.dark { "dark" } else { "light" },
                            )
                            .is_err()
                            {
                                self.status = "Theme applies for this session".into();
                            }
                        }
                        let mark = if self.mesh.connected {
                            "●   LIVE"
                        } else if self.ready {
                            "●   LOCAL"
                        } else {
                            "CONNECTING"
                        };
                        ui.label(p.cap(mark).color(if self.mesh.connected {
                            p.good
                        } else {
                            p.sub
                        }));
                    });
                });
            });
    }
    fn toolbar(&mut self, ctx: &Context, p: Ink) {
        TopBottomPanel::bottom("island rail")
            .frame(
                Frame::new()
                    .fill(p.paper)
                    .inner_margin(Margin::symmetric(22, 8)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(p.cap(format!("{}   /   HUMAN", self.owner.to_uppercase())));
                    if let Some(device) = &self.device {
                        ui.label(p.cap(format!("Ed25519   {}", &device.public[..12])))
                            .on_hover_text(&device.public);
                    } else {
                        ui.label(p.cap("Device signing unavailable").color(p.warn));
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let amount = self.island_amount();
                        let heavy = self.mesh.thermal.usage.unwrap_or(0.) > 50.
                            || self.mesh.thermal.ram.unwrap_or(0.) > 40.;
                        let sign = if heavy { "High load" } else { "OPS" };
                        let button = Button::new(
                            RichText::new(format!(
                                "{sign}     {amount}     {} ",
                                if self.island { "−" } else { "+" }
                            ))
                            .color(if heavy { p.warn } else { p.blue })
                            .strong(),
                        )
                        .corner_radius(16)
                        .fill(p.tint);
                        if ui
                            .add(button)
                            .on_hover_text("Corner island · earnings, controls and search")
                            .clicked()
                        {
                            self.island = !self.island
                        }
                        if ui
                            .add(p.button(
                                if cfg!(target_os = "macos") {
                                    "Search   ⌘ K"
                                } else {
                                    "Search   Ctrl K"
                                },
                                false,
                            ))
                            .clicked()
                        {
                            self.quick_search()
                        }
                    });
                });
            });
        if self.island {
            self.island(ctx, p)
        }
    }
    fn quick_search(&mut self) {
        self.page = Page::Slots;
        self.focus = true;
        self.island = false
    }
    fn overview(&mut self, ui: &mut Ui, p: Ink) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Personal mesh").strong().size(28.));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(p.cap(format!(
                    "REV  {:04}    /    {} VIEWS",
                    self.mesh.revision,
                    self.mesh.slots.len()
                )));
                ui.label(p.label(&self.mesh.work));
            });
        });
        ui.add_space(7.);
        let w = ui.available_width();
        let left = ((w - 16.) * 0.57).floor();
        let right = w - 16. - left;
        ui.horizontal_top(|ui|{
            ui.spacing_mut().item_spacing.x=16.;
            ui.allocate_ui_with_layout(vec2(left,0.),Layout::top_down(Align::Min),|ui|{
                p.card().show(ui,|ui|{
                    ui.set_width(left-38.);ui.set_min_height(321.);
                    ui.horizontal(|ui|{
                        ui.label(RichText::new("Node topology").size(18.).strong());
                        ui.with_layout(Layout::right_to_left(Align::Center),|ui|{
                            let peers=&self.mesh.machines;
                            ui.label(p.cap(format!("{} / {} CONNECTED",1+peers.iter().filter(|v|v.online).count(),peers.len()+1)));
                        });
                    });
                    design::topology(ui,p,&self.mesh,&self.local);
                    ui.add_space(2.);design::sensors(ui,p,&self.mesh);
                });
                ui.add_space(5.);
                p.card().show(ui,|ui|{
                    ui.set_width(left-38.);
                    ui.horizontal(|ui|{
                        ui.label(RichText::new("Live capability slots").strong().size(17.));
                        ui.with_layout(Layout::right_to_left(Align::Center),|ui|if ui.add(p.button("Explore all",true)).clicked(){self.page=Page::Slots});
                    });
                    let mut seen=std::collections::BTreeSet::new();
                    for s in self.mesh.slots.iter().filter(|s|s.status!="offline" && seen.insert(&s.title)).take(5){
                        ui.separator();
                        ui.horizontal(|ui|{
                            let (dot,_)=ui.allocate_exact_size(vec2(8.,16.),Sense::hover());
                            ui.painter().circle_filled(dot.center(),3.,if s.status=="live"{p.good}else{p.blue});
                            if ui.add(Button::new(RichText::new(s.title.chars().take(34).collect::<String>()).strong()).frame(false)).clicked(){self.page=Page::Slots;self.query=s.title.clone()}
                            ui.with_layout(Layout::right_to_left(Align::Center),|ui|{ui.label(p.cap(s.node.chars().take(20).collect::<String>()));});
                        });
                    }
                    if self.mesh.slots.is_empty(){ui.label(p.label("Discovering local and mesh capabilities…"));}
                });
            });
            ui.allocate_ui_with_layout(vec2(right,0.),Layout::top_down(Align::Min),|ui|{
                p.card().show(ui,|ui|{ui.set_width(right-38.);ui.set_min_height(321.);self.revenue(ui,p);});
                ui.add_space(5.);
                p.card().show(ui,|ui|{
                    ui.set_width(right-38.);ui.set_min_height(175.);
                    ui.horizontal(|ui|{
                        ui.label(RichText::new("Kindly").strong().size(18.));ui.label(p.cap("AI  /  FOREMAN"));
                    });
                    ui.label(p.label("Ask Kindly to help you build something, find an open-source project or connect with builders."));
                    ui.add_space(4.);
                    let edit=ui.add(TextEdit::singleline(&mut self.prompt).desired_width(f32::INFINITY).hint_text("What would you like to build?").margin(Margin::same(10)));
                    let enter=edit.lost_focus() && ui.input(|i|i.key_pressed(Key::Enter));
                    if ui.add(p.primary("Open Kindly")).clicked()||enter{self.page=Page::Kindly;if enter{self.send()}}
                });
            });
        });
    }
}
impl eframe::App for Twin {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.read_events();
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::K)) {
            self.quick_search()
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.island = false;
        }
        let p = Ink::new(self.dark);
        self.header(ctx, p);
        self.toolbar(ctx, p);
        CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(p.bg)
                    .inner_margin(Margin::symmetric(25, 17)),
            )
            .show(ctx, |ui| {
                ScrollArea::vertical()
                    .id_salt(self.page as u8)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if !self.status.is_empty() && !self.island {
                            ui.label(p.label(&self.status));
                        }
                        match self.page {
                            Page::Overview => self.overview(ui, p),
                            Page::Kindly => self.kindly(ui, p),
                            _ => self.catalog(ui, p),
                        }
                    });
            });
        if self.capture.is_some() && self.ready {
            if let Some(image) = ctx.input(|i| {
                i.events.iter().find_map(|event| match event {
                    eframe::egui::Event::Screenshot { image, .. } => Some(image.clone()),
                    _ => None,
                })
            }) {
                let pixels = image
                    .pixels
                    .iter()
                    .flat_map(|c| c.to_array())
                    .collect::<Vec<u8>>();
                let file = self.capture.take().unwrap();
                if let Err(e) = image::save_buffer(
                    file,
                    &pixels,
                    image.width() as u32,
                    image.height() as u32,
                    image::ColorType::Rgba8,
                ) {
                    eprintln!("capture failed: {e}")
                }
            } else if !self.shot_pending {
                self.shot_pending = true;
                ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()));
            }
        }
        ctx.request_repaint_after(Duration::from_secs(2));
    }
}

fn main() -> eframe::Result<()> {
    let Some(home) = env::var_os("HOME").map(PathBuf::from) else {
        eprintln!("Run Digital Twin in a user session with HOME");
        std::process::exit(1)
    };
    if env::args().nth(1).as_deref() == Some("--set-display-name") {
        let name = env::args().nth(2).unwrap_or_default();
        if let Err(e) = Device::load(&home).and_then(|d| d.set_owner(&name)) {
            eprintln!("Profile error: {e}");
            std::process::exit(1)
        }
        return Ok(());
    }
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Wgpu,
        viewport: ViewportBuilder::default()
            .with_title("CE-Net  ·  Personal Mesh")
            .with_inner_size([1260., 840.])
            .with_min_inner_size([1024., 660.]),
        ..Default::default()
    };
    eframe::run_native(
        "CE-Net Digital Twin",
        options,
        Box::new(move |cc| {
            if let Some(state) = &cc.wgpu_render_state {
                eprintln!(
                    "CE-Net render adapter: {:?}",
                    state.adapter.get_info().backend
                );
            }
            Ok(Box::new(Twin::new(cc, home)))
        }),
    )
}
