//! Explicit screenshot selection. Native frames never fall back to another provider.
mod kwin;
use crate::{Result, input};
use image::RgbImage;
#[derive(serde::Serialize, Default)]
pub struct Screenshot {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub original_size: Option<[u32; 2]>,
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub backend: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub region: Option<[i64; 4]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_path: Option<String>,
}
use std::{
    io::{Read, Seek, Write},
    os::fd::AsFd,
    time::Duration,
};
use tokio::net::UnixStream;
use wayland_client::{
    Connection, Dispatch, EventQueue, QueueHandle, WEnum, delegate_noop,
    protocol::{
        wl_buffer::WlBuffer,
        wl_callback, wl_output, wl_registry,
        wl_shm::{Format, WlShm},
        wl_shm_pool::WlShmPool,
    },
};
use wayland_protocols::xdg::xdg_output::zv1::client::{
    zxdg_output_manager_v1::ZxdgOutputManagerV1 as Layout, zxdg_output_v1 as logical,
};
use wayland_protocols_wlr::screencopy::v1::client::{
    zwlr_screencopy_frame_v1 as frame,
    zwlr_screencopy_manager_v1::ZwlrScreencopyManagerV1 as Manager,
};

pub fn native() -> Result<bool> {
    match std::env::var("YDODESK_CAPTURE").as_deref() {
        Ok("wayland" | "x11" | "kwin") => Ok(true),
        Ok("portal") | Err(std::env::VarError::NotPresent) => Ok(false),
        _ => Err("invalid_capture_backend"),
    }
}

pub async fn save(
    output: Option<String>,
    region: Option<String>,
    max_edge: Option<u32>,
) -> Result<Screenshot> {
    if max_edge.is_some_and(|n| !(32..=4096).contains(&n)) {
        return Err("invalid_limit");
    }
    if !native()? {
        if output.is_some() || region.is_some() || max_edge.is_some() {
            return Err("native_capture_required");
        }
        return Ok(Screenshot {
            path: input::screenshot().await?,
            ..Default::default()
        });
    }
    let pixels = image(output.as_deref(), region.as_deref()).await?;
    let (w, h) = pixels.dimensions();
    let Some(edge) = max_edge.filter(|n| *n < w.max(h)) else {
        return persist(pixels).await;
    };
    let small = tokio::task::spawn_blocking(move || {
        let scale = |n: u32| ((n as u64 * edge as u64) / w.max(h) as u64).max(1) as u32;
        image::imageops::thumbnail(&pixels, scale(w), scale(h))
    })
    .await
    .map_err(|_| "capture_failed")?;
    let mut shot = persist(small).await?;
    shot.original_size = Some([w, h]);
    Ok(shot)
}

pub(crate) async fn persist(pixels: RgbImage) -> Result<Screenshot> {
    let (width, height) = pixels.dimensions();
    let file = tokio::task::spawn_blocking(move || {
        let dir = std::env::var_os("XDG_RUNTIME_DIR").ok_or("runtime_dir_unavailable")?;
        let mut file = tempfile::Builder::new()
            .prefix("ydodesk-")
            .suffix(".png")
            .tempfile_in(dir)
            .map_err(|_| "save_failed")?;
        let mut writer = std::io::BufWriter::new(file.as_file_mut());
        pixels
            .write_to(&mut writer, image::ImageFormat::Png)
            .map_err(|_| "save_failed")?;
        writer.flush().map_err(|_| "save_failed")?;
        drop(writer);
        Ok::<_, &'static str>(file)
    })
    .await
    .map_err(|_| "save_failed")??;
    input::check_unlocked().await?;
    let path = file.path().to_str().ok_or("save_failed")?.to_owned();
    file.keep().map_err(|_| "save_failed")?;
    let backend = match std::env::var("YDODESK_CAPTURE").as_deref() {
        Ok("x11") => "x11",
        Ok("kwin") => "kwin",
        _ => "wayland",
    };
    Ok(Screenshot {
        backend: Some(backend),
        path,
        width: Some(width),
        height: Some(height),
        ..Default::default()
    })
}

struct Monitor {
    handle: wl_output::WlOutput,
    name: Option<String>,
    size: Option<(u32, u32)>,
}
#[derive(Default)]
struct State {
    outputs: Vec<Monitor>,
    manager: Option<Manager>,
    shm: Option<WlShm>,
    layout: Option<Layout>,
    synced: bool,
    buffer: Option<(WEnum<Format>, u32, u32, u32)>,
    inverted: bool,
    ready: bool,
    failed: bool,
}
delegate_noop!(State: ignore Manager);
delegate_noop!(State: ignore Layout);
delegate_noop!(State: ignore WlBuffer);
delegate_noop!(State: ignore WlShm);
delegate_noop!(State: ignore WlShmPool);

impl Dispatch<wl_registry::WlRegistry, ()> for State {
    fn event(
        s: &mut Self,
        r: &wl_registry::WlRegistry,
        e: wl_registry::Event,
        _: &(),
        _: &Connection,
        q: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = e
        {
            match interface.as_str() {
                "wl_output" => s.outputs.push(Monitor {
                    handle: r.bind(name, version.min(4), q, s.outputs.len()),
                    name: None,
                    size: None,
                }),
                "wl_shm" => s.shm = Some(r.bind(name, 1, q, ())),
                "zxdg_output_manager_v1" => s.layout = Some(r.bind(name, version.min(3), q, ())),
                // v2 guarantees the shared-memory offer without DMA-BUF negotiation.
                "zwlr_screencopy_manager_v1" => {
                    s.manager = Some(r.bind(name, version.min(2), q, ()))
                }
                _ => (),
            }
        }
    }
}
impl Dispatch<wl_callback::WlCallback, ()> for State {
    fn event(
        s: &mut Self,
        _: &wl_callback::WlCallback,
        _: wl_callback::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        s.synced = true;
    }
}
impl Dispatch<wl_output::WlOutput, usize> for State {
    fn event(
        s: &mut Self,
        _: &wl_output::WlOutput,
        e: wl_output::Event,
        i: &usize,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_output::Event::Name { name } = e {
            s.outputs[*i].name = Some(name);
        }
    }
}
impl Dispatch<logical::ZxdgOutputV1, usize> for State {
    fn event(
        s: &mut Self,
        _: &logical::ZxdgOutputV1,
        e: logical::Event,
        i: &usize,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match e {
            logical::Event::Name { name } => s.outputs[*i].name = Some(name),
            logical::Event::LogicalSize { width, height } if width > 0 && height > 0 => {
                s.outputs[*i].size = Some((width as u32, height as u32))
            }
            _ => (),
        }
    }
}
impl Dispatch<frame::ZwlrScreencopyFrameV1, ()> for State {
    fn event(
        s: &mut Self,
        _: &frame::ZwlrScreencopyFrameV1,
        e: frame::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match e {
            frame::Event::Buffer {
                format,
                width,
                height,
                stride,
            } => s.buffer = Some((format, width, height, stride)),
            frame::Event::Flags {
                flags: WEnum::Value(flags),
            } => s.inverted = flags.contains(frame::Flags::YInvert),
            frame::Event::Ready { .. } => s.ready = true,
            frame::Event::Failed => s.failed = true,
            _ => (),
        }
    }
}

// One private connection, no blocking dispatch left behind on timeout.
async fn wait(
    fd: &UnixStream,
    queue: &mut EventQueue<State>,
    s: &mut State,
    done: fn(&State) -> bool,
) -> Result<()> {
    let bad = "wayland_failed";
    queue.flush().map_err(|_| bad)?;
    loop {
        queue.dispatch_pending(s).map_err(|_| bad)?;
        if s.failed {
            return Err("capture_failed");
        }
        if done(s) {
            return Ok(());
        }
        crate::display::read_events(fd, queue).await?;
    }
}

pub async fn image(output: Option<&str>, region: Option<&str>) -> Result<RgbImage> {
    input::check_unlocked().await?;
    if std::env::var("YDODESK_CAPTURE").as_deref() == Ok("kwin") {
        let frame =
            tokio::time::timeout(Duration::from_secs(8), Box::pin(kwin::grab(output, region)))
                .await
                .map_err(|_| "capture_timeout")??;
        input::check_unlocked().await?;
        return Ok(frame);
    }
    if std::env::var("YDODESK_CAPTURE").as_deref() == Ok("x11") {
        if output.is_some_and(|s| s != "root") {
            return Err("unknown_output");
        }
        let region = region.map(str::to_owned);
        let frame = tokio::task::spawn_blocking(move || {
            crate::x11::X11DisplayConnection::open()?.capture(region.as_deref())
        })
        .await
        .map_err(|_| crate::x11::BAD)??;
        input::check_unlocked().await?;
        return Ok(frame);
    }
    let rgb = tokio::time::timeout(Duration::from_secs(8), grab(output, region))
        .await
        .map_err(|_| "capture_timeout")??;
    input::check_unlocked().await?;
    Ok(rgb)
}

async fn grab(output: Option<&str>, region: Option<&str>) -> Result<RgbImage> {
    let conn = Connection::connect_to_env().map_err(|_| "wayland_unavailable")?;
    let fd = crate::display::ready_socket(&conn)?;
    let mut queue = conn.new_event_queue();
    let q = queue.handle();
    let mut s = State::default();
    conn.display().get_registry(&q, ());
    conn.display().sync(&q, ());
    wait(&fd, &mut queue, &mut s, |s| s.synced).await?;
    let manager = s.manager.take().ok_or("screencopy_unavailable")?;
    let shm = s.shm.take().ok_or("shm_unavailable")?;
    if let Some(layout) = s.layout.take() {
        for (i, m) in s.outputs.iter().enumerate() {
            layout.get_xdg_output(&m.handle, &q, i);
        }
    }
    s.synced = false;
    conn.display().sync(&q, ());
    wait(&fd, &mut queue, &mut s, |s| s.synced).await?;
    let mut matches = s
        .outputs
        .iter()
        .filter(|m| output.is_none() || m.name.as_deref() == output);
    let monitor = matches.next().ok_or("output_not_found")?;
    if matches.next().is_some() {
        return Err("ambiguous_output");
    }
    input::check_unlocked().await?;
    let frame = if region.is_some() {
        let (w, h) = monitor.size.ok_or("layout_unavailable")?;
        let [x, y, a, b] = crate::vision::region(region, w, h)?;
        manager.capture_output_region(
            0,
            &monitor.handle,
            x as i32,
            y as i32,
            a as i32,
            b as i32,
            &q,
            (),
        )
    } else {
        manager.capture_output(0, &monitor.handle, &q, ())
    };
    wait(&fd, &mut queue, &mut s, |s| s.buffer.is_some()).await?;
    let (format, w, h, stride) = s.buffer.take().ok_or("capture_failed")?;
    let WEnum::Value(format) = format else {
        return Err("unsupported_format");
    };
    let bgr = match format {
        Format::Xrgb8888 | Format::Argb8888 => true,
        Format::Xbgr8888 | Format::Abgr8888 => false,
        _ => return Err("unsupported_format"),
    };
    let size = u64::from(stride) * u64::from(h);
    if !(1..=8192).contains(&w)
        || !(1..=8192).contains(&h)
        || stride < w * 4
        || size > 192 * 1024 * 1024
    {
        return Err("invalid_buffer");
    }
    let mut file = tempfile::tempfile().map_err(|_| "shm_unavailable")?;
    file.set_len(size).map_err(|_| "shm_unavailable")?;
    let pool = shm.create_pool(file.as_fd(), size as i32, &q, ());
    let buffer = pool.create_buffer(0, w as i32, h as i32, stride as i32, format, &q, ());
    frame.copy(&buffer);
    wait(&fd, &mut queue, &mut s, |s| s.ready).await?;
    let inverted = s.inverted;
    tokio::task::spawn_blocking(move || {
        file.rewind().map_err(|_| "capture_failed")?;
        let mut image = RgbImage::new(w, h);
        let mut row = vec![0u8; stride as usize];
        for y in 0..h {
            file.read_exact(&mut row).map_err(|_| "capture_failed")?;
            let dest = if inverted { h - 1 - y } else { y };
            let start = (dest * w * 3) as usize;
            let line = &mut image.as_mut()[start..start + w as usize * 3];
            for (pixel, &src) in line
                .as_chunks_mut::<3>()
                .0
                .iter_mut()
                .zip(row.as_chunks::<4>().0)
            {
                let [r, g, b, _] = u32::from_ne_bytes(src).to_le_bytes();
                *pixel = if bgr { [b, g, r] } else { [r, g, b] };
            }
        }
        Ok(image)
    })
    .await
    .map_err(|_| "capture_failed")?
}
