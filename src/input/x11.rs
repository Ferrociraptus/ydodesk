use super::InputReceipt;
use super::{
    Event, Result, check_unlocked,
    plan::{KEY, Plan},
};
use crate::x11::{BAD, X11DisplayConnection};
use tokio::task::block_in_place;
use x11rb::{
    connection::Connection,
    protocol::{xproto::*, xtest},
};

pub(super) struct X11InputDevices(X11DisplayConnection);
struct PressedX11Inputs<'a>(&'a X11InputDevices, Vec<(u8, u8)>);

impl Drop for PressedX11Inputs<'_> {
    fn drop(&mut self) {
        for (kind, code) in self.1.drain(..).rev() {
            let _ = self.0.emit(kind + 1, code, 0, 0);
        }
    }
}

impl X11InputDevices {
    pub fn open() -> Result<Self> {
        let d = X11DisplayConnection::open()?;
        xtest::get_version(&d.bus, 2, 2)
            .map_err(|_| BAD)?
            .reply()
            .map_err(|_| "xtest_unavailable")?;
        Ok(Self(d))
    }
    fn emit(&self, kind: u8, code: u8, x: i16, y: i16) -> Result<()> {
        block_in_place(|| {
            xtest::fake_input(&self.0.bus, kind, code, 0, self.0.root, x, y, 0)
                .map_err(|_| "outcome_unknown")?
                .check()
                .map_err(|_| "outcome_unknown")
        })
    }
    fn prepare(&self, events: &mut [Event]) -> Result<()> {
        let s = self.0.bus.setup();
        let min = s.min_keycode;
        let map = self
            .0
            .bus
            .get_keyboard_mapping(min, s.max_keycode - min + 1)
            .map_err(|_| BAD)?
            .reply()
            .map_err(|_| BAD)?;
        for event in events {
            match event {
                Event::Scroll(_, steps) if steps.unsigned_abs() > 120 => {
                    return Err("invalid_count");
                }
                Event::Edge(KEY, key, _) => {
                    let index = map
                        .keysyms
                        .chunks(usize::from(map.keysyms_per_keycode).max(1))
                        .position(|k| k[0] == *key as u32)
                        .ok_or("unsupported_keysym")?;
                    *key = i32::from(min) + index as i32;
                }
                Event::Edge(_, code, _) => {
                    *code = match *code {
                        272 => 1,
                        273 => 3,
                        _ => 2,
                    }
                }
                Event::Move(x, y, _)
                    if i16::try_from(*x).is_err() || i16::try_from(*y).is_err() =>
                {
                    return Err("invalid_coordinate");
                }
                _ => (),
            }
        }
        Ok(())
    }
    pub async fn send(&self, mut plan: Plan) -> Result<InputReceipt> {
        block_in_place(|| self.prepare(&mut plan.events))?;
        let mut held = PressedX11Inputs(self, Vec::new());
        for event in plan.events {
            crate::agent::guard().await?;
            check_unlocked().await?;
            match event {
                Event::Pause(ms) => tokio::time::sleep(std::time::Duration::from_millis(ms)).await,
                Event::Edge(method, code, down) => {
                    let kind = if method == KEY {
                        KEY_PRESS_EVENT
                    } else {
                        BUTTON_PRESS_EVENT
                    };
                    if down {
                        held.1.push((kind, code as u8));
                    }
                    self.emit(kind + u8::from(!down), code as u8, 0, 0)?;
                    if !down {
                        held.1.retain(|e| *e != (kind, code as u8));
                    }
                }
                Event::Scroll(axis, steps) => {
                    let button = 4 + 2 * axis as u8 + u8::from(steps > 0);
                    for _ in 0..steps.unsigned_abs() {
                        held.1.push((BUTTON_PRESS_EVENT, button));
                        self.emit(BUTTON_PRESS_EVENT, button, 0, 0)?;
                        self.emit(BUTTON_RELEASE_EVENT, button, 0, 0)?;
                        held.1.pop();
                    }
                }
                Event::Move(x, y, ms) => {
                    let (sx, sy) = block_in_place(|| self.0.pointer())?;
                    let n = ms.div_ceil(16).max(1) as i32;
                    let delta = |start: i32, end: i32| {
                        if plan.target.is_some() {
                            end - start
                        } else {
                            end
                        }
                    };
                    for i in 1..=n {
                        if ms > 0 {
                            tokio::time::sleep(std::time::Duration::from_millis(ms / n as u64))
                                .await;
                            crate::agent::guard().await?;
                            check_unlocked().await?;
                        }
                        let px = sx + delta(sx, x) * i / n;
                        let py = sy + delta(sy, y) * i / n;
                        self.emit(
                            MOTION_NOTIFY_EVENT,
                            0,
                            px.try_into().map_err(|_| "invalid_coordinate")?,
                            py.try_into().map_err(|_| "invalid_coordinate")?,
                        )?;
                    }
                }
            }
        }
        if let Some(target) = plan.target
            && block_in_place(|| self.0.pointer())? != target
        {
            return Err("outcome_unknown");
        }
        Ok(InputReceipt {
            sent: true,
            backend: Some("x11"),
            verified: Some(plan.target.is_some()),
            end: None,
        })
    }
}
