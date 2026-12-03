mod gain_dial;
mod input_icons;
mod log;
mod meter;
mod mixer;
mod outputs;
mod pan_dial;
mod pending;
mod routing;
mod shortcuts;
mod source_icons;
mod theme;
mod volume_fader;
mod worker;

use clap::Parser;
use d8_engine::{
    Channel, Command, CommandKey, CommandKind, DeviceSnapshot, Gain, InputType, Mix, PreampState,
};
use eframe::egui::{self, Color32, RichText};
use pending::PendingCommands;
use std::{
    path::PathBuf,
    sync::mpsc::{Receiver, Sender, TryRecvError},
    time::{Duration, Instant},
};
use worker::{Event, Request};

#[derive(Parser)]
#[command(
    name = "d8control",
    version,
    about = "Discrete 8 control surface · egui + wgpu"
)]
struct Options {
    /// Start a preview session that never accesses hardware.
    #[arg(short = 'n', long)]
    dry_run: bool,
    /// Use this Discrete 8 hidraw node when connecting.
    #[arg(short, long)]
    device: Option<PathBuf>,
    /// Saved shared source layout. Omit to use routing.d8routes or the captured draft.
    #[arg(long)]
    routing: Option<PathBuf>,
}

#[derive(Clone, Default)]
struct ChannelStrip {
    draft_gain: i16,
    draft_input: Option<InputType>,
    draft_phantom: bool,
    gain_known: bool,
    observed: Option<PreampState>,
    gain_wait: Option<Instant>,
    input_wait: Option<Instant>,
    phantom_wait: Option<Instant>,
}

impl ChannelStrip {
    fn observe(
        &mut self,
        state: PreampState,
        protected_gain: bool,
        protected_input: bool,
        protected_phantom: bool,
        now: Instant,
    ) {
        self.observed = Some(state);
        let gain_matches = state
            .gain
            .is_some_and(|gain| i16::from(gain.db()) == self.draft_gain);
        if !protected_gain
            && (gain_matches || self.gain_wait.is_none_or(|deadline| now >= deadline))
        {
            self.gain_known = state.gain.is_some();
            if let Some(gain) = state.gain {
                self.draft_gain = i16::from(gain.db());
            }
            self.gain_wait = None;
        }
        if !protected_input
            && (state.input == self.draft_input
                || self.input_wait.is_none_or(|deadline| now >= deadline))
        {
            self.draft_input = state.input;
            self.input_wait = None;
        }
        if !protected_phantom
            && (state.phantom_power() == self.draft_phantom
                || self.phantom_wait.is_none_or(|deadline| now >= deadline))
        {
            self.draft_phantom = state.phantom_power();
            self.phantom_wait = None;
        }
    }
    fn synchronize(&mut self, state: PreampState) {
        self.gain_wait = None;
        self.input_wait = None;
        self.phantom_wait = None;
        self.observe(state, false, false, false, Instant::now());
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Tab {
    #[default]
    Monitor1,
    Monitor2,
    Headphones1,
    Headphones2,
    Log,
    Todo,
    Changelog,
    Settings,
}

struct ControlApp {
    requests: Sender<Request>,
    events: Receiver<Event>,
    meter_feed: meter::MeterFeed,
    channels: [ChannelStrip; 8],
    mixers: [mixer::MixerPanel; 4],
    routing: routing::SharedRouting,
    outputs: outputs::OutputPanel,
    tab: Tab,
    log: log::LogPanel,
    preview: bool,
    device: Option<PathBuf>,
    connected: bool,
    busy: bool,
    syncing: bool,
    in_flight: Option<CommandKey>,
    pending: PendingCommands,
    next_write: Instant,
    session: String,
    error: Option<String>,
    appearance: theme::Appearance,
    debug: bool,
    shortcuts: bool,
}

impl ControlApp {
    fn new(context: &egui::Context, options: Options) -> Self {
        let repaint = context.clone();
        let (requests, events, meter_feed) = worker::start(move || repaint.request_repaint());
        let mut app = Self {
            requests,
            events,
            meter_feed,
            channels: std::array::from_fn(|_| ChannelStrip::default()),
            mixers: std::array::from_fn(|index| {
                mixer::MixerPanel::new(Mix::from_id(index as u8).expect("four mixes"))
            }),
            routing: routing::SharedRouting::new(options.routing),
            outputs: outputs::OutputPanel::default(),
            tab: Tab::default(),
            log: log::LogPanel::default(),
            preview: options.dry_run,
            device: options.device,
            connected: false,
            busy: false,
            syncing: false,
            in_flight: None,
            pending: PendingCommands::default(),
            next_write: Instant::now(),
            session: "Disconnected".into(),
            error: None,
            appearance: theme::Appearance::default(),
            debug: false,
            shortcuts: false,
        };
        app.connect();
        app
    }

    fn request(&mut self, request: Request) {
        match &request {
            Request::Connect { .. } => {
                self.connected = false;
                self.syncing = true;
                self.in_flight = None;
            }
            Request::Refresh => self.syncing = true,
            Request::Disconnect => {
                self.connected = false;
                self.syncing = false;
                self.in_flight = None;
            }
            Request::Send(command) => self.in_flight = Some(command.key()),
        }
        if matches!(request, Request::Connect { .. } | Request::Disconnect) {
            self.pending.clear();
            self.routing.reset_session();
        }
        if self.requests.send(request).is_ok() {
            self.busy = true;
            self.error = None;
        } else {
            self.pending.clear();
            self.routing.reset_session();
            self.busy = false;
            self.connected = false;
            self.session = "Disconnected".into();
            self.error = Some("Device worker stopped. Restart the app to reconnect.".into());
        }
    }

    fn flush_pending(&mut self, context: &egui::Context) {
        if !self.connected || self.syncing || self.busy || self.pending.is_empty() {
            return;
        }
        let now = Instant::now();
        if now < self.next_write {
            context.request_repaint_after(self.next_write - now);
            return;
        }
        if let Some(command) = self.pending.pop() {
            self.next_write = now + Duration::from_millis(20);
            self.request(Request::Send(command));
        }
    }

    fn connect(&mut self) {
        if self.preview && self.routing.preview_layout().is_none() {
            self.error =
                Some("Cannot start preview: the selected routing layout is unavailable".into());
            return;
        }
        self.request(Request::Connect {
            preview: self.preview,
            device: self.device.clone(),
            layout: self.routing.preview_layout().map(Box::new),
        });
    }

    fn apply_snapshot(&mut self, snapshot: DeviceSnapshot) {
        self.pending.clear();
        self.in_flight = None;
        for (strip, state) in self.channels.iter_mut().zip(snapshot.preamps) {
            strip.synchronize(state);
        }
        for mix in Mix::ALL {
            self.mixers[mix.index()].synchronize(snapshot.mixes[mix.index()]);
        }
        self.outputs.synchronize(snapshot.outputs);
        self.routing.synchronize(snapshot.routing, self.preview);
        self.connected = true;
        self.syncing = false;
        self.busy = false;
    }

    fn poll_events(&mut self) {
        loop {
            match self.events.try_recv() {
                Ok(Event::Report(entry)) => self.log.push(*entry),
                Ok(Event::Status {
                    preamps: values,
                    outputs,
                }) => {
                    if self.connected && !self.syncing {
                        self.outputs.observe(outputs, &self.pending, self.in_flight);
                        for (index, (strip, state)) in
                            self.channels.iter_mut().zip(values).enumerate()
                        {
                            let channel = Channel::new(index as u8 + 1).expect("eight channels");
                            let gain = CommandKey::Gain(channel);
                            let input = CommandKey::Input(channel);
                            let phantom = CommandKey::Phantom(channel);
                            strip.observe(
                                state,
                                self.pending.contains(gain) || self.in_flight == Some(gain),
                                self.pending.contains(input) || self.in_flight == Some(input),
                                self.pending.contains(phantom) || self.in_flight == Some(phantom),
                                Instant::now(),
                            );
                        }
                    }
                }
                Ok(Event::Connected { label, snapshot }) => {
                    self.session = label;
                    self.apply_snapshot(*snapshot);
                }
                Ok(Event::Refreshed(snapshot)) => self.apply_snapshot(*snapshot),
                Ok(Event::Sent(command)) => {
                    self.busy = false;
                    self.in_flight = None;
                    self.next_write = Instant::now() + Duration::from_millis(20);
                    if let CommandKind::Routing { table } = command.kind()
                        && !self.routing.written(table, self.preview)
                    {
                        for bank in 8..=12 {
                            self.pending.remove(CommandKey::Routing { bank });
                        }
                    }
                }
                Ok(Event::Disconnected) => {
                    self.pending.clear();
                    self.in_flight = None;
                    self.connected = false;
                    self.syncing = false;
                    self.busy = false;
                    self.session = "Disconnected".into();
                }
                Ok(Event::Failed(error)) => {
                    self.session_failed(error);
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.session_failed(
                        "Device worker stopped. Restart the app to reconnect.".into(),
                    );
                    break;
                }
            }
        }
    }

    fn session_failed(&mut self, error: String) {
        self.pending.clear();
        self.in_flight = None;
        self.busy = false;
        self.syncing = false;
        self.connected = false;
        self.session = "Disconnected".into();
        self.error = Some(error);
        for strip in &mut self.channels {
            strip.gain_known = false;
            strip.observed = None;
        }
    }

    fn channel_strip(&mut self, ui: &mut egui::Ui, index: usize) -> egui::Rect {
        let mut commands = Vec::new();
        let channel = Channel::new(index as u8 + 1).expect("eight channel strips");
        let strip = &mut self.channels[index];
        let card = egui::Frame::group(ui.style())
            .fill(ui.visuals().faint_bg_color)
            .inner_margin(6)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing = egui::vec2(3.0, 4.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("{:02}", index + 1))
                            .size(18.0)
                            .color(self.appearance.accent),
                    );
                    let response = ui
                        .add_enabled(
                            self.connected && !self.syncing && strip.observed.is_some(),
                            egui::Button::new("48V").selected(strip.draft_phantom),
                        )
                        .on_hover_text("48V phantom power");
                    if response.clicked() {
                        strip.draft_phantom = !strip.draft_phantom;
                        strip.phantom_wait = Some(Instant::now() + Duration::from_secs(1));
                        commands.push(Command::phantom(channel, strip.draft_phantom));
                    }
                });
                ui.add_space(4.0);
                let before = strip.draft_gain;
                let gain = ui
                    .vertical_centered(|ui| {
                        ui.add_enabled(
                            self.connected && !self.syncing && strip.gain_known,
                            gain_dial::GainDial {
                                value: &mut strip.draft_gain,
                                known: strip.gain_known,
                                accent: self.appearance.accent,
                            },
                        )
                    })
                    .inner;
                if gain.changed() && before != strip.draft_gain {
                    match Gain::new(strip.draft_gain) {
                        Ok(gain) => {
                            strip.gain_wait = Some(Instant::now() + Duration::from_secs(1));
                            commands.push(Command::gain(channel, gain));
                        }
                        Err(error) => self.error = Some(error.to_string()),
                    }
                }
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    for kind in [InputType::Mic, InputType::Line, InputType::Instrument] {
                        let supported = kind != InputType::Instrument || index < 2;
                        let response = ui
                            .add_enabled_ui(self.connected && !self.syncing && supported, |ui| {
                                input_icons::button(
                                    ui,
                                    kind,
                                    strip.draft_input == Some(kind),
                                    self.appearance.accent,
                                )
                            })
                            .inner;
                        let response = if !supported {
                            response.on_disabled_hover_text(
                                "Instrument mode is available on inputs 1 and 2",
                            )
                        } else {
                            response
                        };
                        if response.clicked() {
                            match Command::input(channel, kind) {
                                Ok(input) => {
                                    strip.draft_input = Some(kind);
                                    strip.input_wait =
                                        Some(Instant::now() + Duration::from_secs(1));
                                    commands.push(input);
                                }
                                Err(error) => self.error = Some(error.to_string()),
                            }
                        }
                    }
                });
            });
        if let Some(state) = strip.observed
            && state.input.is_none()
        {
            card.response.clone().on_hover_text(format!(
                "Unknown input mode 0x{:02x}; choose an icon to set a known mode",
                state.raw_input
            ));
        }
        for command in commands {
            self.pending.push(command);
        }
        card.response.rect
    }

    fn preamps(&mut self, ui: &mut egui::Ui) -> Vec<egui::Rect> {
        let mut rects = Vec::new();
        ui.label(
            RichText::new("PREAMPS")
                .small()
                .strong()
                .color(self.appearance.accent),
        );
        egui::ScrollArea::horizontal()
            .id_salt("preamp-strip")
            .show(ui, |ui| {
                let width = ui.available_width().max(944.0);
                ui.set_width(width);
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.columns(8, |columns| {
                    for (index, column) in columns.iter_mut().enumerate() {
                        rects.push(self.channel_strip(column, index));
                    }
                });
            });
        rects
    }

    fn tabs(&mut self, ui: &mut egui::Ui) {
        if !self.debug && matches!(self.tab, Tab::Log | Tab::Todo | Tab::Changelog) {
            self.tab = Tab::Monitor1;
        }
        let baseline = ui.cursor().top() + 32.0;
        ui.painter().hline(
            ui.available_rect_before_wrap().x_range(),
            baseline,
            egui::Stroke::new(1.0_f32, ui.visuals().widgets.noninteractive.bg_stroke.color),
        );
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for (tab, mix) in [
                (Tab::Monitor1, Mix::Monitor1),
                (Tab::Monitor2, Mix::Monitor2),
                (Tab::Headphones1, Mix::Headphones1),
                (Tab::Headphones2, Mix::Headphones2),
            ] {
                tab_button(ui, &mut self.tab, tab, mix.name(), self.appearance.accent);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.debug {
                    tab_button(ui, &mut self.tab, Tab::Log, "Log", self.appearance.accent);
                }
                tab_button(
                    ui,
                    &mut self.tab,
                    Tab::Settings,
                    "Settings",
                    self.appearance.accent,
                );
                if self.debug {
                    tab_button(
                        ui,
                        &mut self.tab,
                        Tab::Changelog,
                        "Changelog",
                        self.appearance.accent,
                    );
                    tab_button(ui, &mut self.tab, Tab::Todo, "Todo", self.appearance.accent);
                }
            });
        });
    }
}

fn tab_button(ui: &mut egui::Ui, current: &mut Tab, tab: Tab, label: &str, accent: Color32) {
    let active = *current == tab;
    let text = ui.painter().layout_no_wrap(
        label.into(),
        egui::FontId::proportional(14.0),
        if active {
            accent
        } else {
            ui.visuals().text_color()
        },
    );
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2((text.size().x + 28.0).max(80.0), 32.0),
        egui::Sense::click(),
    );
    response.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::SelectableLabel,
            ui.is_enabled(),
            active,
            label,
        )
    });
    let fill = if active {
        ui.visuals().faint_bg_color
    } else {
        ui.style().interact(&response).bg_fill
    };
    let shape = if active {
        rect
    } else {
        rect.with_min_y(rect.top() + 3.0)
    };
    ui.painter().rect(
        shape,
        egui::CornerRadius {
            nw: 6,
            ne: 6,
            sw: 0,
            se: 0,
        },
        fill,
        egui::Stroke::new(
            1.0_f32,
            if response.has_focus() {
                accent
            } else {
                ui.visuals().widgets.noninteractive.bg_stroke.color
            },
        ),
        egui::StrokeKind::Inside,
    );
    if active {
        ui.painter().hline(
            rect.x_range(),
            rect.top() + 1.0,
            egui::Stroke::new(2.0_f32, accent),
        );
        ui.painter().hline(
            (rect.left() + 1.0)..=(rect.right() - 1.0),
            rect.bottom(),
            egui::Stroke::new(3.0_f32, fill),
        );
    }
    ui.painter().galley(
        rect.center() - text.size() / 2.0,
        text,
        ui.visuals().text_color(),
    );
    if response.clicked() {
        *current = tab;
    }
}

const TODO: &str = include_str!("../../../Todo.md");
const CHANGELOG: &str = include_str!("../../../changelog.md");

fn document_tab(ui: &mut egui::Ui, title: &str, text: &str) {
    ui.horizontal(|ui| {
        ui.heading(title);
        ui.weak("Included at compile time");
        if ui.button("Copy").clicked() {
            ui.ctx().copy_text(text.to_owned());
        }
    });
    egui::ScrollArea::vertical()
        .id_salt(title)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.add(
                egui::Label::new(RichText::new(text).monospace())
                    .selectable(true)
                    .wrap(),
            );
        });
}

impl eframe::App for ControlApp {
    fn update(&mut self, context: &egui::Context, _frame: &mut eframe::Frame) {
        self.ui(context);
    }
}

impl ControlApp {
    fn connection_controls(&mut self, ui: &mut egui::Ui) {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("?").on_hover_text("Keyboard shortcuts").clicked() {
                self.shortcuts = !self.shortcuts;
            }
            ui.checkbox(&mut self.debug, "Debug")
                .on_hover_text("Show Log, Todo and Changelog tabs");
            if self.connected {
                if ui
                    .add_enabled(!self.busy, egui::Button::new("Disconnect"))
                    .clicked()
                {
                    self.request(Request::Disconnect);
                }
            } else if ui
                .add_enabled(!self.busy, egui::Button::new("Connect"))
                .clicked()
            {
                self.connect();
            }
            if self.connected
                && ui
                    .add_enabled(
                        !self.busy && self.pending.is_empty() && !self.syncing,
                        egui::Button::new("Refresh"),
                    )
                    .on_hover_text("Read current state without changing settings")
                    .clicked()
            {
                self.request(Request::Refresh);
            }
            ui.add_enabled(
                !self.connected && !self.busy,
                egui::Checkbox::new(&mut self.preview, "Preview"),
            )
            .on_hover_text("No hardware access in preview mode");
            if self.busy {
                ui.spinner();
            }
        });
    }

    fn ui(&mut self, context: &egui::Context) {
        self.poll_events();
        let reading = if self.connected && !self.syncing {
            self.meter_feed.reading(Instant::now())
        } else {
            None
        };
        if let Some((_, remaining)) = reading {
            context.request_repaint_after(remaining);
        }
        let meters = reading.map(|(snapshot, _)| snapshot);
        self.appearance.apply(context, false);
        context.request_repaint_after(Duration::from_secs(2));
        if !context.wants_keyboard_input() {
            if context.input(|input| input.key_pressed(egui::Key::Q)) {
                context.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            if context.input(|input| {
                input.key_pressed(egui::Key::F1) || input.key_pressed(egui::Key::Questionmark)
            }) {
                self.shortcuts = !self.shortcuts;
            }
        }
        egui::TopBottomPanel::top("header").show(context, |ui| {
            ui.add_space(4.0);
            let wide = ui.available_width() >= 740.0;
            ui.horizontal(|ui| {
                ui.heading(
                    RichText::new("Discrete 8 Synergy Core")
                        .size(18.0)
                        .strong()
                        .color(self.appearance.accent),
                );
                let (indicator, response) =
                    ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                ui.painter().circle_filled(
                    indicator.center(),
                    3.0,
                    if self.connected {
                        Color32::LIGHT_GREEN
                    } else {
                        Color32::GRAY
                    },
                );
                response.on_hover_text(format!(
                    "{}\nConnection reads current state without changing settings.",
                    self.session
                ));
                if wide {
                    self.connection_controls(ui);
                }
            });
            if !wide {
                ui.horizontal(|ui| self.connection_controls(ui));
            }
            ui.add_space(4.0);
        });
        egui::TopBottomPanel::top("preamps").show(context, |ui| {
            self.preamps(ui);
        });
        if self.error.is_some() || self.routing.error().is_some() {
            egui::TopBottomPanel::bottom("errors").show(context, |ui| {
                for error in [self.error.as_deref(), self.routing.error()]
                    .into_iter()
                    .flatten()
                {
                    ui.colored_label(Color32::LIGHT_RED, error);
                }
            });
        }
        egui::TopBottomPanel::top("main-tabs")
            .frame(
                egui::Frame::new()
                    .fill(context.style().visuals.panel_fill)
                    .inner_margin(egui::Margin {
                        left: 8,
                        right: 8,
                        top: 8,
                        bottom: 0,
                    }),
            )
            .show(context, |ui| {
                egui::ScrollArea::horizontal()
                    .id_salt("main-tabs-scroll")
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width().max(if self.debug {
                            800.0
                        } else {
                            540.0
                        }));
                        self.tabs(ui);
                    });
            });
        egui::SidePanel::right("main-outputs")
            .exact_width(232.0)
            .resizable(false)
            .show(context, |ui| {
                for command in self.outputs.ui(
                    ui,
                    self.connected && !self.syncing,
                    self.preview,
                    self.appearance.accent,
                    meters.as_ref(),
                ) {
                    self.pending.push(command);
                }
            });
        egui::CentralPanel::default().show(context, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            egui::Frame::new()
                .fill(ui.visuals().faint_bg_color)
                .inner_margin(8)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;
                    ui.set_min_size(ui.available_size());
                    match self.tab {
                        Tab::Monitor1 | Tab::Monitor2 | Tab::Headphones1 | Tab::Headphones2 => {
                            let mix = match self.tab {
                                Tab::Monitor1 => Mix::Monitor1,
                                Tab::Monitor2 => Mix::Monitor2,
                                Tab::Headphones1 => Mix::Headphones1,
                                Tab::Headphones2 => Mix::Headphones2,
                                _ => unreachable!(),
                            };
                            for command in self.mixers[mix.index()].ui(
                                ui,
                                self.connected && !self.syncing,
                                self.appearance.accent,
                                &mut self.routing,
                                &self.channels.each_ref().map(|strip| strip.draft_input),
                                meters.as_ref().map(|meters| &meters.inputs),
                            ) {
                                self.pending.push(command);
                            }
                        }
                        Tab::Log => self.log.ui(ui),
                        Tab::Todo => document_tab(ui, "Todo", TODO),
                        Tab::Changelog => document_tab(ui, "Changelog", CHANGELOG),
                        Tab::Settings => self.appearance.ui(ui),
                    }
                });
        });
        shortcuts::window(context, &mut self.shortcuts, self.appearance.accent);
        self.flush_pending(context);
    }
}

fn main() -> eframe::Result {
    let options = Options::parse();
    let native = eframe::NativeOptions {
        renderer: eframe::Renderer::Wgpu,
        viewport: egui::ViewportBuilder::default()
            .with_title("Discrete 8 Synergy Core")
            .with_app_id("d8control")
            .with_inner_size([1000.0, 760.0])
            .with_min_inner_size([460.0, 480.0]),
        ..Default::default()
    };
    eframe::run_native(
        "d8control",
        native,
        Box::new(move |context| Ok(Box::new(ControlApp::new(&context.egui_ctx, options)))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn preview(context: &egui::Context) -> ControlApp {
        let mut app = ControlApp::new(
            context,
            Options {
                dry_run: true,
                device: None,
                routing: None,
            },
        );
        assert!(app.busy && app.syncing, "startup must request connection");
        let mut queries = 0;
        loop {
            match app.events.recv_timeout(Duration::from_secs(2)).unwrap() {
                Event::Report(entry) => {
                    assert_eq!(entry.report[0], 0x74, "startup sends queries only");
                    queries += 1;
                    app.log.push(*entry);
                }
                Event::Connected { snapshot, .. } => {
                    app.apply_snapshot(*snapshot);
                    break;
                }
                _ => panic!("unexpected startup event"),
            }
        }
        assert_eq!(queries, 9);
        assert!(app.connected && !app.syncing);
        app
    }

    fn screen() -> egui::RawInput {
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1000.0, 760.0),
            )),
            ..Default::default()
        }
    }

    #[test]
    fn live_meter_rendering_is_shared_read_only_and_expires_without_a_disconnect() {
        use d8_engine::{MeterLevel, MeterSnapshot};
        fn green_segments(shape: &egui::epaint::Shape) -> usize {
            match shape {
                egui::epaint::Shape::Rect(rect) => {
                    usize::from(rect.fill == Color32::from_rgb(47, 191, 104))
                }
                egui::epaint::Shape::Vec(shapes) => shapes.iter().map(green_segments).sum(),
                _ => 0,
            }
        }
        let context = egui::Context::default();
        let mut app = preview(&context);
        let mut reading = MeterSnapshot::SILENT;
        reading.inputs[0] = MeterLevel::from_raw(6);
        reading.monitor1 = [MeterLevel::from_raw(16), MeterLevel::FLOOR];
        for tab in [
            Tab::Monitor1,
            Tab::Monitor2,
            Tab::Headphones1,
            Tab::Headphones2,
        ] {
            app.tab = tab;
            app.meter_feed.publish(reading, Instant::now());
            // First frame initializes tab/scroll geometry; second paints it.
            let _ = context.run(screen(), |context| app.ui(context));
            let painted = context.run(screen(), |context| app.ui(context));
            let active: usize = painted
                .shapes
                .iter()
                .map(|shape| green_segments(&shape.shape))
                .sum();
            assert!(active > 0, "measured input and stereo bus must be visible");
            assert!(app.pending.is_empty());
            assert!(app.in_flight.is_none());
        }
        app.meter_feed
            .publish(reading, Instant::now() - Duration::from_secs(1));
        let painted = context.run(screen(), |context| app.ui(context));
        assert_eq!(
            painted
                .shapes
                .iter()
                .map(|shape| green_segments(&shape.shape))
                .sum::<usize>(),
            0
        );
        assert!(
            app.connected,
            "a stale meter must not fabricate a disconnect"
        );
        assert!(app.pending.is_empty());
    }
    #[test]
    fn switching_between_all_mix_tabs_preserves_state_and_queues_no_settings() {
        let context = egui::Context::default();
        let mut app = preview(&context);
        for tab in [
            Tab::Monitor1,
            Tab::Monitor2,
            Tab::Headphones1,
            Tab::Headphones2,
            Tab::Monitor1,
        ] {
            app.tab = tab;
            let _ = context.run(screen(), |ctx| app.ui(ctx));
            assert!(app.tab == tab);
            assert!(app.pending.is_empty());
            assert!(app.in_flight.is_none());
        }
    }

    #[test]
    fn startup_reads_state_and_eight_preamps_fit_one_row_at_1000_pixels() {
        let context = egui::Context::default();
        let mut app = preview(&context);
        for _ in 0..2 {
            let _ = context.run(screen(), |ctx| {
                egui::TopBottomPanel::top("preamps").show(ctx, |ui| {
                    let rects = app.preamps(ui);
                    assert_eq!(rects.len(), 8);
                    for rect in &rects {
                        assert!(rect.width() >= 100.0);
                        assert!(
                            rect.right() <= 1000.0,
                            "preamp extends past window: {rect:?}"
                        );
                        assert!((rect.top() - rects[0].top()).abs() < 1.0);
                    }
                    for pair in rects.windows(2) {
                        assert!(pair[0].right() <= pair[1].left());
                    }
                });
            });
        }
        assert!(
            app.pending.is_empty(),
            "rendering must never queue defaults"
        );
    }

    #[test]
    fn hiding_debug_returns_from_debug_tabs_and_theme_changes_queue_no_commands() {
        let context = egui::Context::default();
        let mut app = preview(&context);
        for tab in [Tab::Log, Tab::Todo, Tab::Changelog] {
            app.tab = tab;
            app.debug = true;
            let _ = context.run(screen(), |ctx| app.ui(ctx));
            assert!(matches!(app.tab, Tab::Log | Tab::Todo | Tab::Changelog));
            app.debug = false;
            let _ = context.run(screen(), |ctx| app.ui(ctx));
            assert!(app.tab == Tab::Monitor1);
        }
        for theme in theme::Theme::ALL {
            app.appearance.selected = theme;
            app.appearance.apply(&context, true);
            app.tab = Tab::Settings;
            let _ = context.run(screen(), |ctx| app.ui(ctx));
            assert!(app.tab == Tab::Settings);
            assert!(app.pending.is_empty());
            assert!(app.in_flight.is_none());
            if theme != theme::Theme::Os {
                assert_eq!(
                    context.style().visuals.dark_mode,
                    theme != theme::Theme::Paper
                );
            }
        }
    }
    fn state(gain: i8, input: Option<InputType>, raw: u8) -> PreampState {
        PreampState {
            gain: Gain::new(i16::from(gain)).ok(),
            input,
            raw_gain: gain,
            raw_input: raw,
        }
    }
    #[test]
    fn phantom_draft_waits_for_readback_then_follows_physical_changes() {
        let now = Instant::now();
        let off = state(20, Some(InputType::Mic), 0);
        let on = state(20, Some(InputType::Mic), 0x10);
        let mut strip = ChannelStrip::default();
        strip.synchronize(on);
        assert!(strip.draft_phantom);
        strip.draft_phantom = false;
        strip.phantom_wait = Some(now + Duration::from_secs(1));
        strip.observe(on, false, false, true, now + Duration::from_secs(2));
        assert!(!strip.draft_phantom);
        strip.observe(on, false, false, false, now);
        assert!(!strip.draft_phantom);
        strip.observe(off, false, false, false, now);
        assert!(strip.phantom_wait.is_none());
        strip.observe(on, false, false, false, now);
        assert!(strip.draft_phantom);
        strip.draft_phantom = false;
        strip.phantom_wait = Some(now + Duration::from_secs(1));
        strip.observe(on, false, false, false, now + Duration::from_secs(2));
        assert!(strip.draft_phantom);
        assert_eq!(strip.draft_gain, 20);
        assert_eq!(strip.draft_input, Some(InputType::Mic));
    }

    #[test]
    fn older_preamp_reports_cannot_revert_queued_or_recent_user_edits() {
        let now = Instant::now();
        let mut strip = ChannelStrip::default();
        strip.synchronize(state(10, Some(InputType::Mic), 0));
        strip.draft_gain = 20;
        strip.gain_wait = Some(now + Duration::from_secs(1));
        strip.observe(
            state(10, Some(InputType::Mic), 0),
            true,
            false,
            false,
            now + Duration::from_secs(2),
        );
        assert_eq!(strip.draft_gain, 20);
        strip.observe(state(10, Some(InputType::Mic), 0), false, false, false, now);
        assert_eq!(strip.draft_gain, 20);
        strip.observe(state(20, Some(InputType::Mic), 0), false, false, false, now);
        assert_eq!(strip.draft_gain, 20);
        assert!(strip.gain_wait.is_none());
        strip.draft_input = Some(InputType::Line);
        strip.input_wait = Some(now + Duration::from_secs(1));
        strip.observe(state(20, Some(InputType::Mic), 0), false, false, false, now);
        assert_eq!(strip.draft_input, Some(InputType::Line));
        strip.observe(
            state(20, Some(InputType::Mic), 0),
            false,
            false,
            false,
            now + Duration::from_secs(2),
        );
        assert_eq!(strip.draft_input, Some(InputType::Mic));
    }
    #[test]
    fn unknown_readback_stays_unknown_and_cannot_become_a_default_gain() {
        let mut strip = ChannelStrip::default();
        assert!(!strip.gain_known);
        strip.synchronize(state(127, None, 0x20));
        assert!(!strip.gain_known);
        assert_eq!(strip.draft_input, None);
        assert_eq!(strip.observed.unwrap().raw_input, 32);
    }
}
