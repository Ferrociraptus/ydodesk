//! Local X sessions only. Never use an XWayland subset as a desktop.
use crate::display::{DisplayInventory, DisplayOutput, DisplayProvider};
use crate::{Result, vision};
use x11rb::{connection::Connection, protocol::xproto::*, rust_connection::RustConnection};

pub const BAD: &str = "x11_unavailable";
pub fn local() -> bool {
    std::env::var("XDG_SESSION_TYPE").as_deref() == Ok("x11")
        && std::env::var("DISPLAY").is_ok_and(|s| s.starts_with(':'))
        && std::env::var_os("WAYLAND_DISPLAY").is_none()
        && std::env::var_os("WAYLAND_SOCKET").is_none()
        && std::env::var_os("SSH_CONNECTION").is_none()
}

pub struct X11DisplayConnection {
    pub bus: RustConnection,
    pub root: Window,
    width: u32,
    height: u32,
    visual: Visualid,
}

impl X11DisplayConnection {
    pub fn open() -> Result<Self> {
        if !local() {
            return Err(BAD);
        }
        let (bus, index) = x11rb::connect(None).map_err(|_| BAD)?;
        if bus
            .query_extension(b"XWAYLAND")
            .map_err(|_| BAD)?
            .reply()
            .map_err(|_| BAD)?
            .present
        {
            return Err(BAD);
        }
        let s = &bus.setup().roots[index];
        Ok(Self {
            root: s.root,
            width: s.width_in_pixels.into(),
            height: s.height_in_pixels.into(),
            visual: s.root_visual,
            bus,
        })
    }
    pub fn pointer(&self) -> Result<(i32, i32)> {
        let p = self
            .bus
            .query_pointer(self.root)
            .map_err(|_| BAD)?
            .reply()
            .map_err(|_| BAD)?;
        Ok((p.root_x.into(), p.root_y.into()))
    }
    pub fn outputs(&self) -> DisplayInventory {
        DisplayInventory {
            provider: DisplayProvider::X11 { backend: "x11" },
            outputs: vec![DisplayOutput {
                name: Some("root".into()),
                logical_position: Some([0, 0]),
                logical_size: Some([self.width as i32, self.height as i32]),
                scale: 1,
                ..Default::default()
            }],
        }
    }
    pub fn capture(&self, region: Option<&str>) -> Result<image::RgbImage> {
        let [x, y, w, h] = vision::region(region, self.width, self.height)?;
        let setup = self.bus.setup();
        let rgb = setup
            .roots
            .iter()
            .flat_map(|s| &s.allowed_depths)
            .flat_map(|d| &d.visuals)
            .any(|v| {
                v.visual_id == self.visual
                    && (v.red_mask, v.green_mask, v.blue_mask) == (0xff0000, 0xff00, 0xff)
            });
        if !rgb
            || setup.image_byte_order != ImageOrder::LSB_FIRST
            || w > 8192
            || h > 8192
            || w * h > 32_000_000
        {
            return Err("unsupported_format");
        }
        let response = self
            .bus
            .get_image(
                ImageFormat::Z_PIXMAP,
                self.root,
                x.try_into().map_err(|_| "invalid_region")?,
                y.try_into().map_err(|_| "invalid_region")?,
                w as u16,
                h as u16,
                u32::MAX,
            )
            .map_err(|_| BAD)?
            .reply()
            .map_err(|_| BAD)?;
        if response.data.len() != (w * h * 4) as usize
            || !setup
                .pixmap_formats
                .iter()
                .any(|f| f.depth == response.depth && f.bits_per_pixel == 32)
        {
            return Err("unsupported_format");
        }
        Ok(image::RgbImage::from_fn(w, h, |x, y| {
            let i = ((y * w + x) * 4) as usize;
            image::Rgb([response.data[i + 2], response.data[i + 1], response.data[i]])
        }))
    }
}
