//! Aggregate physical devices into the single controller port exposed by the host.
use crate::pad::GameInput;
use shinki_emu_manager_core::{GamepadInput as Button, InputMapping};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
struct Device {
    keys: BTreeSet<Button>,
    axes: [f32; 4],
    // Hat, analog triggers and both sticks can duplicate key events.
    directions: BTreeSet<Button>,
}

#[derive(Default)]
pub struct ControllerInput {
    devices: BTreeMap<i32, Device>,
    down: BTreeSet<Button>,
    axes: [f32; 4],
}

#[derive(Debug, Clone, Copy)]
pub enum Sample {
    Key(Button, bool),
    Axis(usize, f32),
    Motion {
        sticks: [f32; 4],
        hat: [f32; 2],
        triggers: [f32; 2],
    },
    Remove,
    Reset,
}

impl Device {
    fn direction(&mut self, button: Button, value: f32, thresholds: (f32, f32)) {
        let (press, release) = thresholds;
        if value >= press {
            self.directions.insert(button);
        } else if value <= release {
            self.directions.remove(&button);
        }
    }

    fn stick(&mut self, axis: usize, value: f32, thresholds: (f32, f32)) {
        use Button::*;
        let (low, high) = match axis {
            0 => (LeftStickLeft, LeftStickRight),
            1 => (LeftStickUp, LeftStickDown),
            2 => (RightStickLeft, RightStickRight),
            3 => (RightStickUp, RightStickDown),
            _ => return,
        };
        if value.is_finite() {
            self.axes[axis] = if value.abs() <= thresholds.1 { 0. } else { value.clamp(-1., 1.) };
            self.direction(low, -value, thresholds);
            self.direction(high, value, thresholds);
        }
    }
}

impl ControllerInput {
    pub fn push(
        &mut self,
        id: i32,
        sample: Sample,
        mapping: &InputMapping,
        out: &mut Vec<GameInput>,
    ) {
        use Button::*;
        if !mapping.gamepad_enabled {
            *self = Self::default();
            return;
        }
        let thresholds = mapping.deadzone.thresholds();
        match sample {
            Sample::Reset => self.devices.clear(),
            Sample::Remove => {
                self.devices.remove(&id);
            }
            Sample::Key(key, pressed) => {
                let device = self.devices.entry(id).or_default();
                if pressed {
                    device.keys.insert(key);
                } else {
                    device.keys.remove(&key);
                }
            }
            Sample::Axis(axis, value) => self
                .devices
                .entry(id)
                .or_default()
                .stick(axis, value, thresholds),
            Sample::Motion {
                sticks,
                hat,
                triggers,
            } => {
                let device = self.devices.entry(id).or_default();
                for (i, value) in sticks.into_iter().enumerate() {
                    device.stick(i, value, thresholds);
                }
                for (button, value) in [
                    (DpadUp, -hat[1]),
                    (DpadDown, hat[1]),
                    (DpadLeft, -hat[0]),
                    (DpadRight, hat[0]),
                    (LeftTrigger, triggers[0]),
                    (RightTrigger, triggers[1]),
                ] {
                    device.direction(button, value, thresholds);
                }
            }
        }
        let mut down = BTreeSet::new();
        let mut axes = [0.0_f32; 4];
        for device in self.devices.values() {
            down.extend(device.keys.union(&device.directions).copied());
            for (axis, value) in axes.iter_mut().zip(device.axes) {
                if value.abs() > axis.abs() {
                    *axis = value;
                }
            }
        }
        // Release old directions before pressing an opposite direction.
        for (buttons, pressed) in [(&self.down, false), (&down, true)] {
            let other = if pressed { &self.down } else { &down };
            for button in buttons.difference(other) {
                let value = if pressed { 1. } else { 0. };
                if let Some(index) = button.port_index() {
                    out.push(GameInput {
                        control: format!("raw.{index}"),
                        button: None,
                        pressed,
                        value,
                    });
                }
                out.push(GameInput {
                    button: Some(*button),
                    pressed,
                    value,
                    control: mapping.gamepad.get(button).cloned().unwrap_or_default(),
                });
            }
        }
        self.down = down;
        for (i, value) in axes.into_iter().enumerate() {
            if self.axes[i] != value {
                out.push(GameInput {
                    control: format!("raw.{}", i + 16),
                    button: None,
                    pressed: value != 0.,
                    value,
                });
            }
        }
        self.axes = axes;
    }
}

#[test]
fn android_motion_and_keys_share_a_port_without_duplicate_edges() {
    use Button::*;
    let mut hub = ControllerInput::default();
    let mut map = InputMapping::default();
    map.gamepad.insert(RightStickUp, "pointer.primary".into());
    assert!(map.consumes_pad_value(19, -0.8));
    assert!(!map.consumes_pad_value(19, 0.8));
    let mut out = vec![];
    hub.push(1, Sample::Key(DpadUp, true), &map, &mut out);
    hub.push(2, Sample::Key(DpadUp, true), &map, &mut out);
    let motion = |v| Sample::Motion {
        sticks: [v, 0., 0., -v],
        hat: [0., -v],
        triggers: [v, 0.],
    };
    hub.push(1, motion(0.9), &map, &mut out);
    assert_eq!(out.iter().filter(|e| e.button == Some(DpadUp)).count(), 1);
    assert!(out.iter().any(|e| e.control == "raw.19" && e.value == -0.9));
    assert!(
        out.iter()
            .any(|e| e.control == "pointer.primary" && e.pressed)
    );
    assert!(
        out.iter()
            .any(|e| e.button == Some(LeftTrigger) && e.pressed)
    );
    out.clear();
    hub.push(1, motion(0.45), &map, &mut out);
    assert!(out.iter().all(|e| e.button.is_none()));
    hub.push(1, Sample::Remove, &map, &mut out);
    assert!(!out.iter().any(|e| e.button == Some(DpadUp)));
    assert!(out.iter().any(|e| e.control == "raw.19" && e.value == 0.));
    hub.push(0, Sample::Reset, &map, &mut out);
    assert!(out.iter().any(|e| e.button == Some(DpadUp) && !e.pressed));
}
