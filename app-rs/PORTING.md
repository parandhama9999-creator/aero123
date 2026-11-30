# Porting notes (Kotlin/Compose → Rust/Slint)

Rules learned while porting; follow them on every screen.

- **Wrapped text height rule** (Slint 1.18 measures wrapped text as one line otherwise and content overflows):
  give `height: self.preferred-height;` to every repeated (`for`) or conditional (`if`) layout root and to every
  HorizontalLayout that holds wrapped text; a Rectangle around a layout gets `height: inner.preferred-height;`.
  A repeated plain `Text` is measured correctly. Check each screen at full height with the screenshot tool.
- Scroll screens: `content-width: self.visible-width; content-height: page.preferred-height;` and the page layout
  `width: root.visible-width; height: self.preferred-height;` (a Flickable lays out at minimum height otherwise).
- Never bind `width: parent.width - …` inside a layout (binding loop); use the layout's padding.
- Do not name a property `color` on a component that inherits Rectangle (clashes with the deprecated alias).
- Rows of dropdowns/fields share width by stretch: the widgets have a small preferred width.
- Formatting: Kotlin `"$x"` on a Double = `fmt::d`, `"%.2f"` = `fmt::f(x, 2)`, `"%,.0f"` = `fmt::fg(x, 0)`, `"%,d"` = `fmt::gi`.
- Dropdown picks go through the shared Picker with a key `"<screen>.<field>"`; each screen's `on_pick` handles its keys.
- Screenshot check: `cargo run --example screenshot -- out.png <tab> <theme> [extra] [width] [height]`.

## Status
- Shell, intro, disclaimer, themes, fonts, zoom, picker, toast, saved state: done
- Sizing: done except the part drawing (2D/3D), material catalogue dialog, DXF / report export
