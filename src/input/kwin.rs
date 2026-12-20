//! Explicit KWin RemoteDesktop EIS transport. The private bus owns the grant.
use super::{Event, plan::KEY};
use crate::Result;
use futures_util::StreamExt;
use reis::{
    ei,
    event::{Connection, Device, DeviceCapability as Cap, EiEvent},
};
use std::{os::fd::OwnedFd, time::Duration};
use tokio::sync::oneshot;

const BAD: &str = "kwin_eis_unavailable";
const LOST: &str = "outcome_unknown";

pub struct Devices {
    _bus: zbus::Connection,
    stop: oneshot::Sender<()>,
    conn: Connection,
    devices: Vec<Device>,
}

impl Devices {
    // KWin's D-Bus mask uses the portal bits (keyboard=1, pointer=2).
    // Only the EIS seat binding uses the individual libei capability bits.
    pub async fn open(mask: u32) -> Result<Self> {
        let bus = zbus::Connection::session().await.map_err(|_| BAD)?;
        let mut caps = Cap::Pointer | Cap::PointerAbsolute | Cap::Button | Cap::Scroll;
        if mask == 1 {
            caps = Cap::Keyboard.into();
        }
        if mask == 3 {
            caps |= Cap::Keyboard;
        }
        let reply = bus
            .call_method(
                Some("org.kde.KWin"),
                "/org/kde/KWin/EIS/RemoteDesktop",
                Some("org.kde.KWin.EIS.RemoteDesktop"),
                "connectToEIS",
                &(mask as i32),
            )
            .await
            .map_err(|_| BAD)?;
        let (fd, _cookie): (zbus::zvariant::OwnedFd, i32) =
            reply.body().deserialize().map_err(|_| BAD)?;
        let context = ei::Context::new(OwnedFd::from(fd).into()).map_err(|_| BAD)?;
        let (stop, closed) = oneshot::channel();
        let (ready, rx) = oneshot::channel();
        // The converter holds non-Send callbacks. Drive it on one worker until
        // cancellation, including during handshake and while the caller is idle.
        tokio::task::spawn_blocking(move || {
            let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            else {
                return;
            };
            runtime.block_on(async move {
                let pump = async {
                    let (conn, mut events) = context
                        .handshake_tokio("ydodesk", ei::handshake::ContextType::Sender)
                        .await
                        .ok()?;
                    let mut devices = Vec::new();
                    let mut ready = Some(ready);
                    let mut missing = caps;
                    while let Some(Ok(event)) = events.next().await {
                        match event {
                            EiEvent::SeatAdded(e) => e.seat.bind_capabilities(caps),
                            EiEvent::DeviceResumed(e) => {
                                let d = e.device;
                                for c in caps {
                                    if d.has_capability(c) {
                                        missing.remove(c);
                                    }
                                }

                                d.device()
                                    .start_emulating(conn.serial(), devices.len() as u32 + 1);
                                devices.push(d);
                                if missing.is_empty()
                                    && let Some(tx) = ready.take()
                                {
                                    tx.send((conn.clone(), devices.clone())).ok()?;
                                }
                            }
                            EiEvent::Disconnected(_)
                            | EiEvent::DeviceRemoved(_)
                            | EiEvent::DevicePaused(_)
                            | EiEvent::SeatRemoved(_) => break,
                            _ => (),
                        }
                        conn.flush().ok()?;
                    }
                    Some(())
                };
                tokio::select! {_=closed=>(),_=pump=>()}
            })
        });
        let (conn, devices) = tokio::time::timeout(Duration::from_secs(3), rx)
            .await
            .map_err(|_| BAD)?
            .map_err(|_| BAD)?;
        Ok(Self {
            _bus: bus,
            stop,
            conn,
            devices,
        })
    }

    fn emit<T: ei::Interface>(&self, action: impl FnOnce(T)) -> Result<()> {
        if self.stop.is_closed() {
            return Err(LOST);
        }
        let (d, interface) = self
            .devices
            .iter()
            .find_map(|d| d.interface::<T>().map(|i| (d, i)))
            .ok_or(BAD)?;
        action(interface);
        let now = rustix::time::clock_gettime(rustix::time::ClockId::Monotonic);
        d.device().frame(
            self.conn.serial(),
            now.tv_sec as u64 * 1_000_000 + now.tv_nsec as u64 / 1000,
        );
        self.conn.flush().map_err(|_| LOST)
    }

    pub fn validate(&self, events: &[Event]) -> Result<()> {
        for event in events {
            if let Event::Edge(KEY, code, _) = *event {
                physical(code)?;
            }
        }
        Ok(())
    }

    pub fn edge(&self, method: &str, code: i32, down: bool) -> Result<()> {
        if method != KEY {
            use ei::button::ButtonState::*;
            return self
                .emit(|b: ei::Button| b.button(code as u32, if down { Press } else { Released }));
        }
        use ei::keyboard::KeyState::*;
        let (key, shift) = physical(code)?;
        self.emit(|k: ei::Keyboard| {
            if shift && down {
                k.key(42, Press);
            }
            k.key(key, if down { Press } else { Released });
            if shift && !down {
                k.key(42, Released);
            }
        })
    }

    pub fn motion(&self, x: f64, y: f64, absolute: bool) -> Result<()> {
        if absolute {
            self.emit(|p: ei::PointerAbsolute| p.motion_absolute(x as f32, y as f32))
        } else {
            self.emit(|p: ei::Pointer| p.motion_relative(x as f32, y as f32))
        }
    }

    pub fn scroll(&self, axis: u32, steps: i32) -> Result<()> {
        let v = steps.checked_mul(120).ok_or("invalid_scroll")?;
        let (x, y) = if axis == 0 { (0, v) } else { (v, 0) };
        self.emit(|s: ei::Scroll| s.scroll_discrete(x, y))
    }
}

// EIS sends physical key positions. Use the US reference layout for shortcuts.
fn physical(sym: i32) -> Result<(u32, bool)> {
    const SPECIAL: &[(i32, u32)] = &[
        (0xffe3, 29),
        (0xffe4, 97),
        (0xffe1, 42),
        (0xffe2, 54),
        (0xffe5, 58),
        (0xffe9, 56),
        (0xffea, 100),
        (0xffeb, 125),
        (0xffec, 126),
        (0xff0d, 28),
        (0xff09, 15),
        (0xff1b, 1),
        (32, 57),
        (0xff08, 14),
        (0xffff, 111),
        (0xff50, 102),
        (0xff57, 107),
        (0xff55, 104),
        (0xff56, 109),
        (0xff63, 110),
        (0xff51, 105),
        (0xff52, 103),
        (0xff53, 106),
        (0xff54, 108),
    ];
    if let Some((_, key)) = SPECIAL.iter().find(|(s, _)| *s == sym) {
        return Ok((*key, false));
    }
    if (0xffbe..=0xffc9).contains(&sym) {
        return Ok((
            sym as u32 - 0xffbe + if sym < 0xffc8 { 59 } else { 77 },
            false,
        ));
    }
    for (offset, plain, shift) in [
        (2, "1234567890-=", "!@#$%^&*()_+"),
        (16, "qwertyuiop[]", "QWERTYUIOP{}"),
        (30, "asdfghjkl;'\u{60}", "ASDFGHJKL:\"~"),
        (43, "\\zxcvbnm,./", "|ZXCVBNM<>?"),
    ] {
        for (row, modified) in [(plain, false), (shift, true)] {
            if let Some(index) = row.bytes().position(|b| i32::from(b) == sym) {
                return Ok((offset + index as u32, modified));
            }
        }
    }
    Err("invalid_key")
}

#[test]
fn shortcut_positions() {
    assert_eq!(physical(0xffbe), Ok((59, false)));
    assert_eq!(physical(0xffc9), Ok((88, false)));
    assert_eq!(physical(0xffca), Err("invalid_key"));
    assert_eq!(physical(43), Ok((13, true)));
    assert_eq!(physical(122), Ok((44, false)));
}
