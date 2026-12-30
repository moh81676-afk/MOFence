//! Rendering design tokens. Native Direct2D/Windows Composition renderer is the next milestone.
#[derive(Debug, Clone, Copy)]
pub struct GlassTheme {
    pub opacity: f32,
    pub corner_radius: f32,
    pub blur_radius: f32,
}
impl Default for GlassTheme {
    fn default() -> Self { Self { opacity: 0.82, corner_radius: 16.0, blur_radius: 22.0 } }
}

pub const BACKGROUND: (u8,u8,u8) = (12, 18, 34);
pub const ACCENT_BLUE: (u8,u8,u8) = (67, 150, 255);
pub const ACCENT_CYAN: (u8,u8,u8) = (72, 220, 235);
