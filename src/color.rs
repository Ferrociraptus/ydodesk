use crate::{DesktopBackend, Result, accessibility::NumericDomain};

#[derive(Debug, clap::Args, serde::Deserialize, rmcp::schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
#[serde(deny_unknown_fields)]
pub(crate) struct Color {
    #[arg(long)]
    pub red: String,
    #[arg(long)]
    pub green: String,
    #[arg(long)]
    pub blue: String,
    /// Omit for read-only access.
    #[arg(long, value_name = "#RRGGBB")]
    pub set: Option<String>,
}

#[derive(serde::Serialize)]
pub(crate) struct ColorReceipt {
    hex: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    matched: Option<bool>,
}

fn channels(hex: &str) -> Result<[f64; 3]> {
    let digits = hex
        .strip_prefix('#')
        .filter(|s| s.len() == 6 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or("invalid_color")?;
    let [_, red, green, blue] = u32::from_str_radix(digits, 16)
        .map_err(|_| "invalid_color")?
        .to_be_bytes();
    Ok([red, green, blue].map(f64::from))
}

impl Color {
    pub async fn apply(self, backend: &DesktopBackend) -> Result<ColorReceipt> {
        let ids = [self.red, self.green, self.blue];
        let targets = self.set.as_deref().map(channels).transpose()?;
        let result = backend
            .channel_values(
                &ids,
                targets.as_ref().map(|rgb| rgb.as_slice()),
                NumericDomain::Rgb8,
            )
            .await?;
        let [red, green, blue] = result.values.as_slice() else {
            return Err("invalid_count");
        };
        Ok(ColorReceipt {
            hex: format!("#{:02X}{:02X}{:02X}", *red as u8, *green as u8, *blue as u8),
            matched: result.matched,
        })
    }
}
