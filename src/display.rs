use crate::Result;
use std::os::fd::AsFd;
use tokio::{io::Interest, net::UnixStream};

pub fn ready_socket(conn: &Connection) -> Result<UnixStream> {
    // Register a duplicate for readiness only. libwayland owns all message I/O.
    let socket = conn
        .as_fd()
        .try_clone_to_owned()
        .map_err(|_| "wayland_failed")?;
    let socket = std::os::unix::net::UnixStream::from(socket);
    socket.set_nonblocking(true).map_err(|_| "wayland_failed")?;
    UnixStream::from_std(socket).map_err(|_| "wayland_failed")
}
pub async fn read_events<S>(fd: &UnixStream, queue: &wayland_client::EventQueue<S>) -> Result<()> {
    let bad = "wayland_failed";
    if let Some(read) = queue.prepare_read() {
        fd.readable().await.map_err(|_| bad)?;
        match fd.try_io(Interest::READABLE, || {
            read.read().map_err(|e| match e {
                wayland_backend::client::WaylandError::Io(e) => e,
                e => std::io::Error::other(e),
            })
        }) {
            Ok(_) => (),
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => (),
            Err(_) => return Err(bad),
        }
    }
    Ok(())
}
use serde::Serialize;

#[derive(Default, Clone, PartialEq, Debug, Serialize)]
pub struct DisplayOutput {
    pub scale: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub logical_position: Option<[i32; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub logical_size: Option<[i32; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pixels: Option<[i32; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refresh_mhz: Option<i32>,
}

#[derive(Serialize)]
pub struct DisplayInventory {
    pub outputs: Vec<DisplayOutput>,
    #[serde(flatten)]
    pub provider: DisplayProvider,
}
#[derive(Serialize)]
#[serde(untagged)]
pub enum DisplayProvider {
    X11 {
        backend: &'static str,
    },
    Wayland {
        ext_foreign_toplevel_list: bool,
        wayland_capture: WaylandCapture,
        wayland_input: WaylandInput,
    },
}
#[derive(Serialize)]
pub struct WaylandCapture {
    screencopy: u32,
}
#[derive(Serialize)]
pub struct WaylandInput {
    virtual_keyboard: u32,
    virtual_pointer: u32,
    xdg_output: u32,
}
use wayland_client::{
    Connection, Dispatch, QueueHandle, WEnum,
    protocol::{wl_output, wl_registry},
};

use wayland_protocols::xdg::xdg_output::zv1::client::{
    zxdg_output_manager_v1::ZxdgOutputManagerV1 as Layout, zxdg_output_v1 as logical,
};

#[derive(Default)]
struct Display {
    outputs: Vec<DisplayOutput>,
    handles: Vec<wl_output::WlOutput>,
    layout: Option<Layout>,
    toplevel_list: bool,
    keyboard: u32,
    pointer: u32,
    logical: u32,
    screencopy: u32,
}

impl Dispatch<wl_registry::WlRegistry, ()> for Display {
    fn event(
        state: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        queue: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = event
        {
            match interface.as_str() {
                "wl_output" => {
                    let index = state.outputs.len();
                    state.outputs.push(DisplayOutput {
                        scale: 1,
                        ..Default::default()
                    });
                    state
                        .handles
                        .push(registry.bind(name, version.min(4), queue, index));
                }
                "ext_foreign_toplevel_list_v1" => state.toplevel_list = true,
                "zwp_virtual_keyboard_manager_v1" => state.keyboard = version,
                "zwlr_virtual_pointer_manager_v1" => state.pointer = version,
                "zxdg_output_manager_v1" => {
                    state.logical = version;
                    state.layout = Some(registry.bind(name, version.min(3), queue, ()));
                }
                "zwlr_screencopy_manager_v1" => state.screencopy = version,
                _ => {}
            }
        }
    }
}

impl Dispatch<wl_output::WlOutput, usize> for Display {
    fn event(
        state: &mut Self,
        _: &wl_output::WlOutput,
        event: wl_output::Event,
        index: &usize,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let output = &mut state.outputs[*index];
        match event {
            wl_output::Event::Name { name } => output.name = Some(name),
            wl_output::Event::Scale { factor } => output.scale = factor,
            wl_output::Event::Mode {
                flags: WEnum::Value(flags),
                width,
                height,
                refresh,
            } if flags.contains(wl_output::Mode::Current) => {
                output.pixels = Some([width, height]);
                output.refresh_mhz = Some(refresh);
            }
            _ => {}
        }
    }
}

wayland_client::delegate_noop!(Display: ignore Layout);

impl Dispatch<logical::ZxdgOutputV1, usize> for Display {
    fn event(
        state: &mut Self,
        _: &logical::ZxdgOutputV1,
        event: logical::Event,
        index: &usize,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let output = &mut state.outputs[*index];
        match event {
            logical::Event::Name { name } => output.name = Some(name),
            logical::Event::LogicalPosition { x, y } => output.logical_position = Some([x, y]),
            logical::Event::LogicalSize { width, height } if width > 0 && height > 0 => {
                output.logical_size = Some([width, height]);
            }
            _ => {}
        }
    }
}

pub fn outputs() -> Result<DisplayInventory> {
    if crate::x11::local() {
        return Ok(crate::x11::X11DisplayConnection::open()?.outputs());
    }
    let conn = Connection::connect_to_env().map_err(|_| "wayland_unavailable")?;
    let mut queue = conn.new_event_queue();
    conn.display().get_registry(&queue.handle(), ());
    let mut state = Display::default();
    // The first sync discovers globals. The second delivers the bound outputs' initial state.
    queue.roundtrip(&mut state).map_err(|_| "wayland_failed")?;
    if let Some(layout) = &state.layout {
        for (index, handle) in state.handles.iter().enumerate() {
            layout.get_xdg_output(handle, &queue.handle(), index);
        }
    }
    queue.roundtrip(&mut state).map_err(|_| "wayland_failed")?;
    Ok(DisplayInventory {
        outputs: state.outputs,
        provider: DisplayProvider::Wayland {
            ext_foreign_toplevel_list: state.toplevel_list,
            wayland_capture: WaylandCapture {
                screencopy: state.screencopy,
            },
            wayland_input: WaylandInput {
                virtual_keyboard: state.keyboard,
                virtual_pointer: state.pointer,
                xdg_output: state.logical,
            },
        },
    })
}
