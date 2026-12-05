#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]

mod adat;
mod auraverb;
mod channel_controls;
mod components;
mod gain_dial;
mod input_icons;
mod layout;
mod matrix;
mod meter;
mod meters_panel;
mod mixer;
mod navigator;
mod observer;
mod outputs;
mod pan_dial;
#[cfg(unix)]
mod peer_sync;
#[cfg(windows)]
#[path = "peer_sync_windows.rs"]
mod peer_sync;
mod pending;
mod preferences;
mod room;
mod rotary;
mod routing;
mod settings;
mod shortcuts;
mod source_icons;
mod tab_icons;
mod theme;
mod variables_panel;
mod volume_fader;
mod window_drag;
mod worker;

use clap::Parser;
use d8_engine::{
    Channel, Command, CommandKey, CommandKind, DeviceSnapshot, Gain, InputType, Mix, PreampPair,
    PreampState, SampleRate,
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
    /// Read cyclic data only; send no USB queries or settings (default on Windows).
    #[arg(long, default_value_t = cfg!(windows))]
    observe: bool,
    /// Use this Discrete 8 HID path when connecting.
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
    draft_phase: bool,
    phase_wait: Option<Instant>,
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
    fn observe_phase(&mut self, state: PreampState, protected: bool, now: Instant) {
        if !protected
            && (state.phase_inverted() == self.draft_phase
                || self.phase_wait.is_none_or(|d| now >= d))
        {
            self.draft_phase = state.phase_inverted();
            self.phase_wait = None;
        }
    }
    fn synchronize(&mut self, state: PreampState) {
        self.phase_wait = None;
        self.observe_phase(state, false, Instant::now());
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
    Matrix,
    Adat,
    AuraVerb,
    Meters,
    Variables,
    Todo,
    Changelog,
    Settings,
}

struct ControlApp {
    requests: Sender<Request>,
    events: Receiver<Event>,
    meter_feed: meter::MeterFeed,
    channels: [ChannelStrip; 8],
    links: [Option<bool>; 4],
    sample_rate: Option<SampleRate>,
    rate_wait: Option<Instant>,
    mixers: [mixer::MixerPanel; 4],
    routing: routing::SharedRouting,
    adat: adat::AdatPanel,
    auraverb: auraverb::AuraPanel,
    outputs: outputs::OutputPanel,
    matrix: matrix::MatrixPanel,
    meters_panel: meters_panel::MetersPanel,
    variables_panel: variables_panel::VariablesPanel,
    tab: Tab,
    preview: bool,
    observe: bool,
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
    settings: settings::SettingsPanel,
    debug: bool,
    shortcuts: bool,
}

impl ControlApp {
    fn new(context: &egui::Context, options: Options) -> Self {
        let repaint = context.clone();
        let observe = options.observe && !options.dry_run;
        let (requests, events, meter_feed) = if observe {
            observer::start(move || repaint.request_repaint())
        } else {
            worker::start(move || repaint.request_repaint())
        };
        let mut app = Self {
            requests,
            events,
            meter_feed,
            channels: std::array::from_fn(|_| ChannelStrip::default()),
            links: [None; 4],
            sample_rate: None,
            rate_wait: None,
            mixers: std::array::from_fn(|index| {
                mixer::MixerPanel::new(Mix::from_id(index as u8).expect("four mixes"))
            }),
            routing: routing::SharedRouting::new(options.routing),
            adat: adat::AdatPanel::default(),
            auraverb: auraverb::AuraPanel::default(),
            outputs: outputs::OutputPanel::default(),
            matrix: matrix::MatrixPanel::default(),
            meters_panel: meters_panel::MetersPanel::default(),
            variables_panel: variables_panel::VariablesPanel::default(),
            tab: if observe {
                Tab::Variables
            } else {
                Tab::default()
            },
            preview: options.dry_run,
            observe,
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
            settings: settings::SettingsPanel::default(),
            debug: false,
            shortcuts: false,
        };
        app.connect();
        app
    }

    fn request(&mut self, request: Request) {
        match &request {
            Request::Connect { .. } => {
                self.links = if self.preview {
                    [Some(false); 4]
                } else {
                    [None; 4]
                };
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
        if self.observe {
            self.pending.clear();
            return;
        }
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
        self.auraverb.synchronize(snapshot.aura_sends);
        self.auraverb
            .synchronize_effect(snapshot.aura_config, snapshot.aura_returns);
        self.sample_rate = snapshot.sample_rate;
        self.rate_wait = None;
        self.pending.clear();
        self.in_flight = None;
        for (strip, state) in self.channels.iter_mut().zip(snapshot.preamps) {
            strip.synchronize(state);
        }
        for mix in Mix::ALL {
            self.mixers[mix.index()].synchronize(snapshot.mixes[mix.index()]);
        }
        self.settings.synchronize(snapshot.settings);
        self.outputs.synchronize(snapshot.outputs);
        self.outputs
            .synchronize_reamp(snapshot.settings.monitor2_mode(), snapshot.reamp_routing);
        self.meter_feed.set_routing(snapshot.routing);
        self.routing.synchronize(snapshot.routing, self.preview);
        self.adat.synchronize(snapshot.adat_routing);
        self.connected = true;
        self.syncing = false;
        self.busy = false;
    }

    fn poll_events(&mut self) {
        loop {
            match self.events.try_recv() {
                Ok(Event::SyncWarning(warning)) => {
                    for panel in &mut self.mixers {
                        panel.readback_paused();
                    }
                    self.error = Some(warning);
                }
                Ok(Event::Mixer {
                    mix,
                    states,
                    requested,
                }) => {
                    if self.connected && !self.syncing {
                        self.mixers[mix.index()].observe(
                            states,
                            &self.pending,
                            self.in_flight,
                            requested,
                            Instant::now(),
                        );
                    }
                }
                Ok(Event::Status {
                    settings,
                    sample_rate,
                    preamps: values,
                    outputs,
                }) => {
                    if self.connected && !self.syncing {
                        let now = Instant::now();
                        self.settings
                            .observe(settings, &self.pending, self.in_flight);
                        if !self.pending.contains(CommandKey::SampleRate)
                            && self.in_flight != Some(CommandKey::SampleRate)
                            && (sample_rate == self.sample_rate
                                || self.rate_wait.is_none_or(|d| now >= d))
                        {
                            self.sample_rate = sample_rate;
                            self.rate_wait = None;
                        }
                        self.outputs.observe_mode(
                            settings.monitor2_mode(),
                            &self.pending,
                            self.in_flight,
                        );
                        self.outputs.observe(outputs, &self.pending, self.in_flight);
                        for (index, (strip, state)) in
                            self.channels.iter_mut().zip(values).enumerate()
                        {
                            let channel = Channel::new(index as u8 + 1).expect("eight channels");
                            let gain = CommandKey::Gain(channel);
                            let input = CommandKey::Input(channel);
                            let phantom = CommandKey::Phantom(channel);
                            let phase = CommandKey::Phase(channel);
                            strip.observe_phase(
                                state,
                                self.pending.contains(phase) || self.in_flight == Some(phase),
                                Instant::now(),
                            );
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
                Ok(Event::Observing { label }) => {
                    self.session = label;
                    self.connected = true;
                    self.syncing = false;
                    self.busy = false;
                    self.pending.clear();
                    self.in_flight = None;
                }
                Ok(Event::Connected { label, snapshot }) => {
                    self.session = label;
                    self.apply_snapshot(*snapshot);
                }
                Ok(Event::Refreshed(snapshot)) => self.apply_snapshot(*snapshot),
                Ok(Event::Sent(command)) => {
                    if let CommandKind::Mixer { mix, .. } = command.kind() {
                        self.mixers[mix.index()].protect(command, Instant::now());
                    }
                    self.busy = false;
                    self.in_flight = None;
                    self.next_write = Instant::now() + Duration::from_millis(20);
                    if let CommandKind::Routing { table } = command.kind()
                        && table.bank() != 6
                        && table.bank() != 4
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

    fn channel_strip(
        &mut self,
        ui: &mut egui::Ui,
        index: usize,
        meters: Option<&d8_engine::MeterSnapshot>,
    ) -> egui::Rect {
        let mut commands = Vec::new();
        let channel = Channel::new(index as u8 + 1).expect("eight channel strips");
        let strip = &mut self.channels[index];
        let left = index.is_multiple_of(2);
        let card = egui::Frame::group(ui.style())
            .corner_radius(egui::CornerRadius {
                nw: if left { 4 } else { 0 },
                sw: if left { 4 } else { 0 },
                ne: if left { 0 } else { 4 },
                se: if left { 0 } else { 4 },
            })
            .fill(ui.visuals().faint_bg_color)
            .inner_margin(5)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing = egui::vec2(3.0, 4.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("{:02}", index + 1))
                            .size(18.0)
                            .color(self.appearance.accent),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let response = ui
                            .add_enabled(
                                self.connected
                                    && !self.syncing
                                    && strip.observed.is_some()
                                    && !self.observe,
                                if strip.draft_phantom {
                                    egui::Button::new(
                                        RichText::new("48V")
                                            .strong()
                                            .color(Color32::from_rgb(128, 24, 33)),
                                    )
                                    .fill(if ui.visuals().dark_mode {
                                        Color32::from_rgb(187, 183, 180)
                                    } else {
                                        Color32::from_rgb(224, 220, 216)
                                    })
                                    .stroke(egui::Stroke::new(
                                        1.0_f32,
                                        Color32::from_rgb(152, 65, 72),
                                    ))
                                } else {
                                    egui::Button::new(
                                        RichText::new("48V").color(ui.visuals().weak_text_color()),
                                    )
                                },
                            )
                            .on_hover_text("48V phantom power");
                        if response.clicked() {
                            strip.draft_phantom = !strip.draft_phantom;
                            strip.phantom_wait = Some(Instant::now() + Duration::from_secs(1));
                            commands.push(Command::phantom(channel, strip.draft_phantom));
                        }
                        if ui
                            .add_enabled(
                                self.connected
                                    && !self.syncing
                                    && strip.observed.is_some()
                                    && !self.observe,
                                egui::Button::new(RichText::new("Ø").size(16.0).strong().color(
                                    if strip.draft_phase {
                                        Color32::WHITE
                                    } else {
                                        ui.visuals().weak_text_color()
                                    },
                                ))
                                .selected(strip.draft_phase)
                                .fill(if strip.draft_phase {
                                    Color32::from_rgb(113, 64, 185)
                                } else {
                                    ui.visuals()
                                        .faint_bg_color
                                        .lerp_to_gamma(Color32::from_rgb(144, 100, 211), 0.04)
                                })
                                .stroke(egui::Stroke::new(
                                    if strip.draft_phase { 1.5_f32 } else { 1.0_f32 },
                                    if strip.draft_phase {
                                        Color32::from_rgb(160, 118, 221)
                                    } else {
                                        ui.visuals().weak_text_color().gamma_multiply(0.45)
                                    },
                                )),
                            )
                            .on_hover_text("Invert polarity · 180°")
                            .clicked()
                        {
                            strip.draft_phase = !strip.draft_phase;
                            strip.phase_wait = Some(Instant::now() + Duration::from_secs(1));
                            commands.push(Command::phase(channel, strip.draft_phase));
                        }
                    });
                });
                ui.add_space(4.0);
                let before = strip.draft_gain;
                let gain = ui
                    .horizontal(|ui| {
                        ui.add_space(((ui.available_width() - 95.0) * 0.5).max(0.0));
                        let dial = ui.add_enabled(
                            self.connected && !self.syncing && strip.gain_known && !self.observe,
                            gain_dial::GainDial {
                                value: &mut strip.draft_gain,
                                known: strip.gain_known,
                                accent: self.appearance.accent,
                            },
                        );
                        ui.add(meter::LevelMeter {
                            height: 86.0,
                            width: 6.0,
                            level: meters.map(|snapshot| snapshot.preamps[index]),
                            clip_target: Some(meter::PREAMP_CLIP_START + index),
                            label: &format!("Preamp {}", index + 1),
                        });
                        dial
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
                    ui.spacing_mut().item_spacing.x = 1.0;
                    let count = if index < 2 { 3.0 } else { 2.0 };
                    ui.add_space(
                        ((ui.available_width() - (count * 30.0 + count - 1.0)) * 0.5).max(0.0),
                    );
                    for kind in [InputType::Mic, InputType::Line, InputType::Instrument] {
                        if kind == InputType::Instrument && index >= 2 {
                            continue;
                        }
                        let response = ui
                            .add_enabled_ui(
                                self.connected && !self.syncing && !self.observe,
                                |ui| {
                                    input_icons::button(
                                        ui,
                                        kind,
                                        strip.draft_input == Some(kind),
                                        self.appearance.accent,
                                    )
                                },
                            )
                            .inner;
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
            self.queue_preamp(command);
        }
        card.response.rect
    }

    fn queue_preamp(&mut self, command: Command) {
        if let CommandKind::Preamp { channel, setting } = command.kind() {
            let index = usize::from(channel.number() - 1);
            if self.links[index / 2] == Some(true) {
                let buddy = index ^ 1;
                let other = Channel::new(buddy as u8 + 1).expect("pair");
                match setting {
                    d8_engine::Setting::Gain(gain) => {
                        self.channels[buddy].draft_gain = i16::from(gain.db());
                        self.channels[buddy].gain_wait =
                            Some(Instant::now() + Duration::from_secs(1));
                        self.pending.push(Command::gain(other, gain));
                    }
                    d8_engine::Setting::Input(input) => {
                        if let Ok(cmd) = Command::input(other, input) {
                            self.channels[buddy].draft_input = Some(input);
                            self.channels[buddy].input_wait =
                                Some(Instant::now() + Duration::from_secs(1));
                            self.pending.push(cmd);
                        }
                    }
                    _ => {}
                }
            }
        }
        self.pending.push(command);
    }
    fn set_link(&mut self, pair: PreampPair, enabled: bool) {
        let states = std::array::from_fn(|i| {
            let mut state = self.channels[i].observed.unwrap_or(PreampState {
                gain: None,
                input: None,
                raw_gain: 0,
                raw_input: 0,
            });
            state.gain = if self.channels[i].gain_known {
                Gain::new(self.channels[i].draft_gain).ok()
            } else {
                None
            };
            state.input = self.channels[i].draft_input;
            state
        });
        match d8_engine::link_plan(pair, enabled, &states) {
            Ok(commands) => {
                self.links[pair.index()] = Some(enabled);
                for command in commands {
                    if let CommandKind::Preamp { channel, setting } = command.kind() {
                        let strip = &mut self.channels[usize::from(channel.number() - 1)];
                        match setting {
                            d8_engine::Setting::Gain(gain) => {
                                strip.draft_gain = i16::from(gain.db());
                                strip.gain_wait = Some(Instant::now() + Duration::from_secs(1));
                            }
                            d8_engine::Setting::Input(input) => {
                                strip.draft_input = Some(input);
                                strip.input_wait = Some(Instant::now() + Duration::from_secs(1));
                            }
                            _ => {}
                        }
                    }
                    self.pending.push(command);
                }
            }
            Err(error) => self.error = Some(error.to_string()),
        }
    }

    fn preamps(&mut self, ui: &mut egui::Ui) -> Vec<egui::Rect> {
        let meters = if self.connected && !self.syncing {
            self.meter_feed
                .reading(Instant::now())
                .map(|(snapshot, _)| snapshot)
        } else {
            None
        };
        let mut rects = Vec::new();
        ui.label(
            RichText::new("PREAMPS")
                .small()
                .strong()
                .color(self.appearance.accent),
        );
        egui::ScrollArea::horizontal().scroll_source(crate::window_drag::scroll_source())
            .id_salt("preamp-strip")
            .show(ui, |ui| {
                let width = ui.available_width().max(976.0);
                ui.set_width(width);
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.columns(4, |columns| {
                    for (pair_index, column) in columns.iter_mut().enumerate() {
                        let w=column.available_width()/2.0;
                        column.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x=0.0;
                            let left=ui.allocate_ui_with_layout(egui::vec2(w,0.0),egui::Layout::top_down(egui::Align::Min),|ui|self.channel_strip(ui,pair_index*2,meters.as_ref())).inner;
                            let right=ui.allocate_ui_with_layout(egui::vec2(w,0.0),egui::Layout::top_down(egui::Align::Min),|ui|self.channel_strip(ui,pair_index*2+1,meters.as_ref())).inner;
                            rects.extend([left,right]);
                            // Overlay the badge on the seam; it consumes no column space.
                            let badge=egui::Rect::from_center_size(egui::pos2((left.right()+right.left())*0.5,left.center().y),egui::vec2(26.0,26.0));
                            ui.painter().rect_filled(badge.translate(egui::vec2(0.0,2.0)),6,Color32::from_black_alpha(85));
                            let linked=self.links[pair_index]==Some(true);
                            let pair=PreampPair::ALL[pair_index];
                            let response=ui.add_enabled_ui(self.connected && !self.syncing && !self.observe,|ui|ui.put(badge,
                                egui::Button::new(RichText::new("∞").size(22.0).strong().color(if linked {self.appearance.accent} else {ui.visuals().text_color()}))
                                    .selected(linked).corner_radius(6).fill(ui.visuals().extreme_bg_color)
                                    .stroke(egui::Stroke::new(if linked {1.5_f32} else {1.0_f32},if linked {self.appearance.accent} else {ui.visuals().weak_text_color()}))
                            )).inner.on_hover_text("Link gain and input for this pair. Initial device link status is unavailable; click to toggle, right-click to explicitly unlink.");
                            if response.clicked() {self.set_link(pair,!linked);}
                            response.context_menu(|ui| {if ui.button("Unlink pair").clicked() {self.set_link(pair,false);ui.close();}});
                        });
                    }
                });
            });
        rects
    }

    fn tabs(&mut self, ui: &mut egui::Ui) {
        if !self.debug && matches!(self.tab, Tab::Todo | Tab::Changelog) {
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
            if !self.observe {
                for (tab, mix) in [
                    (Tab::Monitor1, Mix::Monitor1),
                    (Tab::Monitor2, Mix::Monitor2),
                    (Tab::Headphones1, Mix::Headphones1),
                    (Tab::Headphones2, Mix::Headphones2),
                ] {
                    tab_button(ui, &mut self.tab, tab, mix.name(), self.appearance.accent);
                }
                for (tab, label) in [
                    (Tab::Matrix, "Matrix"),
                    (Tab::Adat, "ADAT"),
                    (Tab::AuraVerb, "AuraVerb"),
                ] {
                    tab_button(ui, &mut self.tab, tab, label, self.appearance.accent);
                }
            }
            tab_button(
                ui,
                &mut self.tab,
                Tab::Meters,
                "Meters",
                self.appearance.accent,
            );
            for command in self
                .settings
                .talkback_ui(ui, self.connected && !self.syncing && !self.observe)
            {
                self.pending.push(command);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                tab_button(
                    ui,
                    &mut self.tab,
                    Tab::Settings,
                    "Settings",
                    self.appearance.accent,
                );
                tab_button(
                    ui,
                    &mut self.tab,
                    Tab::Variables,
                    "Variables",
                    self.appearance.accent,
                );
                if self.debug && !self.observe {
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

// Wait for worker disconnect before process exit, so its app-originated TB
// release has a chance to reach the device rather than losing the worker thread.
impl Drop for ControlApp {
    fn drop(&mut self) {
        if self.requests.send(Request::Disconnect).is_ok() {
            let deadline = Instant::now() + Duration::from_secs(6);
            while let Ok(event) = self
                .events
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            {
                if matches!(event, Event::Disconnected | Event::Failed(_)) {
                    break;
                }
            }
        }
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
    let icon = tab_icons::for_tab(tab);
    let icon_width = if icon.is_some() { 22.0 } else { 0.0 };
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2((text.size().x + icon_width + 28.0).max(60.0), 32.0),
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
    let content_left = rect.center().x - (text.size().x + icon_width) / 2.0;
    if let Some(icon) = icon {
        tab_icons::paint(
            ui.painter(),
            icon,
            egui::pos2(content_left + 8.0, rect.center().y),
            if active {
                accent
            } else {
                ui.visuals().text_color()
            },
        );
    }
    ui.painter().galley(
        egui::pos2(
            content_left + icon_width,
            rect.center().y - text.size().y / 2.0,
        ),
        text,
        ui.visuals().text_color(),
    );
    if response.clicked() {
        *current = tab;
    }
}

fn sample_rate_control(
    ui: &mut egui::Ui,
    connected: bool,
    sample_rate: &mut Option<SampleRate>,
    rate_wait: &mut Option<Instant>,
    pending: &mut PendingCommands,
) {
    ui.horizontal(|ui| {
        ui.label("Sample rate");
        ui.add_enabled_ui(connected, |ui| {
            egui::ComboBox::from_id_salt("sample-rate")
                .selected_text(sample_rate.map_or("Unknown".into(), |r| format!("{} Hz", r.hz())))
                .show_ui(ui, |ui| {
                    for rate in SampleRate::ALL {
                        if ui
                            .selectable_label(
                                *sample_rate == Some(rate),
                                format!("{} Hz", rate.hz()),
                            )
                            .clicked()
                        {
                            *sample_rate = Some(rate);
                            *rate_wait = Some(Instant::now() + Duration::from_secs(1));
                            pending.push(Command::sample_rate(rate));
                        }
                    }
                });
        });
    });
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
        .scroll_source(crate::window_drag::scroll_source())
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
    fn clipping_control(&mut self, ui: &mut egui::Ui) {
        let clips = self.meter_feed.clips();
        let count = clips.into_iter().fold(0_u64, u64::saturating_add);
        if count > 0 && ui.add(egui::Button::new(RichText::new(format!("Clipping {count}")).color(Color32::WHITE)).fill(Color32::from_rgb(180, 30, 38)))
                .on_hover_text("Received clip readings across physical preamps (raw 0), inputs and mapped output meters (0 dBFS), counted before display throttling. Click to reset every clip latch and count.").clicked() { self.meter_feed.reset_clips(None); }
    }
    fn connection_controls(&mut self, ui: &mut egui::Ui) {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("?").on_hover_text("Keyboard shortcuts").clicked() {
                self.shortcuts = !self.shortcuts;
            }
            ui.checkbox(&mut self.debug, "Debug")
                .on_hover_text("Show Todo and Changelog tabs");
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
                !self.connected && !self.busy && !self.observe,
                egui::Checkbox::new(&mut self.preview, "Preview"),
            )
            .on_hover_text("No hardware access in preview mode");
            if self.observe {
                ui.weak("Observe")
                    .on_hover_text("No USB queries or settings are sent");
            }
            if self.busy {
                ui.spinner();
            }
        });
    }

    fn ui(&mut self, context: &egui::Context) {
        window_drag::background(context);
        routing::suppress_source_scroll_tail(context);
        let selected_mix = match self.tab {
            Tab::Monitor1 => Some(Mix::Monitor1),
            Tab::Monitor2 => Some(Mix::Monitor2),
            Tab::Headphones1 => Some(Mix::Headphones1),
            Tab::Headphones2 => Some(Mix::Headphones2),
            _ => None,
        };
        for mix in Mix::ALL {
            if self.tab != Tab::Matrix && selected_mix != Some(mix) {
                self.mixers[mix.index()].end_interaction();
            }
        }
        self.poll_events();
        self.meter_feed.install(context);
        self.settings.install_display_preferences(context);
        source_icons::install_oscillator_state(
            context,
            if self.connected && !self.syncing {
                self.settings.oscillator_raw()
            } else {
                None
            },
        );
        let reading = if self.connected && !self.syncing {
            self.meter_feed.reading(Instant::now())
        } else {
            None
        };
        if let Some((_, remaining)) = reading {
            context.request_repaint_after(remaining);
        }
        let meters = reading.map(|(snapshot, _)| snapshot);
        if self.connected && !self.syncing && self.mixers.iter().any(mixer::MixerPanel::waiting) {
            context.request_repaint_after(Duration::from_millis(100));
        }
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
            let wide = ui.available_width()
                >= if self.meter_feed.clips().iter().any(|n| *n > 0) {
                    880.0
                } else {
                    740.0
                };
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
                self.clipping_control(ui);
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
                    .scroll_source(crate::window_drag::scroll_source())
                    .id_salt("main-tabs-scroll")
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width().max(if self.debug {
                            1380.0
                        } else {
                            if self.observe { 500.0 } else { 1180.0 }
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
                    self.connected && !self.syncing && !self.observe,
                    &self.channels.each_ref().map(|s| s.draft_input),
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
                            for command in self.mixers[mix.index()].ui_with_aura(
                                ui,
                                self.connected && !self.syncing && !self.observe,
                                self.appearance.accent,
                                &mut self.routing,
                                &self.channels.each_ref().map(|strip| strip.draft_input),
                                meters.as_ref().map(|meters| &meters.inputs),
                                Some(&mut self.auraverb),
                            ) {
                                self.pending.push(command);
                            }
                        }
                        Tab::Matrix => {
                            for command in self.matrix.ui(
                                ui,
                                matrix::MatrixView {
                                    connected: self.connected && !self.syncing && !self.observe,
                                    accent: self.appearance.accent,
                                    mixers: &mut self.mixers,
                                    aura: Some(&mut self.auraverb),
                                    routing: &mut self.routing,
                                    preamp_inputs: &self
                                        .channels
                                        .each_ref()
                                        .map(|strip| strip.draft_input),
                                    meters: meters.as_ref(),
                                },
                            ) {
                                self.pending.push(command);
                            }
                        }
                        Tab::Adat => {
                            let inputs = self.channels.each_ref().map(|strip| strip.draft_input);
                            for command in self.adat.ui(
                                ui,
                                self.connected && !self.syncing && !self.observe,
                                &inputs,
                            ) {
                                self.pending.push(command);
                            }
                        }
                        Tab::AuraVerb => {
                            let inputs = self.channels.each_ref().map(|strip| strip.draft_input);
                            for command in self.auraverb.ui(
                                ui,
                                self.connected && !self.syncing && !self.observe,
                                self.appearance.accent,
                                &mut self.routing,
                                &inputs,
                                meters.as_ref().map(|m| &m.inputs),
                            ) {
                                self.pending.push(command);
                            }
                        }
                        Tab::Meters => self.meters_panel.ui(
                            ui,
                            meters.as_ref(),
                            &self.meter_feed,
                            self.connected && !self.syncing,
                            meters_panel::MeterRouting {
                                adat: if self.observe {
                                    None
                                } else {
                                    self.adat.table()
                                },
                                inputs: if self.observe {
                                    None
                                } else {
                                    self.routing.preview_layout()
                                },
                            },
                        ),
                        Tab::Variables => self.variables_panel.ui(
                            ui,
                            &self.meter_feed,
                            self.connected && !self.syncing,
                        ),
                        Tab::Todo => document_tab(ui, "Todo", TODO),
                        Tab::Changelog => document_tab(ui, "Changelog", CHANGELOG),
                        Tab::Settings => {
                            let connected = self.connected && !self.syncing && !self.observe;
                            let mut sample_commands = PendingCommands::default();
                            let commands =
                                self.settings.ui(ui, connected, &mut self.appearance, |ui| {
                                    sample_rate_control(
                                        ui,
                                        connected,
                                        &mut self.sample_rate,
                                        &mut self.rate_wait,
                                        &mut sample_commands,
                                    )
                                });
                            for command in commands {
                                self.pending.push(command);
                            }
                            while let Some(command) = sample_commands.pop() {
                                self.pending.push(command);
                            }
                        }
                    }
                });
        });
        if self.connected
            && !self.syncing
            && !self.observe
            && let Some(layout) = self.routing.preview_layout()
        {
            self.meter_feed.set_routing(layout);
        }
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
                observe: false,
                device: None,
                routing: None,
            },
        );
        assert!(app.busy && app.syncing, "startup must request connection");
        let Event::Connected { snapshot, .. } =
            app.events.recv_timeout(Duration::from_secs(2)).unwrap()
        else {
            panic!("unexpected startup event");
        };
        app.apply_snapshot(*snapshot);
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
    fn meters_tab_has_one_tab_button_and_rendering_never_queues_settings() {
        let ctx = egui::Context::default();
        let mut app = preview(&ctx);
        app.tab = Tab::Meters;
        let _ = ctx.run(screen(), |ctx| app.ui(ctx));
        let output = ctx.run(screen(), |ctx| app.ui(ctx));
        assert_eq!(output.shapes.iter().filter(|s|matches!(&s.shape,egui::epaint::Shape::Text(t) if t.galley.job.text=="Meters")).count(),1);
        let text_rect = |label: &str| {
            output
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::epaint::Shape::Text(t) if t.galley.job.text == label => {
                        Some(t.visual_bounding_rect())
                    }
                    _ => None,
                })
                .unwrap()
        };
        assert!(text_rect("TB").left() > text_rect("Meters").right());
        assert!(text_rect("Internal mic").left() > text_rect("TB").right());
        assert!(text_rect("Variables").left() > text_rect("Internal mic").right() + 24.0);
        assert!(app.pending.is_empty());
        assert!(app.in_flight.is_none());
    }

    #[test]
    fn oscillator_source_edits_clear_counts_in_every_view_without_setting_writes() {
        let ctx = egui::Context::default();
        let mut app = preview(&ctx);
        let mut layout = app.routing.preview_layout().unwrap();
        layout
            .set(
                d8_engine::MixerSlot::new(1).unwrap(),
                "preamp:1".parse().unwrap(),
            )
            .unwrap();
        app.routing.synchronize(layout, true);
        app.meter_feed.set_routing(layout);
        let mut signal = d8_engine::MeterSnapshot::SILENT;
        signal.inputs[0] = d8_engine::MeterLevel::from_raw(0);
        signal.inputs[31] = d8_engine::MeterLevel::from_raw(0);
        app.meter_feed.publish(signal, Instant::now());
        assert_eq!(app.meter_feed.clips()[0], 1);
        layout
            .set(
                d8_engine::MixerSlot::new(1).unwrap(),
                "oscillator:1".parse().unwrap(),
            )
            .unwrap();
        app.routing.synchronize(layout, true);
        app.tab = Tab::Settings;
        let _ = ctx.run(screen(), |ctx| app.ui(ctx));
        assert_eq!(app.meter_feed.clips()[0], 0);
        assert_eq!(app.meter_feed.clips()[31], 1);
        app.meter_feed.publish(signal, Instant::now());
        assert_eq!(app.meter_feed.clips()[0], 0);
        assert_eq!(app.meter_feed.clips()[31], 2);
        assert!(app.pending.is_empty());
    }
    #[test]
    fn physical_preamp_meters_render_without_mixer_assignments_and_expire() {
        let ctx = egui::Context::default();
        let mut app = preview(&ctx);
        app.tab = Tab::Settings;
        let mut reading = d8_engine::MeterSnapshot::SILENT;
        reading.preamps[0] = d8_engine::MeterLevel::from_raw(6);
        reading.preamps[7] = d8_engine::MeterLevel::from_raw(0);
        app.meter_feed.publish(reading, Instant::now());
        let _ = ctx.run(screen(), |ctx| app.ui(ctx));
        let output = ctx.run(screen(), |ctx| app.ui(ctx));
        let dials: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::epaint::Shape::Circle(c)
                    if (c.radius - crate::components::ComponentSize::Large.rotary() * 0.35)
                        .abs()
                        < 0.01
                        && c.center.y < 220.0 =>
                {
                    Some(c.center)
                }
                _ => None,
            })
            .collect();
        let meter_tops: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::epaint::Shape::Rect(r)
                    if r.rect.width() == 6.0 && r.rect.height() == 5.0 && r.rect.top() < 220.0 =>
                {
                    Some(r.rect)
                }
                _ => None,
            })
            .collect();
        assert_eq!(dials.len(), 8);
        assert_eq!(meter_tops.len(), 8);
        for (dial, meter) in dials.iter().zip(meter_tops) {
            assert!(
                meter.left() > dial.x + 30.0,
                "meter must sit right of its gain dial"
            );
            assert!((meter.top() - (dial.y - 43.0)).abs() < 1.0);
        }
        assert!(output.shapes.iter().any(|shape|matches!(&shape.shape,egui::epaint::Shape::Rect(r) if r.fill==Color32::from_rgb(47,191,104) && r.rect.top()<220.0)));
        assert!(output.shapes.iter().any(|shape|matches!(&shape.shape,egui::epaint::Shape::Rect(r) if r.fill==Color32::from_rgb(255,35,45) && r.rect.top()<220.0)));
        assert_eq!(app.meter_feed.clips()[meter::PREAMP_CLIP_START + 7], 1);
        app.meter_feed.publish(
            d8_engine::MeterSnapshot::SILENT,
            Instant::now() - Duration::from_secs(1),
        );
        let output = ctx.run(screen(), |ctx| app.ui(ctx));
        assert!(!output.shapes.iter().any(|shape|matches!(&shape.shape,egui::epaint::Shape::Rect(r) if r.fill==Color32::from_rgb(47,191,104))));
        assert_eq!(app.meter_feed.clips()[meter::PREAMP_CLIP_START + 7], 1);
        assert!(app.pending.is_empty());
    }
    #[test]
    fn header_clipping_button_counts_hidden_inputs_and_resets_every_latch_without_writes() {
        let context = egui::Context::default();
        let mut app = preview(&context);
        let mut signal = d8_engine::MeterSnapshot::SILENT;
        signal.inputs[0] = d8_engine::MeterLevel::from_raw(0);
        signal.inputs[31] = d8_engine::MeterLevel::from_raw(0);
        signal.preamps[7] = d8_engine::MeterLevel::from_raw(0);
        app.meter_feed.publish(signal, Instant::now());
        let mut target = egui::Pos2::ZERO;
        for frame in 0..3 {
            let events = if frame == 0 {
                vec![]
            } else {
                vec![
                    egui::Event::PointerMoved(target),
                    egui::Event::PointerButton {
                        pos: target,
                        button: egui::PointerButton::Primary,
                        pressed: frame == 1,
                        modifiers: egui::Modifiers::NONE,
                    },
                ]
            };
            let output = context.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1000.0, 760.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| app.ui(ctx),
            );
            if frame == 0 {
                target = output
                    .shapes
                    .iter()
                    .find_map(|shape| {
                        if let egui::epaint::Shape::Text(text) = &shape.shape
                            && text.galley.job.text == "Clipping 3"
                        {
                            Some(text.pos + text.galley.rect.size() / 2.0)
                        } else {
                            None
                        }
                    })
                    .expect("title bar must show the received clip count");
            }
        }
        assert_eq!(app.meter_feed.clips(), [0; meter::CLIP_COUNT]);
        assert!(app.pending.is_empty());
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
            Tab::AuraVerb,
            Tab::Meters,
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
            Tab::Matrix,
            Tab::Adat,
            Tab::AuraVerb,
            Tab::Meters,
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
    fn phase_draft_waits_for_matching_readback_without_changing_phantom_or_mode() {
        let now = Instant::now();
        let off = state(20, Some(InputType::Mic), 16);
        let on = state(20, Some(InputType::Mic), 80);
        let mut strip = ChannelStrip::default();
        strip.synchronize(off);
        strip.draft_phase = true;
        strip.phase_wait = Some(now + Duration::from_secs(1));
        strip.observe_phase(off, true, now + Duration::from_secs(2));
        assert!(strip.draft_phase);
        strip.observe_phase(off, false, now);
        assert!(strip.draft_phase);
        strip.observe_phase(on, false, now);
        assert!(strip.phase_wait.is_none());
        assert!(strip.draft_phantom);
        assert_eq!(strip.draft_input, Some(InputType::Mic));
        strip.observe_phase(off, false, now);
        assert!(!strip.draft_phase);
    }

    #[test]
    fn linking_mirrors_only_gain_input_in_both_directions_and_unlink_stops_it() {
        let context = egui::Context::default();
        let mut app = preview(&context);
        app.set_link(PreampPair::new(1).unwrap(), true);
        app.pending.clear();
        app.queue_preamp(Command::gain(
            Channel::new(2).unwrap(),
            Gain::new(27).unwrap(),
        ));
        let a = app.pending.pop().unwrap();
        let b = app.pending.pop().unwrap();
        assert!(matches!(a.key(), CommandKey::Gain(_)) && matches!(b.key(), CommandKey::Gain(_)));
        assert_ne!(a.key(), b.key());
        assert_eq!(app.channels[0].draft_gain, 27);
        app.queue_preamp(Command::phase(Channel::new(1).unwrap(), true));
        assert_eq!(
            app.pending.pop().unwrap().key(),
            CommandKey::Phase(Channel::new(1).unwrap())
        );
        assert!(app.pending.is_empty());
        app.set_link(PreampPair::new(1).unwrap(), false);
        app.pending.clear();
        app.queue_preamp(Command::gain(
            Channel::new(2).unwrap(),
            Gain::new(10).unwrap(),
        ));
        assert_eq!(
            app.pending.pop().unwrap().key(),
            CommandKey::Gain(Channel::new(2).unwrap())
        );
        assert!(app.pending.is_empty());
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
                    for pair in rects.as_chunks::<2>().0 {
                        assert!(
                            (pair[0].right() - pair[1].left()).abs() < 1.0,
                            "paired preamps must touch"
                        );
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
        for tab in [Tab::Todo, Tab::Changelog] {
            app.tab = tab;
            app.debug = true;
            let _ = context.run(screen(), |ctx| app.ui(ctx));
            assert!(matches!(app.tab, Tab::Todo | Tab::Changelog));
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
