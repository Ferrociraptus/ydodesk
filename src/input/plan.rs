use super::{Event, keysym};
use crate::Result;

pub enum KeyboardCommand {
    Key {
        chord: String,
    },
    Type {
        value: String,
        delay_ms: Option<u64>,
    },
}
pub enum PointerCommand {
    Click {
        button: String,
        count: Option<u8>,
    },
    Move(Motion),
    Drag {
        motion: Motion,
        button: Option<String>,
    },
    Scroll {
        steps: i32,
        horizontal: bool,
    },
}
pub enum InputRequest {
    Keyboard(KeyboardCommand),
    Pointer(PointerCommand),
    Gesture { sequence: Sequence },
}
use rmcp::schemars::{self, JsonSchema};
use serde::Deserialize;

pub(super) const KEY: &str = "NotifyKeyboardKeysym";
const BUTTON: &str = "NotifyPointerButton";

#[derive(Debug, clap::Args, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Motion {
    #[arg(allow_negative_numbers = true)]
    pub dx: crate::paths::Coord,
    #[arg(allow_negative_numbers = true)]
    pub dy: crate::paths::Coord,
    /// desktop, output:NAME, window:ID, element:ID, client (automatic) or client:SCALE,DX,DY.
    #[arg(long)]
    pub space: Option<String>,
    /// Travel time in milliseconds, at most 5000.
    #[arg(long)]
    pub duration_ms: Option<u64>,
    /// Global logical X and Y. Portal mode requires readback. Native Wayland reports unverified delivery.
    #[arg(long)]
    #[serde(default)]
    pub absolute: bool,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct Sequence(pub(crate) Vec<Step>);

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Step {
    Key(String),
    Down(String),
    Up(String),
    ButtonDown(String),
    ButtonUp(String),
    Move([i32; 2]),
    Wait(u64),
}

pub fn parse_sequence(raw: &str) -> Result<Sequence> {
    serde_json::from_str(raw).map_err(|_| "invalid_sequence")
}

fn button(name: &str) -> Result<i32> {
    match name {
        "left" => Ok(272),
        "right" => Ok(273),
        "middle" => Ok(274),
        _ => Err("invalid_button"),
    }
}

#[derive(Default)]
pub(super) struct Plan {
    pub device: u32,
    pub events: Vec<Event>,
    pub literal: bool,
    pub target: Option<(i32, i32)>,
}

impl Plan {
    fn edge(&mut self, method: &'static str, code: i32, down: bool) {
        self.device |= if method == KEY { 1 } else { 2 };
        self.events.push(Event::Edge(method, code, down));
    }
    fn chord(&mut self, name: &str) -> Result<()> {
        let chord = name.to_ascii_lowercase();
        let keys = chord
            .split('+')
            .take(6)
            .map(keysym)
            .collect::<Result<Vec<_>>>()?;
        if keys.len() > 5 {
            return Err("invalid_key");
        }
        for &code in &keys {
            self.edge(KEY, code, true);
        }
        for code in keys.into_iter().rev() {
            self.edge(KEY, code, false);
        }
        Ok(())
    }
    fn motion(&mut self, motion: Motion) -> Result<()> {
        let ms = motion.duration_ms.unwrap_or(0);
        if ms > 5000 {
            return Err("invalid_duration");
        }
        self.device |= 2;
        let (x, y) = (motion.dx.integer()?, motion.dy.integer()?);
        if motion.absolute {
            self.target = Some((x, y));
        }
        self.events.push(Event::Move(x, y, ms));
        Ok(())
    }
    fn validate(&self) -> Result<()> {
        let mut held = Vec::new();
        let mut delay = 0u64;
        for event in &self.events {
            match *event {
                Event::Edge(method, code, down) => {
                    let pos = held.iter().position(|k| *k == (method, code));
                    match (down, pos) {
                        (true, None) => held.push((method, code)),
                        (false, Some(i)) => {
                            held.remove(i);
                        }
                        _ => return Err("unbalanced_input"),
                    }
                }
                Event::Pause(ms) => delay = delay.saturating_add(ms),
                _ => {}
            }
        }
        if !held.is_empty() {
            return Err("unbalanced_input");
        }
        if delay > 5000 || self.device == 0 {
            return Err("invalid_sequence");
        }
        Ok(())
    }
    pub fn build(cmd: InputRequest) -> Result<Self> {
        let mut p = Self::default();
        match cmd {
            InputRequest::Keyboard(KeyboardCommand::Type { value, delay_ms }) => {
                if value.is_empty() || value.chars().count() > 256 {
                    return Err("invalid_text");
                }
                let delay = delay_ms.unwrap_or_default();
                if delay > 5000 {
                    return Err("invalid_duration");
                }
                p.literal = true;
                for (i, c) in value.chars().enumerate() {
                    if i > 0 && delay > 0 {
                        p.events.push(Event::Pause(delay));
                    }
                    let code = match c {
                        '\n' | '\r' => 0xff0d,
                        '\t' => 0xff09,
                        c if c.is_control() => return Err("invalid_text"),
                        c if c as u32 <= 255 => c as i32,
                        c => 0x01000000 | c as i32,
                    };
                    p.edge(KEY, code, true);
                    p.edge(KEY, code, false);
                }
            }
            InputRequest::Keyboard(KeyboardCommand::Key { chord }) => p.chord(&chord)?,
            InputRequest::Gesture { sequence } => {
                if sequence.0.len() > 128 {
                    return Err("invalid_sequence");
                }
                for step in sequence.0 {
                    match step {
                        Step::Key(s) => p.chord(&s)?,
                        Step::Down(s) => p.edge(KEY, keysym(&s.to_ascii_lowercase())?, true),
                        Step::Up(s) => p.edge(KEY, keysym(&s.to_ascii_lowercase())?, false),
                        Step::ButtonDown(s) => p.edge(BUTTON, button(&s)?, true),
                        Step::ButtonUp(s) => p.edge(BUTTON, button(&s)?, false),
                        Step::Wait(ms) => p.events.push(Event::Pause(ms)),
                        Step::Move([x, y]) => {
                            p.device |= 2;
                            p.events.push(Event::Move(x, y, 0));
                        }
                    }
                }
            }
            InputRequest::Pointer(PointerCommand::Click {
                button: name,
                count,
            }) => {
                let code = button(&name)?;
                let n = count.unwrap_or(1);
                if !(1..=4).contains(&n) {
                    return Err("invalid_count");
                }
                for i in 0..n {
                    if i > 0 {
                        p.events.push(Event::Pause(65))
                    }
                    p.edge(BUTTON, code, true);
                    p.edge(BUTTON, code, false);
                }
            }
            InputRequest::Pointer(PointerCommand::Move(m)) => p.motion(m)?,
            InputRequest::Pointer(PointerCommand::Drag {
                motion,
                button: name,
            }) => {
                let code = button(name.as_deref().unwrap_or("left"))?;
                p.edge(BUTTON, code, true);
                p.motion(motion)?;
                p.edge(BUTTON, code, false);
            }
            InputRequest::Pointer(PointerCommand::Scroll { steps, horizontal }) => {
                p.device = 2;
                p.events.push(Event::Scroll(horizontal.into(), steps));
            }
        }
        p.validate()?;
        Ok(p)
    }
}
