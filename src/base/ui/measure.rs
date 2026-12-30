//! Corners and text sizes shared by the perch, dock, start menu and context menus.

use crate::gfx::Font;

/// Corner of a small button or of a tab.
pub const R_SMALL: f32 = 8.0;
/// Corner of a row, a field or a button with text.
pub const R_MEDIUM: f32 = 10.0;
/// Corner of a card.
pub const R_LARGE: f32 = 14.0;

/// Title of a page or panel.
pub const TITLE: Font = Font::new(150, 600);
/// Title of a section inside a page.
pub const HEADING: Font = Font::new(135, 600);
pub const STRONG: Font = Font::new(135, 600);
pub const NAME: Font = Font::new(130, 500);
pub const BODY: Font = Font::new(130, 400);
// Nothing that has to be read is smaller than the next three.
/// What is said about something, below its name or beside it.
pub const SMALL: Font = Font::new(120, 400);
/// The same where little stands: a number, an option.
pub const TINY: Font = Font::new(120, 500);
/// Name of a group, above its card.
pub const CAPTION: Font = Font::new(120, 600);
/// Text typed into a box.
pub const TYPED: Font = Font::new(140, 400);
