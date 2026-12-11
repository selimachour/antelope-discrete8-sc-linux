use clap::{Parser, Subcommand, ValueEnum};
use d8_engine::{
    Channel, Command, CommandKind, DeviceSnapshot, Engine, Gain, HidTransport, InputType, Mix,
    MixerSlot, MixerSource, MixerState, RoutingLayout, Setting, discover_devices, startup_commands,
};
use serde_json::{Value, json};
use std::{path::PathBuf, process::ExitCode, str::FromStr, thread, time::Duration};

#[derive(Parser)]
#[command(
    name = "d8ctl",
    version,
    about = "Control Discrete 8 preamps and four mixers over USB without a GUI"
)]
struct Args {
    /// Print commands without discovering, opening or writing any device.
    #[arg(short = 'n', long, global = true)]
    dry_run: bool,
    /// Select a Discrete 8 HID path (checked against USB ID 23e5:a2b4).
    #[arg(short, long, global = true)]
    device: Option<PathBuf>,
    /// Print machine-readable results. Runtime errors go to stderr as JSON.
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    action: Action,
}

#[derive(Clone, Debug)]
struct Channels(Vec<Channel>);

impl FromStr for Channels {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        if value.eq_ignore_ascii_case("all") {
            return Ok(Self(Channel::all().collect()));
        }
        let number = value
            .parse::<u8>()
            .map_err(|_| "channel must be 1-8 or all")?;
        Channel::new(number)
            .map(|channel| Self(vec![channel]))
            .map_err(|error| error.to_string())
    }
}

#[derive(Clone, Copy, Debug, ValueEnum)]
enum PowerState {
    On,
    Off,
}

impl PowerState {
    fn enabled(self) -> bool {
        matches!(self, Self::On)
    }
}

#[derive(Subcommand)]
enum Action {
    /// Edit a raw AuraVerb parameter using fresh readback; dry-run shows only baseline queries.
    AuraParam { field: String, value: u8 },
    /// Edit a reverb return using fresh readback; dry-run shows only baseline queries.
    AuraReturn {
        mix: Mix,
        #[arg(allow_negative_numbers = true)]
        level_db: i16,
        #[arg(long, value_enum)]
        mute: Option<PowerState>,
    },
    /// Edit an AuraVerb send level and optional pan using fresh readback.
    AuraSend {
        slot: u8,
        #[arg(allow_negative_numbers = true)]
        level_db: i16,
        #[arg(long, allow_negative_numbers = true)]
        pan: Option<i16>,
    },
    /// Select normal Monitor 2 or Reamp output mode.
    Monitor2Mode { mode: d8_engine::Monitor2Mode },
    /// Set the device sample rate in Hz.
    SampleRate { hz: u32 },
    /// Invert preamp polarity on/off (independent of 48V).
    Phase {
        channel: Channels,
        #[arg(value_enum)]
        state: PowerState,
    },
    /// Read preamps, all four mixers and shared routing; sends queries, never settings.
    Status {
        /// Optionally save the observed routing layout for later source commands.
        #[arg(long)]
        routing: Option<PathBuf>,
    },
    /// List matching HID devices without sending vendor commands.
    Devices,
    /// Set gain in whole dB, from -12 to +65.
    Gain {
        /// Preamp number 1-8, or all.
        channel: Channels,
        #[arg(allow_negative_numbers = true)]
        db: i16,
    },
    /// Set mic, line or inst (instrument is supported on channels 1 and 2 only).
    Input {
        /// Input number 1-8, or all.
        channel: Channels,
        kind: InputType,
    },
    /// Set 48V phantom power explicitly on or off.
    #[command(alias = "48v")]
    Phantom {
        /// Preamp number 1-8, or all.
        channel: Channels,
        #[arg(value_enum)]
        state: PowerState,
    },
    /// Write complete strip state for monitor1, monitor2, headphones1 or headphones2.
    Mixer {
        mix: Mix,
        /// Mixer slot number 1-32.
        slot: u8,
        /// Volume in whole dB, -90 to 0.
        #[arg(allow_negative_numbers = true)]
        volume_db: i16,
        /// Pan position, -30 to +30.
        #[arg(allow_negative_numbers = true)]
        pan: i16,
        /// Mute this strip (omitting this flag writes unmuted).
        #[arg(long)]
        mute: bool,
        /// Solo this strip (omitting this flag writes unsoloed).
        #[arg(long)]
        solo: bool,
    },
    /// Change one shared mixer source, preserving the other 31 from a complete layout.
    Source {
        slot: u8,
        /// preamp:1, emu-mic:1, computer-play:1, adat:1, spdif:1, mute, oscillator:1.
        source: MixerSource,
        /// Complete 32-source layout. Updated after a successful live write; dry-run leaves it untouched.
        #[arg(long, default_value = "routing.d8routes")]
        routing: PathBuf,
    },
}

struct Plan {
    commands: Vec<Command>,
    accepted_layout: Option<RoutingLayout>,
}

fn aura_field(field: &str, value: u8) -> d8_engine::Result<usize> {
    if field == "enabled" && value <= 1 {
        return Ok(10);
    }
    d8_engine::AuraConfig::FIELDS.iter().find(|(name,_,lo,hi)| name.to_ascii_lowercase().replace(' ',"-")==field && (*lo..=*hi).contains(&value)).map(|(_,i,_,_)|*i)
        .ok_or_else(||d8_engine::Error::InvalidValue("invalid AuraVerb field/value; use color, predelay, early-ref-gain, late-ref-delay, richness, reverb-time, room-size, reverb-level or enabled (raw integer values)".into()))
}

fn commands(action: &Action) -> d8_engine::Result<Plan> {
    let mut accepted_layout = None;
    let commands = match action {
        Action::AuraSend {
            slot,
            level_db,
            pan,
        } => {
            MixerSlot::new(*slot)?;
            let state = d8_engine::AuraSend::new(*level_db, 32)?;
            if let Some(pan) = pan {
                state.with_pan(*pan)?;
            }
            d8_engine::Query::startup()
                .into_iter()
                .map(Command::query)
                .collect()
        }
        Action::Monitor2Mode { mode } => vec![Command::device(
            d8_engine::DeviceSetting::Monitor2Mode(*mode),
        )?],
        Action::SampleRate { hz } => {
            vec![Command::sample_rate(d8_engine::SampleRate::from_hz(*hz)?)]
        }
        Action::Phase { channel, state } => channel
            .0
            .iter()
            .map(|c| Command::phase(*c, state.enabled()))
            .collect(),
        Action::Gain { channel, db } => {
            let gain = Gain::new(*db)?;
            channel
                .0
                .iter()
                .map(|channel| Command::gain(*channel, gain))
                .collect()
        }
        Action::Input { channel, kind } => channel
            .0
            .iter()
            .map(|channel| Command::input(*channel, *kind))
            .collect::<d8_engine::Result<_>>()?,
        Action::Phantom { channel, state } => channel
            .0
            .iter()
            .map(|channel| Command::phantom(*channel, state.enabled()))
            .collect(),
        Action::Devices => Vec::new(),
        Action::AuraParam { field, value } => {
            aura_field(field, *value)?;
            startup_commands().to_vec()
        }
        Action::AuraReturn { level_db, .. } => {
            d8_engine::AuraReturn::from_raw(0)?.with_level(*level_db)?;
            startup_commands().to_vec()
        }
        Action::Status { .. } => startup_commands().to_vec(),
        Action::Mixer {
            mix,
            slot,
            volume_db,
            pan,
            mute,
            solo,
        } => vec![Command::mixer(
            *mix,
            MixerSlot::new(*slot)?,
            MixerState::new(*volume_db, *pan)?
                .with_mute(*mute)
                .with_solo(*solo),
        )],
        Action::Source {
            slot,
            source,
            routing,
        } => {
            let slot = MixerSlot::new(*slot)?;
            let mut layout = RoutingLayout::load(routing).map_err(|error| {
                d8_engine::Error::InvalidValue(format!(
                    "cannot load complete routing layout {}: {error}",
                    routing.display()
                ))
            })?;
            accepted_layout = Some(layout);
            layout
                .set(slot, *source)?
                .into_iter()
                .map(Command::routing)
                .collect()
        }
    };
    Ok(Plan {
        commands,
        accepted_layout,
    })
}

fn command_json(command: Command, preview: bool) -> Value {
    let mut result = match command.kind() {
        CommandKind::AuraConfig(state) => {
            json!({"parameter":"auraverb_config","value":state.bytes()})
        }
        CommandKind::AuraReturn { index, state } => {
            json!({"parameter":"auraverb_return","index":index,"level_db":state.level_db(),"mute":state.muted()})
        }
        CommandKind::AuraSend { slot, state } => {
            json!({"parameter":"auraverb_send","slot":slot.number(),"value":{"level_db":state.level_db(),"pan":state.pan(),"raw_pan":state.companion()}})
        }
        CommandKind::Device(setting) => {
            json!({"parameter":"device_setting","value":format!("{setting:?}")})
        }
        CommandKind::SampleRate(rate) => json!({"parameter":"sample_rate_hz","value":rate.hz()}),
        CommandKind::PreampLink { pair, enabled } => {
            json!({"parameter":"preamp_link","first":pair.first().number(),"value":enabled})
        }
        CommandKind::Output { output, setting } => {
            let (parameter, value) = match setting {
                d8_engine::OutputSetting::Level(level) => ("output_level", json!(level.db())),
                d8_engine::OutputSetting::Mute(enabled) => ("output_mute", json!(enabled)),
                d8_engine::OutputSetting::Dim(enabled) => ("output_dim", json!(enabled)),
            };
            json!({"output":output.slug(),"parameter":parameter,"value":value})
        }
        CommandKind::Query(query) => {
            json!({"parameter":"query", "selector":query.selector(), "argument":query.argument()})
        }
        CommandKind::Preamp { channel, setting } => {
            let (parameter, value) = match setting {
                Setting::Gain(gain) => ("gain", json!(gain.db())),
                Setting::Input(kind) => ("input", json!(kind.to_string())),
                Setting::Phase(enabled) => ("phase_inverted", json!(enabled)),
                Setting::Phantom(enabled) => ("phantom_power", json!(enabled)),
            };
            json!({"channel": channel.number(), "parameter": parameter, "value": value})
        }
        CommandKind::Mixer { mix, slot, state } => {
            json!({"mix": mix.slug(), "slot": slot.number(), "parameter": "mixer", "value": {"volume_db": state.volume_db(), "pan": state.pan(), "mute": state.mute(), "solo": state.solo()}})
        }
        CommandKind::Routing { table } => {
            json!({"parameter": "routing", "scope": "shared", "bank": table.bank(), "entries": table.entries()})
        }
    };
    let report_hex: String = command
        .report()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    result["status"] = json!(if preview { "preview" } else { "written" });
    result["device_confirmed"] = json!(false);
    result["report_hex"] = json!(report_hex);
    result
}

fn snapshot_json(snapshot: &DeviceSnapshot) -> Value {
    let preamps: Vec<_> = snapshot.preamps.iter().enumerate().map(|(index, state)| json!({
        "channel":index+1,"gain_db":state.gain.map(|gain|gain.db()),"input":state.input.map(|kind|kind.to_string()),
        "raw_gain":state.raw_gain,"raw_input":state.raw_input,"phantom_power":state.phantom_power(),"phase_inverted":state.phase_inverted(),
    })).collect();
    let mixes: serde_json::Map<String, Value> = Mix::ALL.into_iter().map(|mix| {
        let states: Vec<_> = snapshot.mixes[mix.index()].iter().enumerate().map(|(index,state)| json!({
            "slot":index+1,"volume_db":state.volume_db(),"pan":state.pan(),"mute":state.mute(),"solo":state.solo(),
        })).collect();
        (mix.slug().into(), json!(states))
    }).collect();
    let routing: Vec<_> = snapshot
        .routing
        .tables()
        .iter()
        .map(|table| json!({"bank":table.bank(),"entries":table.entries()}))
        .collect();
    let outputs:serde_json::Map<String,Value>=d8_engine::Output::ALL.into_iter().map(|output| {
        let state=snapshot.outputs[output.index()];
        (output.slug().into(),json!({"level_db":state.level.map(|level|level.db()),"mute":state.muted,"dim":state.dimmed,"raw_level":state.raw_level,"raw_dim_flags":state.raw_dim_flags}))
    }).collect();
    let aura: Vec<_> = snapshot
        .aura_sends
        .iter()
        .enumerate()
        .map(|(index, s)| json!({"slot":index+1,"level_db":s.level_db(),"pan":s.pan(),"raw_pan":s.companion()}))
        .collect();
    json!({"auraverb_config":snapshot.aura_config.bytes(),"auraverb_returns":snapshot.aura_returns.map(|s|s.raw()),"auraverb_sends":aura,"source":"device_readback","sample_rate_hz":snapshot.sample_rate.map(|r|r.hz()),"outputs":outputs,"preamps":preamps,"monitor1":mixes["monitor1"],"mixes":mixes,"routing":routing,"adat_routing":{"bank":6,"entries":snapshot.adat_routing.entries()},"reamp_routing":{"bank":4,"entries":snapshot.reamp_routing.entries()},"monitor2_mode":snapshot.settings.monitor2_mode().name()})
}

fn run(args: &Args, completed: &mut Vec<Value>) -> Result<(), Box<dyn std::error::Error>> {
    if matches!(args.action, Action::Devices) {
        #[cfg(windows)]
        if args.json {
            let inventory = d8_engine::windows_hid_inventory()?;
            let devices = inventory
                .devices
                .iter()
                .map(|d| json!({"path":d.path,"name":d.name}))
                .collect::<Vec<_>>();
            let candidates=inventory.candidates.iter().map(|d|json!({"path":d.path,"vendor_id":format!("{:04x}",d.vendor_id),"product_id":format!("{:04x}",d.product_id),"usage_page":format!("{:04x}",d.usage_page),"usage":d.usage,"interface_number":d.interface_number})).collect::<Vec<_>>();
            println!(
                "{}",
                json!({"ok":true,"backend":d8_engine::WINDOWS_HID_BACKEND,"enumerated_hid_collections":inventory.total_collections,"devices":devices,"antelope_candidates":candidates})
            );
            return Ok(());
        }
        let devices = discover_devices()?;
        if args.json {
            let devices: Vec<_> = devices
                .iter()
                .map(|device| json!({"path":device.path,"name":device.name}))
                .collect();
            println!("{}", json!({"ok":true,"devices":devices}));
        } else if devices.is_empty() {
            println!("No USB Discrete 8 SC detected (23e5:a2b4).");
        } else {
            for device in devices {
                println!("{}  {}", device.path.display(), device.name);
            }
        }
        return Ok(());
    }

    if !args.dry_run
        && matches!(
            args.action,
            Action::AuraParam { .. } | Action::AuraReturn { .. } | Action::AuraSend { .. }
        )
    {
        commands(&args.action)?; // Validate before hardware access.
        let mut engine = Engine::new(HidTransport::open(args.device.as_deref())?);
        let snapshot = engine.synchronize(Duration::from_secs(5), |command, _, result| {
            if result.is_ok() {
                completed.push(command_json(command, false));
            }
        })?;
        let command = match &args.action {
            Action::AuraSend {
                slot,
                level_db,
                pan,
            } => {
                let state = snapshot.aura_sends[usize::from(*slot - 1)].with_level(*level_db)?;
                Command::aura_send(
                    MixerSlot::new(*slot)?,
                    match pan {
                        Some(pan) => state.with_pan(*pan)?,
                        None => state,
                    },
                )
            }
            Action::AuraParam { field, value } => {
                let index = aura_field(field, *value)?;
                Command::aura_config(if index == 10 {
                    snapshot.aura_config.with_enabled(*value != 0)
                } else {
                    snapshot.aura_config.with_field(index, *value)?
                })
            }
            Action::AuraReturn {
                mix,
                level_db,
                mute,
            } => {
                let state = snapshot.aura_returns[mix.index()].with_level(*level_db)?;
                Command::aura_return(
                    mix.id(),
                    mute.as_ref()
                        .map_or(state, |m| state.with_mute(m.enabled())),
                )?
            }
            _ => unreachable!(),
        };
        engine.send(command)?;
        completed.push(command_json(command, false));
        if args.json {
            println!("{}", json!({"ok":true,"commands":completed}));
        } else {
            println!("{command}");
        }
        return Ok(());
    }

    if let Action::Status { routing } = &args.action
        && !args.dry_run
    {
        let mut engine = Engine::new(HidTransport::open(args.device.as_deref())?);
        let snapshot = engine.synchronize(Duration::from_secs(5), |command, _, result| {
            if result.is_ok() {
                completed.push(command_json(command, false));
            }
        })?;
        if let Some(path) = routing {
            snapshot.routing.save(path)?;
        }
        if args.json {
            println!(
                "{}",
                json!({"ok":true,"state":snapshot_json(&snapshot),"commands":completed})
            );
        } else {
            println!("Device state read successfully");
            println!(
                "Sample rate: {}",
                snapshot
                    .sample_rate
                    .map_or("unknown".into(), |r| format!("{} Hz", r.hz()))
            );
            for (index, state) in snapshot.preamps.iter().enumerate() {
                let gain = state.gain.map_or_else(
                    || format!("unknown ({})", state.raw_gain),
                    |gain| format!("{:+} dB", gain.db()),
                );
                let input = state.input.map_or_else(
                    || format!("unknown (0x{:02x})", state.raw_input),
                    |input| input.to_string(),
                );
                println!(
                    "Preamp {}: {gain}, {input}, phase {}°, 48V {}",
                    index + 1,
                    if state.phase_inverted() { 180 } else { 0 },
                    if state.phantom_power() { "on" } else { "off" }
                );
            }
            for mix in Mix::ALL {
                for (index, state) in snapshot.mixes[mix.index()].iter().enumerate() {
                    println!(
                        "{mix}, slot {}: {} dB, pan {:+}, mute {}, solo {}",
                        index + 1,
                        state.volume_db(),
                        state.pan(),
                        state.mute(),
                        state.solo()
                    );
                }
            }
            if let Some(path) = routing {
                println!("Routing saved to {}", path.display());
            }
        }
        return Ok(());
    }

    // Validate the entire batch before opening hardware or sending its first command.
    let mut plan = commands(&args.action)?;
    let mut engine = if args.dry_run {
        None
    } else {
        Some(Engine::new(HidTransport::open(args.device.as_deref())?))
    };
    for (index, command) in plan.commands.into_iter().enumerate() {
        if let Some(engine) = &mut engine {
            if index > 0 {
                thread::sleep(Duration::from_millis(20));
            }
            engine.send(command).map_err(|error| {
                format!(
                    "{command}: {error}; {} earlier command(s) were written",
                    completed.len()
                )
            })?;
        }
        let mut record = command_json(command, args.dry_run);
        if let Action::Source { slot, source, .. } = &args.action {
            record["slot"] = json!(slot);
            record["source"] = json!(source.to_string());
        }
        completed.push(record);
        if !args.dry_run
            && let (Action::Source { routing, .. }, CommandKind::Routing { table }) =
                (&args.action, command.kind())
        {
            let accepted = plan.accepted_layout.as_mut().expect("routing plan");
            accepted.replace(table);
            accepted.save(routing).map_err(|error| format!("routing was written to the device, but saving {} failed: {error}; reload the actual routing before another edit", routing.display()))?;
        }
        if !args.json {
            if args.dry_run {
                let bytes = command
                    .report()
                    .iter()
                    .enumerate()
                    .filter(|(_, byte)| **byte != 0)
                    .map(|(offset, byte)| format!("[{offset}]=0x{byte:02x}"))
                    .collect::<Vec<_>>()
                    .join(" ");
                println!("preview: {command}: {bytes}");
            } else {
                println!("written: {command} (state not read back by this command)");
            }
        }
    }
    if args.json {
        println!("{}", json!({"ok":true,"commands":completed}));
    }
    Ok(())
}

fn main() -> ExitCode {
    let args = Args::parse();
    let mut completed = Vec::new();
    match run(&args, &mut completed) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            if args.json {
                eprintln!(
                    "{}",
                    json!({"ok":false,"error":error.to_string(),"completed":completed})
                );
            } else {
                eprintln!("error: {error}");
            }
            ExitCode::FAILURE
        }
    }
}
