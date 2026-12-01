//! Elevation. the reference design draws no shadows: depth comes from tonal surfaces (`surface_container*`) and
//! from panels on the black desktop window. These are Material's tonal levels in dp, for components
//! that take one (menus, dialogs, sheets); a frontend maps them to a `surface_container*` role, never
//! to a drop shadow.

pub const LEVEL0: f32 = 0.0;
pub const LEVEL1: f32 = 1.0;
pub const LEVEL2: f32 = 3.0;
pub const LEVEL3: f32 = 6.0;
pub const LEVEL4: f32 = 8.0;
pub const LEVEL5: f32 = 12.0;
