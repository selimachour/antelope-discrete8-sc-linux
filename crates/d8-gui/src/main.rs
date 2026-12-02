mod input_icons;
mod log;
mod mixer;
mod pending;
mod routing;
mod worker;

use clap::Parser;
use d8_engine::{
    Channel, Command, CommandKey, CommandKind, DeviceSnapshot, Gain, InputType, PreampState,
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

#[derive(Default, PartialEq)]
enum Tab {
    #[default]
    Preamps,
    Monitor1,
    Log,
}

struct ControlApp {
    requests: Sender<Request>,
    events: Receiver<Event>,
    channels: [ChannelStrip; 8],
    mixer: mixer::MixerPanel,
    routing: routing::SharedRouting,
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
    accent: Color32,
    next_theme_check: Instant,
    shortcuts: bool,
}

impl ControlApp {
    fn new(context: &eframe::CreationContext<'_>, options: Options) -> Self {
        let repaint = context.egui_ctx.clone();
        let (requests, events) = worker::start(move || repaint.request_repaint());
        let mut app = Self {
            requests,
            events,
            channels: std::array::from_fn(|_| ChannelStrip::default()),
            mixer: mixer::MixerPanel::default(),
            routing: routing::SharedRouting::new(options.routing),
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
            accent: Color32::from_rgb(255, 214, 10),
            next_theme_check: Instant::now(),
            shortcuts: false,
        };
        if app.preview {
            app.connect();
        }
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
        self.mixer.synchronize(snapshot.monitor1);
        self.routing.synchronize(snapshot.routing, self.preview);
        self.connected = true;
        self.syncing = false;
        self.busy = false;
    }

    fn poll_events(&mut self) {
        loop {
            match self.events.try_recv() {
                Ok(Event::Report(entry)) => self.log.push(*entry),
                Ok(Event::Preamps(values)) => {
                    if self.connected && !self.syncing {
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

    fn theme(&mut self, context: &egui::Context) {
        if Instant::now() < self.next_theme_check {
            return;
        }
        self.next_theme_check = Instant::now() + Duration::from_secs(2);
        self.accent = omarchy_accent().unwrap_or(Color32::from_rgb(255, 214, 10));
        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = Color32::from_rgb(19, 22, 26);
        visuals.selection.bg_fill = self.accent.gamma_multiply(0.25);
        visuals.selection.stroke.color = self.accent;
        for widget in [
            &mut visuals.widgets.noninteractive,
            &mut visuals.widgets.inactive,
            &mut visuals.widgets.hovered,
            &mut visuals.widgets.active,
            &mut visuals.widgets.open,
        ] {
            widget.corner_radius = egui::CornerRadius::ZERO;
        }
        context.set_visuals(visuals);
    }

    fn channel_strip(&mut self, ui: &mut egui::Ui, index: usize) {
        let mut commands = Vec::new();
        let channel = Channel::new(index as u8 + 1).expect("eight channel strips");
        let strip = &mut self.channels[index];
        egui::Frame::group(ui.style())
            .fill(Color32::from_rgb(28, 32, 37))
            .inner_margin(16)
            .show(ui, |ui| {
                ui.set_min_width(175.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("{:02}", index + 1))
                            .size(28.0)
                            .color(self.accent),
                    );
                    ui.label(RichText::new("PREAMP").small().strong());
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
                ui.add_space(12.0);
                ui.label(RichText::new("GAIN · dB").small().color(Color32::GRAY));
                let before = strip.draft_gain;
                let gain = ui.add_enabled(
                    self.connected && !self.syncing && strip.gain_known,
                    egui::Slider::new(&mut strip.draft_gain, Gain::MIN..=Gain::MAX).integer(),
                );
                if gain.changed() && before != strip.draft_gain {
                    match Gain::new(strip.draft_gain) {
                        Ok(gain) => {
                            strip.gain_wait = Some(Instant::now() + Duration::from_secs(1));
                            commands.push(Command::gain(channel, gain));
                        }
                        Err(error) => self.error = Some(error.to_string()),
                    }
                }
                ui.add_space(12.0);
                ui.separator();
                ui.add_space(8.0);
                ui.label(RichText::new("INPUT").small().color(Color32::GRAY));
                ui.horizontal(|ui| {
                    if let Some(state) = strip.observed
                        && state.input.is_none()
                    {
                        ui.label("?").on_hover_text(format!(
                            "Unknown input mode 0x{:02x}; choose an icon to set a known mode",
                            state.raw_input
                        ));
                    }
                    for kind in [InputType::Mic, InputType::Line, InputType::Instrument] {
                        let supported = kind != InputType::Instrument || index < 2;
                        let response = ui
                            .add_enabled_ui(self.connected && !self.syncing && supported, |ui| {
                                input_icons::button(
                                    ui,
                                    kind,
                                    strip.draft_input == Some(kind),
                                    self.accent,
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
        for command in commands {
            self.pending.push(command);
        }
    }
}

impl eframe::App for ControlApp {
    fn update(&mut self, context: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_events();
        self.theme(context);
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
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.heading(RichText::new("DISCRETE 8").strong().color(self.accent));
                ui.separator();
                let (indicator, response) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
                ui.painter().circle_filled(indicator.center(), 3.0, if self.connected { Color32::LIGHT_GREEN } else { Color32::GRAY });
                response.on_hover_text(format!("{}\nStartup reads preamps, Monitor 1 and routing. Preamps update continuously; Refresh rereads mixer/routing. Connecting writes no settings.", self.session));
                ui.add_enabled(!self.connected && !self.busy, egui::Checkbox::new(&mut self.preview, "Preview"))
                    .on_hover_text("No hardware access in preview mode");
                if self.connected {
                    if ui.add_enabled(!self.busy, egui::Button::new("Disconnect")).clicked() {
                        self.request(Request::Disconnect);
                    }
                } else if ui.add_enabled(!self.busy, egui::Button::new("Connect")).clicked() {
                    self.connect();
                }
                if self.connected && ui.add_enabled(!self.busy && self.pending.is_empty() && !self.syncing, egui::Button::new("Refresh")).on_hover_text("Read current state without writing settings").clicked() {
                    self.request(Request::Refresh);
                }
                if self.busy { ui.spinner(); }
                if ui.button("?").on_hover_text("Keyboard shortcuts").clicked() { self.shortcuts = !self.shortcuts; }
            });
            ui.add_space(6.0);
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
        egui::CentralPanel::default().show(context, |ui| {
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.tab, Tab::Preamps, "Preamps");
                ui.selectable_value(&mut self.tab, Tab::Monitor1, "Monitor 1");
                ui.selectable_value(&mut self.tab, Tab::Log, "Log");
            });
            ui.separator();
            ui.add_space(8.0);
            if self.tab == Tab::Monitor1 {
                for command in self.mixer.ui(
                    ui,
                    self.connected && !self.syncing,
                    self.accent,
                    &mut self.routing,
                ) {
                    self.pending.push(command);
                }
                return;
            }
            if self.tab == Tab::Log {
                self.log.ui(ui);
                return;
            }
            egui::ScrollArea::vertical().show(ui, |ui| {
                let count = ((ui.available_width() / 225.0) as usize).clamp(1, 4);
                for start in (0..8).step_by(count) {
                    ui.columns(count, |columns| {
                        for (offset, column) in columns.iter_mut().enumerate() {
                            if start + offset < 8 {
                                self.channel_strip(column, start + offset);
                            }
                        }
                    });
                    ui.add_space(12.0);
                }
            });
        });
        egui::Window::new("Keyboard shortcuts")
            .open(&mut self.shortcuts)
            .show(context, |ui| {
                ui.label("Q — close the app");
                ui.label("? or F1 — show or hide this help");
                ui.label("Tab / Shift+Tab — move between controls");
                ui.label("Arrow keys — adjust a focused gain, volume or pan slider");
                ui.label("Enter / Space — activate a focused button");
            });
        self.flush_pending(context);
    }
}

/// Re-read the resolved theme path so symlink replacements are picked up too.
fn omarchy_accent() -> Option<Color32> {
    let path = PathBuf::from(std::env::var_os("HOME")?)
        .join(".local/state/omarchy/current/theme/colors.toml");
    let text = std::fs::read_to_string(path).ok()?;
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if key.trim() == "accent" {
            let value = value.trim().trim_matches(['"', '\'']).strip_prefix('#')?;
            if value.len() != 6 {
                return None;
            }
            let rgb = u32::from_str_radix(value, 16).ok()?;
            return Some(Color32::from_rgb(
                (rgb >> 16) as u8,
                (rgb >> 8) as u8,
                rgb as u8,
            ));
        }
    }
    None
}

fn main() -> eframe::Result {
    let options = Options::parse();
    let native = eframe::NativeOptions {
        renderer: eframe::Renderer::Wgpu,
        viewport: egui::ViewportBuilder::default()
            .with_title("Discrete 8 Control")
            .with_app_id("d8control")
            .with_inner_size([1060.0, 820.0])
            .with_min_inner_size([460.0, 480.0]),
        ..Default::default()
    };
    eframe::run_native(
        "d8control",
        native,
        Box::new(move |context| Ok(Box::new(ControlApp::new(context, options)))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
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
