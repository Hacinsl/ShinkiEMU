//! Slint drains the NativeActivity queue before its lifecycle listener runs.
//! Claim only controller events in the pre-dispatch filter, on the UI thread.
use super::{GameInput, InputMapping};
use android_activity::input::{Axis, InputEvent, KeyAction, Keycode, MotionAction, Source};
use shinki_emu_manager_core::GamepadInput as Button;
use shinki_emu_manager_domain::controller_input::{ControllerInput, Sample};
use std::{
    cell::RefCell,
    rc::{Rc, Weak},
    sync::Arc,
};

type Wake = Arc<dyn Fn() + Send + Sync>;

thread_local! {
    static CURRENT: RefCell<Weak<RefCell<Stream>>> = RefCell::default();
}

struct Stream {
    mapping: InputMapping,
    state: ControllerInput,
    pending: Vec<GameInput>,
    wake: Option<Wake>,
}

pub(crate) struct GameInputPump(Rc<RefCell<Stream>>);

impl GameInputPump {
    pub(crate) fn new(mapping: InputMapping) -> Result<Self, String> {
        let stream = Rc::new(RefCell::new(Stream {
            mapping,
            state: ControllerInput::default(),
            pending: Vec::new(),
            wake: None,
        }));
        CURRENT.with(|slot| slot.replace(Rc::downgrade(&stream)));
        i_slint_backend_android_activity::set_input_filter(Some(filter));
        Ok(Self(stream))
    }

    pub(crate) fn set_mapping(&mut self, mapping: InputMapping) -> Result<(), String> {
        let mut stream = self.0.borrow_mut();
        if stream.mapping != mapping {
            stream.state = ControllerInput::default();
            stream.pending.clear();
            stream.mapping = mapping;
        }
        Ok(())
    }

    pub(crate) fn set_wake(&mut self, wake: Wake) -> Result<(), String> {
        self.0.borrow_mut().wake = Some(wake);
        Ok(())
    }

    pub(crate) fn poll(&mut self) -> Result<Vec<GameInput>, String> {
        Ok(std::mem::take(&mut self.0.borrow_mut().pending))
    }
}

impl Drop for GameInputPump {
    fn drop(&mut self) {
        if CURRENT.with(|slot| slot.borrow().ptr_eq(&Rc::downgrade(&self.0))) {
            i_slint_backend_android_activity::set_input_filter(None);
        }
    }
}

pub(crate) fn reset() {
    submit(0, Sample::Reset);
}
pub(crate) fn disconnected(id: i32) {
    submit(id, Sample::Remove);
}

fn submit(id: i32, sample: Sample) {
    let Some(stream) = CURRENT.with(|slot| slot.borrow().upgrade()) else {
        return;
    };
    let mut stream = stream.borrow_mut();
    let Stream {
        mapping,
        state,
        pending,
        wake,
    } = &mut *stream;
    let empty = pending.is_empty();
    state.push(id, sample, mapping, pending);
    if empty
        && !pending.is_empty()
        && let Some(wake) = wake
    {
        wake();
    }
}

fn filter(event: &InputEvent<'_>) -> bool {
    use Button::*;
    match event {
        InputEvent::KeyEvent(key) => {
            let pad = matches!(
                key.source(),
                Source::Gamepad | Source::Joystick | Source::Dpad
            );
            let button = match key.key_code() {
                Keycode::ButtonA => South,
                Keycode::ButtonB => East,
                Keycode::ButtonX => West,
                Keycode::ButtonY => North,
                Keycode::ButtonStart => Start,
                Keycode::ButtonSelect => Select,
                Keycode::ButtonL1 => LeftShoulder,
                Keycode::ButtonR1 => RightShoulder,
                Keycode::ButtonL2 => LeftTrigger,
                Keycode::ButtonR2 => RightTrigger,
                Keycode::ButtonThumbl => LeftThumb,
                Keycode::ButtonThumbr => RightThumb,
                Keycode::DpadLeft if pad => DpadLeft,
                Keycode::DpadRight if pad => DpadRight,
                Keycode::DpadUp if pad => DpadUp,
                Keycode::DpadDown if pad => DpadDown,
                Keycode::DpadCenter if pad => South,
                _ => return false,
            };
            match key.action() {
                KeyAction::Down if key.repeat_count() == 0 => {
                    submit(key.device_id(), Sample::Key(button, true))
                }
                KeyAction::Up => submit(key.device_id(), Sample::Key(button, false)),
                _ => {}
            }
        }
        InputEvent::MotionEvent(motion)
            if matches!(motion.source(), Source::Joystick | Source::Gamepad) =>
        {
            if motion.action() == MotionAction::Cancel {
                disconnected(motion.device_id());
            } else if motion.pointer_count() > 0 {
                let pointer = motion.pointer_at_index(0);
                let axis = |a| pointer.axis_value(a);
                let right = [axis(Axis::Z), axis(Axis::Rz)];
                let [rx, ry] = if right == [0., 0.] {
                    [axis(Axis::Rx), axis(Axis::Ry)]
                } else {
                    right
                };
                submit(
                    motion.device_id(),
                    Sample::Motion {
                        sticks: [axis(Axis::X), axis(Axis::Y), rx, ry],
                        hat: [axis(Axis::HatX), axis(Axis::HatY)],
                        triggers: [
                            axis(Axis::Ltrigger).max(axis(Axis::Brake)),
                            axis(Axis::Rtrigger).max(axis(Axis::Gas)),
                        ],
                    },
                );
            }
        }
        _ => return false,
    }
    true
}
