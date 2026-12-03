use d8_engine::{Command, CommandKey};
use std::collections::VecDeque;

/// Keep one pending value per control; mixer writes contain complete strip state.
#[derive(Default)]
pub struct PendingCommands(VecDeque<Command>);

impl PendingCommands {
    pub fn push(&mut self, command: Command) {
        let existing = self
            .0
            .iter_mut()
            .find(|pending| pending.key() == command.key());
        if let Some(existing) = existing {
            *existing = command;
        } else {
            self.0.push_back(command);
        }
    }

    pub fn pop(&mut self) -> Option<Command> {
        self.0.pop_front()
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    pub fn remove(&mut self, key: CommandKey) {
        self.0.retain(|command| command.key() != key);
    }

    pub fn contains(&self, key: CommandKey) -> bool {
        self.0.iter().any(|command| command.key() == key)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_settings_coalesce_separately_and_never_overwrite_other_outputs() {
        use d8_engine::{Output, OutputLevel};
        let mut pending = PendingCommands::default();
        pending.push(Command::output_level(
            Output::Monitor1,
            OutputLevel::new(-60).unwrap(),
        ));
        pending.push(Command::output_mute(Output::Monitor1, true));
        pending.push(Command::output_dim(Output::Monitor1, true));
        pending.push(Command::output_level(
            Output::Monitor2,
            OutputLevel::new(-30).unwrap(),
        ));
        let final_level = Command::output_level(Output::Monitor1, OutputLevel::new(-20).unwrap());
        pending.push(final_level);
        assert_eq!(pending.pop(), Some(final_level));
        assert_eq!(
            pending.pop(),
            Some(Command::output_mute(Output::Monitor1, true))
        );
        assert_eq!(
            pending.pop(),
            Some(Command::output_dim(Output::Monitor1, true))
        );
        assert_eq!(
            pending.pop(),
            Some(Command::output_level(
                Output::Monitor2,
                OutputLevel::new(-30).unwrap()
            ))
        );
        assert!(pending.is_empty());
    }
    use d8_engine::{Channel, Gain, InputType};

    fn gain(channel: u8, db: i16) -> Command {
        Command::gain(Channel::new(channel).unwrap(), Gain::new(db).unwrap())
    }

    #[test]
    fn phantom_edits_coalesce_without_losing_gain_input_or_other_channels() {
        let mut pending = PendingCommands::default();
        let ch = Channel::new(1).unwrap();
        let input = Command::input(ch, InputType::Mic).unwrap();
        let other = Command::phantom(Channel::new(8).unwrap(), true);
        pending.push(Command::phantom(ch, true));
        pending.push(gain(1, 20));
        pending.push(input);
        pending.push(other);
        pending.push(Command::phantom(ch, false));
        assert_eq!(pending.pop(), Some(Command::phantom(ch, false)));
        assert_eq!(pending.pop(), Some(gain(1, 20)));
        assert_eq!(pending.pop(), Some(input));
        assert_eq!(pending.pop(), Some(other));
        assert!(pending.is_empty());
    }

    #[test]
    fn identical_channel_numbers_in_different_mixes_never_coalesce_together() {
        use d8_engine::{Mix, MixerSlot, MixerState};
        let mut pending = PendingCommands::default();
        let slot = MixerSlot::new(1).unwrap();
        for db in [-40, -20] {
            for mix in Mix::ALL {
                pending.push(Command::mixer(
                    mix,
                    slot,
                    MixerState::new(db - i16::from(mix.id()), 0)
                        .unwrap()
                        .with_solo(true),
                ));
            }
        }
        for mix in Mix::ALL {
            assert_eq!(
                pending.pop(),
                Some(Command::mixer(
                    mix,
                    slot,
                    MixerState::new(-20 - i16::from(mix.id()), 0)
                        .unwrap()
                        .with_solo(true)
                ))
            );
        }
        assert!(pending.is_empty());
    }

    #[test]
    fn rapid_gain_changes_keep_final_value_without_losing_input_or_other_channels() {
        let mut pending = PendingCommands::default();
        let input = Command::input(Channel::new(1).unwrap(), InputType::Line).unwrap();
        pending.push(gain(1, 0));
        pending.push(input);
        pending.push(gain(2, 20));
        for db in -12..=65 {
            pending.push(gain(1, db));
        }
        assert_eq!(pending.pop(), Some(gain(1, 65)));
        assert_eq!(pending.pop(), Some(input));
        assert_eq!(pending.pop(), Some(gain(2, 20)));
        assert!(pending.is_empty());
    }

    #[test]
    fn repeated_edits_are_bounded_to_sixteen_settings_and_can_be_cancelled() {
        let mut pending = PendingCommands::default();
        for db in -12..=65 {
            for channel in Channel::all() {
                pending.push(Command::gain(channel, Gain::new(db).unwrap()));
                pending.push(Command::input(channel, InputType::Line).unwrap());
            }
        }
        assert_eq!(pending.0.len(), 16);
        pending.clear();
        assert!(pending.pop().is_none());
    }

    #[test]
    fn mixer_edits_coalesce_complete_pair_without_colliding_with_preamps() {
        use d8_engine::{Mix, MixerSlot, MixerState};
        let mixer = |slot, volume, pan| {
            Command::mixer(
                Mix::Monitor1,
                MixerSlot::new(slot).unwrap(),
                MixerState::new(volume, pan).unwrap(),
            )
        };
        let mut pending = PendingCommands::default();
        pending.push(gain(1, 20));
        pending.push(mixer(1, -50, 15));
        pending.push(mixer(2, -20, -15));
        pending.push(mixer(1, -30, 15));
        pending.push(mixer(1, -30, -30));
        assert_eq!(pending.pop(), Some(gain(1, 20)));
        assert_eq!(pending.pop(), Some(mixer(1, -30, -30)));
        assert_eq!(pending.pop(), Some(mixer(2, -20, -15)));
        assert!(pending.is_empty());
    }

    #[test]
    fn stopping_one_strip_cancels_only_its_pending_write() {
        use d8_engine::{Mix, MixerSlot, MixerState};
        let mixer = Command::mixer(
            Mix::Monitor1,
            MixerSlot::new(32).unwrap(),
            MixerState::new(-20, 15).unwrap(),
        );
        let mut pending = PendingCommands::default();
        pending.push(mixer);
        pending.push(gain(1, 20));
        pending.remove(mixer.key());
        assert_eq!(pending.pop(), Some(gain(1, 20)));
        assert!(pending.is_empty());
    }

    #[test]
    fn routing_coalesces_by_table_without_losing_other_slots_or_upstream_edits() {
        use d8_engine::{CommandKind, MixerSlot, RoutingLayout};
        let mut layout: RoutingLayout = include_str!("../../../routing-captured.d8routes")
            .parse()
            .unwrap();
        let mut pending = PendingCommands::default();
        for (slot, source) in [(32, "mute"), (31, "computer-play:24"), (1, "preamp:8")] {
            for table in layout
                .set(MixerSlot::new(slot).unwrap(), source.parse().unwrap())
                .unwrap()
            {
                pending.push(Command::routing(table));
            }
        }
        assert_eq!(pending.0.len(), 5);
        while let Some(command) = pending.pop() {
            let CommandKind::Routing { table } = command.kind() else {
                panic!("routing command")
            };
            if table.bank() == 8 {
                assert_eq!(table.entries()[0], [0, 7]);
            } else {
                assert_eq!(table.entries()[30], [1, 23]);
                assert_eq!(table.entries()[31], [9, 0]);
            }
        }
    }
    #[test]
    fn coalescing_mixer_edits_keeps_mute_and_solo_with_latest_volume_and_pan() {
        use d8_engine::{Mix, MixerSlot, MixerState};
        let slot = MixerSlot::new(1).unwrap();
        let mut pending = PendingCommands::default();
        pending.push(Command::mixer(
            Mix::Monitor1,
            slot,
            MixerState::new(-90, 0).unwrap().with_mute(true),
        ));
        let latest = Command::mixer(
            Mix::Monitor1,
            slot,
            MixerState::new(-20, 15)
                .unwrap()
                .with_mute(true)
                .with_solo(true),
        );
        pending.push(latest);
        assert_eq!(pending.pop(), Some(latest));
        assert!(pending.is_empty());
    }
}
