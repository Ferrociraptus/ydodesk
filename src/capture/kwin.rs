//! Capture one output-local logical rectangle with KWin ScreenShot2.
use crate::{
    Result,
    display::{self, DisplayOutput},
    vision,
};
use image::{Rgb, RgbImage};
use std::{collections::HashMap, os::fd::AsFd};
use tokio::{io::AsyncReadExt, net::UnixStream, task::spawn_blocking};
use zbus::{
    Connection, Proxy,
    zvariant::{Fd, OwnedValue, Value},
};

const SERVICE: &str = "org.kde.KWin.ScreenShot2";
const OBJECT_PATH: &str = "/org/kde/KWin/ScreenShot2";
const INVALID_BUFFER: &str = "invalid_buffer";
const MAX_EDGE: u32 = 8192;
const MAX_BYTES: usize = 192 * 1024 * 1024;
const PIXEL_BYTES: usize = 4;
type Metadata = HashMap<String, OwnedValue>;

pub(super) async fn grab(output: Option<&str>, region: Option<&str>) -> Result<RgbImage> {
    let displays = spawn_blocking(display::outputs)
        .await
        .map_err(|_| "wayland_failed")??;
    let area = CaptureArea::resolve(&displays.outputs, output, region)?;
    let (reader, writer) = UnixStream::pair().map_err(|_| "capture_failed")?;
    let metadata = request_capture(area, writer).await?;
    FrameLayout::validate(area, &metadata)?
        .read_image(reader)
        .await
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct CaptureArea {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
}

impl CaptureArea {
    fn resolve(
        outputs: &[DisplayOutput],
        name: Option<&str>,
        region: Option<&str>,
    ) -> Result<Self> {
        let mut matches = outputs
            .iter()
            .filter(|o| name.is_none() || o.name.as_deref() == name);
        let output = matches.next().ok_or("output_not_found")?;
        if matches.next().is_some() {
            return Err("ambiguous_output");
        }
        let [left, top] = output.logical_position.ok_or("layout_unavailable")?;
        let [width, height] = output
            .logical_size
            .filter(|s| s[0] > 0 && s[1] > 0)
            .ok_or("layout_unavailable")?;
        // Region coordinates are bounded by the positive i32 output dimensions.
        let [x, y, width, height] = vision::region(region, width as u32, height as u32)?;
        if width > MAX_EDGE
            || height > MAX_EDGE
            || width as usize * height as usize * PIXEL_BYTES > MAX_BYTES
        {
            return Err(INVALID_BUFFER);
        }
        Ok(Self {
            x: left.checked_add(x as i32).ok_or("layout_unavailable")?,
            y: top.checked_add(y as i32).ok_or("layout_unavailable")?,
            width,
            height,
        })
    }
}

// Owning the writer here ensures early EOF is visible if KWin sends a short frame.
async fn request_capture(area: CaptureArea, writer: UnixStream) -> Result<Metadata> {
    let bus = Connection::session().await.map_err(|_| "no_session_bus")?;
    let proxy = Proxy::new(&bus, SERVICE, OBJECT_PATH, SERVICE)
        .await
        .map_err(capture_error)?;
    let options = HashMap::from([("native-resolution", Value::from(false))]);
    let descriptor = Fd::from(writer.as_fd());
    let request = (area.x, area.y, area.width, area.height, options, descriptor);
    proxy
        .call("CaptureArea", &request)
        .await
        .map_err(capture_error)
}

fn capture_error(error: zbus::Error) -> &'static str {
    let zbus::Error::MethodError(name, ..) = error else {
        return "kwin_capture_unavailable";
    };
    match name.as_str().rsplit('.').next() {
        Some("NoAuthorized" | "NotAuthorized" | "AccessDenied" | "NoPermission") => {
            "permission_denied"
        }
        _ => "kwin_capture_unavailable",
    }
}

#[derive(Clone, Copy, Debug)]
enum PixelFormat {
    NativeArgb,
    RgbaBytes,
}

impl TryFrom<u32> for PixelFormat {
    type Error = &'static str;

    fn try_from(format: u32) -> Result<Self> {
        // QImage::Format values describe either native integer or byte order.
        match format {
            4..=6 => Ok(Self::NativeArgb),
            16..=18 => Ok(Self::RgbaBytes),
            _ => Err("unsupported_format"),
        }
    }
}

impl PixelFormat {
    fn rgb(self, bytes: [u8; 4]) -> Rgb<u8> {
        let [red, green, blue] = match self {
            Self::NativeArgb => {
                let [_, red, green, blue] = u32::from_ne_bytes(bytes).to_be_bytes();
                [red, green, blue]
            }
            Self::RgbaBytes => [bytes[0], bytes[1], bytes[2]],
        };
        Rgb([red, green, blue])
    }
}

#[derive(Debug)]
struct FrameLayout {
    width: u32,
    height: u32,
    stride: usize,
    format: PixelFormat,
}

impl FrameLayout {
    fn validate(area: CaptureArea, metadata: &Metadata) -> Result<Self> {
        let number = |key: &str| {
            metadata
                .get(key)
                .and_then(|v| u32::try_from(v).ok())
                .ok_or(INVALID_BUFFER)
        };
        let width = number("width")?;
        let height = number("height")?;
        let stride = number("stride")? as usize;
        if height == 0
            || width == 0
            || (width, height) != (area.width, area.height)
            || stride < width as usize * PIXEL_BYTES
            || stride > MAX_BYTES / height as usize
        {
            return Err(INVALID_BUFFER);
        }
        Ok(Self {
            width,
            height,
            stride,
            format: PixelFormat::try_from(number("format")?)?,
        })
    }

    async fn read_image(self, mut reader: UnixStream) -> Result<RgbImage> {
        let mut bytes = vec![0; self.stride * self.height as usize];
        reader
            .read_exact(&mut bytes)
            .await
            .map_err(|_| "capture_failed")?;
        spawn_blocking(move || self.decode(&bytes))
            .await
            .map_err(|_| "capture_failed")
    }

    fn decode(&self, bytes: &[u8]) -> RgbImage {
        let mut image = RgbImage::new(self.width, self.height);
        for (row, dest) in bytes.chunks_exact(self.stride).zip(image.rows_mut()) {
            for (source, pixel) in row.as_chunks::<PIXEL_BYTES>().0.iter().zip(dest) {
                *pixel = self.format.rgb(*source);
            }
        }
        image
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const AREA: CaptureArea = CaptureArea {
        x: 0,
        y: 0,
        width: 1,
        height: 2,
    };

    #[test]
    fn resolves_signed_coordinates_on_one_output() {
        let mut output = DisplayOutput {
            name: Some("primary".into()),
            logical_position: Some([-200, 30]),
            logical_size: Some([200, 100]),
            ..Default::default()
        };
        let outputs = [output.clone(), DisplayOutput::default()];
        assert_eq!(
            CaptureArea::resolve(&outputs, None, None),
            Err("ambiguous_output")
        );
        assert_eq!(
            CaptureArea::resolve(&outputs, Some("unknown"), None),
            Err("output_not_found")
        );
        assert_eq!(
            CaptureArea::resolve(&outputs, Some("primary"), Some("5,10,1,2")),
            Ok(CaptureArea {
                x: -195,
                y: 40,
                ..AREA
            })
        );
        assert_eq!(
            CaptureArea::resolve(&outputs, Some("primary"), Some("199,0,2,1")),
            Err("invalid_region")
        );
        output.logical_size = Some([9000, 10]);
        assert_eq!(
            CaptureArea::resolve(&[output], None, None),
            Err(INVALID_BUFFER)
        );
    }

    #[test]
    fn identifies_permission_errors() {
        let call = zbus::Message::method_call("/", "CaptureArea")
            .unwrap()
            .build(&())
            .unwrap();
        for (name, expected) in [
            (
                "org.freedesktop.DBus.Error.AccessDenied",
                "permission_denied",
            ),
            (
                "org.kde.KWin.ScreenShot2.Error.NoAuthorized",
                "permission_denied",
            ),
            (
                "org.freedesktop.DBus.Error.UnknownMethod",
                "kwin_capture_unavailable",
            ),
        ] {
            let reply = zbus::Message::error(&call.header(), name)
                .unwrap()
                .build(&"private")
                .unwrap();
            assert_eq!(capture_error(reply.into()), expected);
        }
    }
    #[test]
    fn rejects_inconsistent_metadata() {
        let mut meta = HashMap::from([
            ("width".to_owned(), 1u32.into()),
            ("height".to_owned(), 2u32.into()),
            ("stride".to_owned(), 4u32.into()),
            ("format".to_owned(), 4u32.into()),
        ]);
        for (key, value) in [
            ("width", 2u32),
            ("height", 1),
            ("stride", 1),
            ("stride", u32::MAX),
        ] {
            let mut bad = meta.clone();
            bad.insert(key.into(), value.into());
            assert_eq!(
                FrameLayout::validate(AREA, &bad).unwrap_err(),
                INVALID_BUFFER
            );
        }
        meta.remove("height");
        assert_eq!(
            FrameLayout::validate(AREA, &meta).unwrap_err(),
            INVALID_BUFFER
        );
    }

    #[test]
    fn formats_and_padding() {
        for (format, src) in [(16, [1, 2, 3, 255]), (4, 0xff010203u32.to_ne_bytes())] {
            let bytes = [src, [0; 4], src, [0; 4]].concat();
            let layout = FrameLayout {
                width: 1,
                height: 2,
                stride: 8,
                format: PixelFormat::try_from(format).unwrap(),
            };
            assert_eq!(layout.decode(&bytes).as_raw(), &[1, 2, 3, 1, 2, 3]);
        }
        assert!(PixelFormat::try_from(0).is_err());
    }

    #[tokio::test]
    async fn rejects_short_frames() {
        let (reader, writer) = UnixStream::pair().unwrap();
        drop(writer);
        let layout = FrameLayout {
            width: 1,
            height: 2,
            stride: 4,
            format: PixelFormat::NativeArgb,
        };
        assert_eq!(
            layout.read_image(reader).await.unwrap_err(),
            "capture_failed"
        );
    }
}
