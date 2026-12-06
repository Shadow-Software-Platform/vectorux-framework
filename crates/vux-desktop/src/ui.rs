//! Pure-Vector Desktop UI Renderer (`ui.rs`) — KDE Plasma / Windows 11 Replacement Shell.
//!
//! Renders every desktop element using `VectorCanvas` (analytical SDFs + runtime-evaluated
//! `vux-font` glyphs, `0 B` hardware Z-buffer, `0` OS fonts, `0` raster assets) and registers
//! exact `HitRect -> HitAction` mappings in back-to-front painter's order.

use std::path::PathBuf;

use vux_html::month_calendar_grid;

use crate::apps::{
    AppInstance, DrawTool, StudioState, VectorShape, default_home_dir, format_size,
};
use crate::browser::{InlineSpan, PageElement, SvgDrawOp};
use crate::compositor::{VectorCanvas, VectorIcon};
use crate::theme::{Rgba8, ThemeKind, ThemePalette};
use crate::wm::{AppKind, DesktopState, HitAction, HitRect, VectorWindow, WorkspaceId};

/// Renders the entire VectorUX OS 2.0 Desktop (excluding hardware-smooth cursor overlay)
/// and populates `state.hit_zones` in exact painter's order.
pub fn render_desktop(state: &mut DesktopState, canvas: &mut VectorCanvas) {
    canvas.resize(state.width, state.height);
    canvas.begin_frame(state.wireframe);
    state.hit_zones.clear();

    let pal = ThemePalette::for_theme(state.theme, state.wireframe);
    let w = state.width as f32;
    let h = state.height as f32;
    let work_h = h - DesktopState::TASKBAR_H;

    // 1. Dynamic OKLCH Aurora Wallpaper + Vector Coordinate Lattice
    canvas.draw_wallpaper(
        pal.wall_top,
        pal.wall_bottom,
        pal.wall_glow,
        pal.wall_grid,
        state.show_grid,
    );

    // 2. Desktop Icons column (left edge, clickable / double-clickable)
    render_desktop_icons(state, canvas, &pal, work_h);

    // 3. Snap Zone preview overlay (when dragging window to left/right/top edge)
    if let Some(snap) = state.snap_preview {
        canvas.draw_rounded_rect(
            snap.x + 6.0,
            snap.y + 6.0,
            snap.w - 12.0,
            snap.h - 12.0,
            10.0,
            pal.accent.with_alpha(48),
            pal.accent,
            2.0,
            None,
        );
    }

    // 4. Pure-Vector Windows (Painter's back-to-front Z order, 0 B Z-buffer)
    let focused_id = state.focused_window_id();
    let active_ws = state.active_workspace;
    let win_count = state.windows.len();
    for i in 0..win_count {
        let win = state.windows[i].clone();
        if win.workspace != active_ws || win.minimized {
            continue;
        }
        let is_focused = Some(win.id) == focused_id;
        render_window(state, &win, is_focused, canvas, &pal);
    }

    // 5. Windows 11 / KDE Plasma Bottom Taskbar & System Tray
    render_taskbar(state, canvas, &pal, w, h);

    // 6. Overlays: Start Menu, Calendar Popup, Right-Click Context Menu, Alt+Tab, Toasts
    if state.start_menu_open {
        render_start_menu(state, canvas, &pal, h);
    }
    if state.calendar_open {
        render_calendar_popup(state, canvas, &pal, w, h);
    }
    if let Some((mx, my)) = state.context_menu {
        render_context_menu(state, canvas, &pal, mx, my);
    }
    if state.alt_tab_open {
        render_alt_tab(state, canvas, &pal, w, h);
    }
    render_toasts(state, canvas, &pal, w, h);
}

fn push_hit(state: &mut DesktopState, x: f32, y: f32, w: f32, h: f32, action: HitAction) {
    state.hit_zones.push((HitRect::new(x, y, w, h), action));
}

fn render_desktop_icons(
    state: &mut DesktopState,
    canvas: &mut VectorCanvas,
    pal: &ThemePalette,
    work_h: f32,
) {
    let mut x = 14.0f32;
    let mut y = 16.0f32;
    let tile_w = 82.0f32;
    let tile_h = 74.0f32;
    for kind in AppKind::ALL {
        if y + tile_h > work_h - 8.0 {
            y = 16.0;
            x += tile_w + 10.0;
        }
        let selected = state.selected_desktop_icon == Some(kind);
        let hovered = HitRect::new(x, y, tile_w, tile_h).contains(state.cursor_x, state.cursor_y);
        if selected || hovered {
            canvas.draw_rounded_rect(
                x,
                y,
                tile_w,
                tile_h,
                8.0,
                if selected {
                    pal.accent_soft
                } else {
                    pal.surface_hover.with_alpha(130)
                },
                if selected { pal.accent } else { pal.border },
                1.2,
                None,
            );
        }
        // Icon badge
        canvas.draw_rounded_rect(
            x + 21.0,
            y + 8.0,
            40.0,
            38.0,
            10.0,
            pal.surface.with_alpha(220),
            pal.accent.with_alpha(150),
            1.2,
            None,
        );
        canvas.draw_icon(kind.icon(), x + 41.0, y + 27.0, 20.0, pal.accent);
        let lbl = kind.short_label();
        let tw = canvas.measure_text(lbl, 11.5);
        canvas.draw_text(
            lbl,
            x + ((tile_w - tw) * 0.5).max(4.0),
            y + 62.0,
            11.5,
            500,
            pal.text,
        );
        push_hit(state, x, y, tile_w, tile_h, HitAction::DesktopIcon(kind));
        y += tile_h + 8.0;
    }
}

fn render_window(
    state: &mut DesktopState,
    win: &VectorWindow,
    is_focused: bool,
    canvas: &mut VectorCanvas,
    pal: &ThemePalette,
) {
    let radius = if win.maximized { 0.0 } else { 10.0 };
    let border = if is_focused {
        pal.border_active
    } else {
        pal.border
    };
    let title_bg = if is_focused {
        pal.titlebar_active
    } else {
        pal.titlebar_inactive
    };

    // Window frame + analytical elevation shadow
    canvas.draw_rounded_rect(
        win.x,
        win.y,
        win.w,
        win.h,
        radius,
        pal.surface,
        border,
        if is_focused { 1.6 } else { 1.1 },
        if win.maximized { None } else { Some(pal.shadow) },
    );
    push_hit(state, win.x, win.y, win.w, win.h, HitAction::WindowBody(win.id));

    // Titlebar
    let th = DesktopState::TITLEBAR_H;
    canvas.draw_rounded_rect(
        win.x + 1.0,
        win.y + 1.0,
        win.w - 2.0,
        th,
        if win.maximized { 0.0 } else { 9.0 },
        title_bg,
        Rgba8::TRANSPARENT,
        0.0,
        None,
    );
    canvas.fill_rect_fast(win.x + 1.0, win.y + th, win.w - 2.0, 1.0, pal.border);

    // Title icon + text
    canvas.draw_icon(
        win.kind.icon(),
        win.x + 18.0,
        win.y + th * 0.5 + 1.0,
        15.0,
        if is_focused { pal.accent } else { pal.text_muted },
    );
    canvas.draw_text_clipped(
        &win.title,
        win.x + 34.0,
        win.y + 21.0,
        win.w - 135.0,
        12.5,
        600,
        if is_focused { pal.text } else { pal.text_muted },
    );

    // Drag region on titlebar (excluding control buttons)
    push_hit(
        state,
        win.x,
        win.y,
        (win.w - 96.0).max(40.0),
        th,
        HitAction::WindowTitleDrag(win.id),
    );

    // Titlebar buttons: Minimize, Maximize, Close
    let btn_y = win.y + 5.0;
    let btn_s = 22.0;
    let close_x = win.x + win.w - 28.0;
    let max_x = close_x - 26.0;
    let min_x = max_x - 26.0;

    draw_title_btn(
        state,
        canvas,
        min_x,
        btn_y,
        btn_s,
        VectorIcon::Minimize,
        pal.surface_hover,
        pal.text,
        HitAction::WindowMinimize(win.id),
    );
    draw_title_btn(
        state,
        canvas,
        max_x,
        btn_y,
        btn_s,
        VectorIcon::Maximize,
        pal.surface_hover,
        pal.text,
        HitAction::WindowMaximize(win.id),
    );
    draw_title_btn(
        state,
        canvas,
        close_x,
        btn_y,
        btn_s,
        VectorIcon::Close,
        pal.danger,
        pal.text,
        HitAction::WindowClose(win.id),
    );

    // Clipped client area
    let cx = win.x + 2.0;
    let cy = win.y + th + 2.0;
    let cw = (win.w - 4.0).max(20.0);
    let ch = (win.h - th - 4.0).max(20.0);
    canvas.push_clip(cx, cy, cw, ch);

    match &win.app {
        AppInstance::Terminal(term) => render_terminal(term, is_focused, cx, cy, cw, ch, canvas, pal),
        AppInstance::Files(files) => render_files(state, win.id, files, cx, cy, cw, ch, canvas, pal),
        AppInstance::Editor(ed) => {
            render_editor(state, win.id, ed, is_focused, cx, cy, cw, ch, canvas, pal)
        }
        AppInstance::Browser(br) => render_browser(state, win.id, br, cx, cy, cw, ch, canvas, pal),
        AppInstance::SysMon(sm) => render_sysmon(state, win.id, sm, cx, cy, cw, ch, canvas, pal),
        AppInstance::Calc(calc) => render_calc(state, win.id, calc, cx, cy, cw, ch, canvas, pal),
        AppInstance::Studio(st) => render_studio(state, win.id, st, cx, cy, cw, ch, canvas, pal),
        AppInstance::Settings(set) => {
            render_settings(state, win.id, set, cx, cy, cw, ch, canvas, pal)
        }
    }

    canvas.pop_clip();

    // Bottom-right analytical resize grip
    if !win.maximized {
        let gx = win.x + win.w - 14.0;
        let gy = win.y + win.h - 14.0;
        canvas.draw_line(gx + 3.0, gy + 11.0, gx + 11.0, gy + 3.0, 1.3, pal.text_muted);
        canvas.draw_line(gx + 7.0, gy + 11.0, gx + 11.0, gy + 7.0, 1.3, pal.text_muted);
        push_hit(state, gx - 4.0, gy - 4.0, 18.0, 18.0, HitAction::WindowResize(win.id));
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_title_btn(
    state: &mut DesktopState,
    canvas: &mut VectorCanvas,
    x: f32,
    y: f32,
    s: f32,
    icon: VectorIcon,
    hover_bg: Rgba8,
    fg: Rgba8,
    action: HitAction,
) {
    let hovered = HitRect::new(x, y, s, s).contains(state.cursor_x, state.cursor_y);
    if hovered {
        canvas.draw_rounded_rect(x, y, s, s, 6.0, hover_bg, Rgba8::TRANSPARENT, 0.0, None);
    }
    canvas.draw_icon(icon, x + s * 0.5, y + s * 0.5, 11.0, fg);
    push_hit(state, x, y, s, s, action);
}

#[allow(clippy::too_many_arguments)]
fn draw_button(
    state: &mut DesktopState,
    canvas: &mut VectorCanvas,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    label: &str,
    active: bool,
    pal: &ThemePalette,
    action: HitAction,
) {
    let hovered = HitRect::new(x, y, w, h).contains(state.cursor_x, state.cursor_y);
    let fill = if active {
        pal.accent_soft
    } else if hovered {
        pal.surface_hover
    } else {
        pal.surface_alt
    };
    let border = if active || hovered {
        pal.accent
    } else {
        pal.border
    };
    canvas.draw_rounded_rect(x, y, w, h, 6.0, fill, border, 1.1, None);
    let tw = canvas.measure_text(label, 11.5);
    canvas.draw_text_clipped(
        label,
        x + ((w - tw) * 0.5).max(6.0),
        y + h * 0.5 + 4.5,
        w - 10.0,
        11.5,
        500,
        pal.text,
    );
    push_hit(state, x, y, w, h, action);
}

// ============================================================================
// APP RENDERERS
// ============================================================================

#[allow(clippy::too_many_arguments)]
fn render_terminal(
    term: &crate::apps::TerminalState,
    is_focused: bool,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    canvas: &mut VectorCanvas,
    pal: &ThemePalette,
) {
    canvas.fill_rect_fast(x, y, w, h, pal.surface_alt);
    let line_h = 18.0f32;
    let visible_rows = ((h - 20.0) / line_h).floor().max(1.0) as usize;
    let prompt_line = format!("{}{}", term.prompt(), term.input);
    let total_lines = term.lines.len() + 1;
    let end = total_lines.saturating_sub(term.scroll_from_bottom);
    let start = end.saturating_sub(visible_rows);

    let mut ly = y + 20.0;
    for idx in start..end {
        if idx < term.lines.len() {
            let line = &term.lines[idx];
            let col = if line.starts_with("vux@") {
                pal.accent
            } else if line.contains("error") || line.contains("ERR") {
                pal.danger
            } else {
                pal.text
            };
            canvas.draw_text_clipped(line, x + 10.0, ly, w - 20.0, 12.0, 500, col);
        } else {
            // Live interactive prompt line + analytical caret
            canvas.draw_text_clipped(&prompt_line, x + 10.0, ly, w - 24.0, 12.0, 600, pal.success);
            if is_focused {
                let prefix_chars = term.prompt().chars().count() + term.cursor_col;
                let prefix: String = prompt_line.chars().take(prefix_chars).collect();
                let cx = x + 10.0 + canvas.measure_text(&prefix, 12.0);
                canvas.fill_rect_fast(cx, ly - 12.0, 7.0, 14.0, pal.accent);
            }
        }
        ly += line_h;
    }
}

#[allow(clippy::too_many_arguments)]
fn render_files(
    state: &mut DesktopState,
    win_id: crate::wm::WindowId,
    files: &crate::apps::FilesState,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    canvas: &mut VectorCanvas,
    pal: &ThemePalette,
) {
    // Toolbar
    let tb_h = 34.0;
    canvas.fill_rect_fast(x, y, w, tb_h, pal.surface_alt);
    canvas.fill_rect_fast(x, y + tb_h, w, 1.0, pal.border);
    draw_button(state, canvas, x + 6.0, y + 4.0, 44.0, 26.0, "Up", false, pal, HitAction::FilesUp(win_id));
    draw_button(state, canvas, x + 54.0, y + 4.0, 56.0, 26.0, "Reload", false, pal, HitAction::FilesRefresh(win_id));
    draw_button(state, canvas, x + 114.0, y + 4.0, 58.0, 26.0, "+File", false, pal, HitAction::FilesNewFile(win_id));
    draw_button(state, canvas, x + 176.0, y + 4.0, 52.0, 26.0, "+Dir", false, pal, HitAction::FilesNewFolder(win_id));
    draw_button(state, canvas, x + 232.0, y + 4.0, 46.0, 26.0, "Del", false, pal, HitAction::FilesDelete(win_id));

    // Path pill
    let px = x + 284.0;
    let pw = (w - 292.0).max(60.0);
    canvas.draw_rounded_rect(px, y + 4.0, pw, 26.0, 6.0, pal.surface, pal.border, 1.0, None);
    let path_str = files.current_dir.display().to_string();
    canvas.draw_text_clipped(&path_str, px + 8.0, y + 21.0, pw - 14.0, 11.0, 500, pal.text);

    // Left sidebar (Quick Places)
    let sb_w = 112.0;
    let body_y = y + tb_h + 1.0;
    let body_h = (h - tb_h - 24.0).max(40.0);
    canvas.fill_rect_fast(x, body_y, sb_w, body_h, pal.surface_alt);
    canvas.fill_rect_fast(x + sb_w, body_y, 1.0, body_h, pal.border);

    let home = default_home_dir();
    let places: [(&str, PathBuf); 5] = [
        ("Home", home.clone()),
        ("Documents", home.join("Documents")),
        ("VectorUX", PathBuf::from("/usr/share/vectorux")),
        ("Etc", PathBuf::from("/etc")),
        ("Root /", PathBuf::from("/")),
    ];
    for (idx, (lbl, dir)) in places.into_iter().enumerate() {
        let py = body_y + 8.0 + (idx as f32) * 30.0;
        let active = files.current_dir == dir;
        draw_button(
            state,
            canvas,
            x + 6.0,
            py,
            sb_w - 12.0,
            25.0,
            lbl,
            active,
            pal,
            HitAction::FilesPlace(win_id, dir),
        );
    }

    // File list
    let lx = x + sb_w + 6.0;
    let lw = (w - sb_w - 12.0).max(80.0);
    let row_h = 24.0;
    let vis_rows = (body_h / row_h).floor().max(1.0) as usize;
    for (v_idx, idx) in (files.scroll..(files.scroll + vis_rows).min(files.entries.len())).enumerate() {
        let item = &files.entries[idx];
        let ry = body_y + 4.0 + (v_idx as f32) * row_h;
        let sel = files.selected == Some(idx);
        if sel {
            canvas.draw_rounded_rect(lx, ry, lw, row_h - 2.0, 5.0, pal.accent_soft, pal.accent, 1.0, None);
        }
        canvas.draw_icon(
            if item.is_dir {
                VectorIcon::Folder
            } else {
                VectorIcon::FileDoc
            },
            lx + 12.0,
            ry + 11.0,
            13.0,
            if item.is_dir { pal.warning } else { pal.accent },
        );
        canvas.draw_text_clipped(
            &item.name,
            lx + 26.0,
            ry + 15.0,
            (lw - 95.0).max(40.0),
            11.5,
            500,
            pal.text,
        );
        let sz = if item.is_dir {
            "DIR".to_string()
        } else {
            format_size(item.size_bytes)
        };
        canvas.draw_text(&sz, lx + lw - 62.0, ry + 15.0, 10.5, 500, pal.text_muted);
        push_hit(state, lx, ry, lw, row_h - 2.0, HitAction::FilesRow(win_id, idx));
    }

    // Status bar
    let sy = y + h - 22.0;
    canvas.fill_rect_fast(x, sy, w, 22.0, pal.surface_alt);
    canvas.fill_rect_fast(x, sy, w, 1.0, pal.border);
    canvas.draw_text_clipped(
        &format!("{}  |  Click twice on a file to open in Editor/Browser", files.status_msg),
        x + 8.0,
        sy + 15.0,
        w - 16.0,
        10.5,
        500,
        pal.text_muted,
    );
}

#[allow(clippy::too_many_arguments)]
fn render_editor(
    state: &mut DesktopState,
    win_id: crate::wm::WindowId,
    ed: &crate::apps::EditorState,
    is_focused: bool,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    canvas: &mut VectorCanvas,
    pal: &ThemePalette,
) {
    let tb_h = 34.0;
    canvas.fill_rect_fast(x, y, w, tb_h, pal.surface_alt);
    canvas.fill_rect_fast(x, y + tb_h, w, 1.0, pal.border);
    draw_button(state, canvas, x + 6.0, y + 4.0, 62.0, 26.0, "Save", ed.dirty, pal, HitAction::EditorSave(win_id));
    draw_button(state, canvas, x + 72.0, y + 4.0, 52.0, 26.0, "New", false, pal, HitAction::EditorNew(win_id));

    let fpath = ed
        .file_path
        .as_ref()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "untitled".to_string());
    let dirty_mark = if ed.dirty { " *" } else { "" };
    canvas.draw_text_clipped(
        &format!("{fpath}{dirty_mark}"),
        x + 134.0,
        y + 21.0,
        w - 146.0,
        11.5,
        500,
        pal.text_muted,
    );

    let body_y = y + tb_h + 1.0;
    let body_h = (h - tb_h - 24.0).max(40.0);
    canvas.fill_rect_fast(x, body_y, w, body_h, pal.surface_alt);

    let gutter_w = 40.0;
    canvas.fill_rect_fast(x + gutter_w, body_y, 1.0, body_h, pal.border);

    let line_h = 18.0f32;
    let vis = (body_h / line_h).floor().max(1.0) as usize;
    for v_idx in 0..vis {
        let row = ed.scroll_row + v_idx;
        if row >= ed.lines.len() {
            break;
        }
        let ly = body_y + 16.0 + (v_idx as f32) * line_h;
        if row == ed.cursor_row {
            canvas.fill_rect_fast(x + gutter_w + 1.0, ly - 13.0, w - gutter_w - 2.0, line_h, pal.surface_hover.with_alpha(90));
        }
        canvas.draw_text(
            &format!("{:>3}", row + 1),
            x + 6.0,
            ly,
            11.0,
            500,
            pal.text_muted,
        );
        let line = &ed.lines[row];
        let trimmed = line.trim_start();
        let line_col = if trimmed.starts_with("//") || trimmed.starts_with('#') {
            pal.syntax_cmt
        } else if trimmed.starts_with("fn ")
            || trimmed.starts_with("let ")
            || trimmed.starts_with("pub ")
            || trimmed.starts_with("def ")
            || trimmed.starts_with("import ")
        {
            pal.syntax_kw
        } else if trimmed.contains('"') {
            pal.syntax_str
        } else {
            pal.text
        };
        canvas.draw_text_clipped(line, x + gutter_w + 8.0, ly, w - gutter_w - 16.0, 12.0, 500, line_col);
        if is_focused && row == ed.cursor_row {
            let pref: String = line.chars().take(ed.cursor_col).collect();
            let cx = x + gutter_w + 8.0 + canvas.measure_text(&pref, 12.0);
            canvas.fill_rect_fast(cx, ly - 12.0, 2.0, 14.0, pal.accent);
        }
        push_hit(state, x, ly - 13.0, w, line_h, HitAction::EditorLineClick(win_id, row));
    }

    let sy = y + h - 22.0;
    canvas.fill_rect_fast(x, sy, w, 22.0, pal.surface);
    canvas.fill_rect_fast(x, sy, w, 1.0, pal.border);
    canvas.draw_text_clipped(
        &format!(
            "Ln {}, Col {}  |  {}  |  Ctrl+S Save  Ctrl+C/V Copy/Paste",
            ed.cursor_row + 1,
            ed.cursor_col + 1,
            ed.status_msg
        ),
        x + 8.0,
        sy + 15.0,
        w - 16.0,
        10.5,
        500,
        pal.text_muted,
    );
}

/// Webpage paper color palette (Light Paper default like modern web browsers, or Dark Reader).
struct PagePalette {
    bg: Rgba8,
    card: Rgba8,
    card_hdr: Rgba8,
    ink: Rgba8,
    ink_muted: Rgba8,
    heading: Rgba8,
    link: Rgba8,
    code_bg: Rgba8,
    code_fg: Rgba8,
    rule: Rgba8,
}

impl PagePalette {
    fn resolve(paper_light: bool, wireframe: bool, pal: &ThemePalette) -> Self {
        if wireframe {
            return Self {
                bg: pal.surface_alt,
                card: pal.surface,
                card_hdr: pal.surface_hover,
                ink: pal.text,
                ink_muted: pal.text_muted,
                heading: pal.accent,
                link: pal.accent,
                code_bg: pal.surface,
                code_fg: pal.success,
                rule: pal.border,
            };
        }
        if paper_light {
            Self {
                bg: Rgba8::new(252, 253, 255, 255),
                card: Rgba8::new(241, 245, 249, 255),
                card_hdr: Rgba8::new(226, 232, 240, 255),
                ink: Rgba8::new(24, 34, 48, 255),
                ink_muted: Rgba8::new(92, 106, 124, 255),
                heading: Rgba8::new(15, 23, 42, 255),
                link: Rgba8::new(29, 78, 216, 255),
                code_bg: Rgba8::new(241, 245, 249, 255),
                code_fg: Rgba8::new(15, 118, 110, 255),
                rule: Rgba8::new(203, 213, 225, 255),
            }
        } else {
            Self {
                bg: pal.surface_alt,
                card: pal.surface,
                card_hdr: pal.surface_hover,
                ink: pal.text,
                ink_muted: pal.text_muted,
                heading: pal.accent,
                link: Rgba8::new(96, 185, 255, 255),
                code_bg: pal.surface,
                code_fg: pal.success,
                rule: pal.border,
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_browser(
    state: &mut DesktopState,
    win_id: crate::wm::WindowId,
    br: &crate::browser::BrowserState,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    canvas: &mut VectorCanvas,
    pal: &ThemePalette,
) {
    // 1. Navigation Toolbar
    let tb_h = 36.0;
    canvas.fill_rect_fast(x, y, w, tb_h, pal.surface_alt);
    draw_button(state, canvas, x + 6.0, y + 5.0, 30.0, 26.0, "<", false, pal, HitAction::BrowserBack(win_id));
    draw_button(state, canvas, x + 40.0, y + 5.0, 30.0, 26.0, ">", false, pal, HitAction::BrowserForward(win_id));
    draw_button(state, canvas, x + 74.0, y + 5.0, 38.0, 26.0, "Rel", br.loading, pal, HitAction::BrowserReload(win_id));

    let url_x = x + 118.0;
    let right_btns_w = 104.0;
    let url_w = (w - 124.0 - right_btns_w).max(100.0);
    canvas.draw_rounded_rect(
        url_x,
        y + 5.0,
        url_w,
        26.0,
        6.0,
        pal.surface,
        if br.url_focused { pal.accent } else { pal.border },
        if br.url_focused { 1.5 } else { 1.0 },
        None,
    );
    let url_txt = if br.url_focused {
        format!("{}|", br.url_input)
    } else {
        br.url_input.clone()
    };
    canvas.draw_text_clipped(&url_txt, url_x + 8.0, y + 22.0, url_w - 14.0, 11.5, 500, pal.text);
    push_hit(state, url_x, y + 5.0, url_w, 26.0, HitAction::BrowserUrlFocus(win_id));
    draw_button(state, canvas, url_x + url_w + 5.0, y + 5.0, 36.0, 26.0, "Go", false, pal, HitAction::BrowserGo(win_id));
    draw_button(
        state,
        canvas,
        url_x + url_w + 45.0,
        y + 5.0,
        52.0,
        26.0,
        if br.paper_light { "Light" } else { "Dark" },
        br.paper_light,
        pal,
        HitAction::BrowserTogglePaper(win_id),
    );

    // 2. Bookmarks Bar
    let bm_y = y + tb_h;
    let bm_h = 28.0;
    canvas.fill_rect_fast(x, bm_y, w, bm_h, pal.surface);
    canvas.fill_rect_fast(x, bm_y + bm_h, w, 1.0, pal.border);
    let bookmarks = [
        ("Welcome", "file:///usr/share/vectorux/welcome.html"),
        ("YouTube", "https://www.youtube.com/results?search_query=rust+programming"),
        ("debian.org", "https://www.debian.org"),
        ("Hacker News", "https://news.ycombinator.com"),
        ("DuckDuckGo", "https://lite.duckduckgo.com/lite/"),
        ("example.com", "https://example.com"),
    ];
    let mut bx = x + 8.0;
    for (lbl, url) in bookmarks {
        let bw = (canvas.measure_text(lbl, 11.0) + 18.0).max(74.0);
        if bx + bw > x + w - 8.0 {
            break;
        }
        draw_button(
            state,
            canvas,
            bx,
            bm_y + 3.0,
            bw,
            22.0,
            lbl,
            br.current_url == url,
            pal,
            HitAction::BrowserBookmark(win_id, url.to_string()),
        );
        bx += bw + 6.0;
    }

    // 3. Page Viewport Canvas (Daylight Paper or Dark Reader)
    let py0 = bm_y + bm_h + 1.0;
    let ph = (h - tb_h - bm_h - 24.0).max(40.0);
    let sb_w = 10.0;
    let page_w = (w - sb_w).max(80.0);
    let pp = PagePalette::resolve(br.paper_light, state.wireframe, pal);
    canvas.fill_rect_fast(x, py0, w, ph, pp.bg);

    // Loading progress bar indicator
    if br.loading {
        let bar_w = (page_w * 0.45).max(80.0);
        canvas.fill_rect_fast(x, py0, bar_w, 3.0, pal.accent);
    }

    let pad_x = 20.0f32;
    let content_x = x + pad_x;
    let content_w = (page_w - pad_x * 2.0).max(120.0);
    let mut doc_y = 18.0f32;
    let view_top = py0;
    let view_bot = py0 + ph;

    canvas.push_clip(x, py0, page_w, ph);

    let mut hovered_link_url: Option<String> = None;

    for el in &br.elements {
        match el {
            PageElement::Heading {
                level,
                spans,
                centered,
            } => {
                let (sz, wt, top_sp, bot_sp) = match *level {
                    1 => (20.0f32, 700u16, 8.0f32, 10.0f32),
                    2 => (16.0, 700, 10.0, 8.0),
                    3 => (14.0, 600, 8.0, 6.0),
                    _ => (12.5, 600, 6.0, 4.0),
                };
                doc_y += top_sp;
                let end_y = render_inline_flow(
                    state,
                    win_id,
                    spans,
                    content_x,
                    content_w,
                    doc_y,
                    br.scroll_px,
                    view_top,
                    view_bot,
                    sz,
                    wt,
                    *centered,
                    pp.heading,
                    &pp,
                    canvas,
                    &mut hovered_link_url,
                );
                if *level <= 2 {
                    let ry = view_top + end_y - br.scroll_px + 2.0;
                    if ry >= view_top - 4.0 && ry <= view_bot + 4.0 {
                        canvas.fill_rect_fast(content_x, ry, content_w, 1.0, pp.rule);
                    }
                    doc_y = end_y + bot_sp + 4.0;
                } else {
                    doc_y = end_y + bot_sp;
                }
            }
            PageElement::Paragraph {
                spans,
                centered,
                quote,
            } => {
                let indent = if *quote { 16.0 } else { 0.0 };
                let start_y = doc_y;
                let end_y = render_inline_flow(
                    state,
                    win_id,
                    spans,
                    content_x + indent,
                    (content_w - indent).max(60.0),
                    doc_y + if *quote { 4.0 } else { 0.0 },
                    br.scroll_px,
                    view_top,
                    view_bot,
                    12.5,
                    500,
                    *centered,
                    if *quote { pp.ink_muted } else { pp.ink },
                    &pp,
                    canvas,
                    &mut hovered_link_url,
                );
                if *quote {
                    let sy = view_top + start_y - br.scroll_px;
                    let qh = (end_y - start_y + 4.0).max(18.0);
                    if sy + qh >= view_top && sy <= view_bot {
                        canvas.fill_rect_fast(content_x + 4.0, sy, 3.0, qh, pal.accent);
                    }
                }
                doc_y = end_y + 9.0;
            }
            PageElement::NavBar { links } => {
                let mut nx = content_x;
                let mut ny = doc_y + 4.0;
                let pill_h = 24.0;
                for (lbl, href) in links {
                    let pw = (canvas.measure_text(lbl, 11.0) + 16.0).min(content_w);
                    if nx + pw > content_x + content_w && nx > content_x {
                        nx = content_x;
                        ny += pill_h + 6.0;
                    }
                    let sy = view_top + ny - br.scroll_px;
                    if sy + pill_h >= view_top && sy <= view_bot {
                        let hov = HitRect::new(nx, sy, pw, pill_h)
                            .contains(state.cursor_x, state.cursor_y);
                        if hov {
                            hovered_link_url = Some(href.clone());
                        }
                        canvas.draw_rounded_rect(
                            nx,
                            sy,
                            pw,
                            pill_h,
                            6.0,
                            if hov { pp.card_hdr } else { pp.card },
                            if hov { pp.link } else { pp.rule },
                            1.0,
                            None,
                        );
                        canvas.draw_text_clipped(lbl, nx + 8.0, sy + 16.0, pw - 12.0, 11.0, 600, pp.link);
                        push_hit(state, nx, sy, pw, pill_h, HitAction::BrowserLink(win_id, href.clone()));
                    }
                    nx += pw + 6.0;
                }
                doc_y = ny + pill_h + 10.0;
            }
            PageElement::ListItem {
                marker,
                spans,
                depth,
            } => {
                let indent = 16.0 + (*depth as f32) * 14.0;
                let sy = view_top + doc_y - br.scroll_px;
                if sy + 18.0 >= view_top && sy <= view_bot {
                    if marker == "•" {
                        canvas.draw_circle(
                            content_x + indent - 8.0,
                            sy + 9.0,
                            2.4,
                            pp.link,
                            Rgba8::TRANSPARENT,
                            0.0,
                        );
                    } else {
                        canvas.draw_text(marker, content_x + indent - 16.0, sy + 13.0, 11.5, 600, pp.ink_muted);
                    }
                }
                let end_y = render_inline_flow(
                    state,
                    win_id,
                    spans,
                    content_x + indent,
                    (content_w - indent).max(60.0),
                    doc_y,
                    br.scroll_px,
                    view_top,
                    view_bot,
                    12.0,
                    500,
                    false,
                    pp.ink,
                    &pp,
                    canvas,
                    &mut hovered_link_url,
                );
                doc_y = end_y + 5.0;
            }
            PageElement::CodeBlock { lines } => {
                let line_h = 17.0;
                let box_h = (lines.len() as f32) * line_h + 14.0;
                let sy = view_top + doc_y - br.scroll_px;
                if sy + box_h >= view_top && sy <= view_bot {
                    canvas.draw_rounded_rect(content_x, sy, content_w, box_h, 6.0, pp.code_bg, pp.rule, 1.0, None);
                    for (idx, line) in lines.iter().enumerate() {
                        let ly = sy + 19.0 + (idx as f32) * line_h;
                        if ly >= view_top - 16.0 && ly <= view_bot + 16.0 {
                            canvas.draw_text_clipped(line, content_x + 10.0, ly, content_w - 20.0, 11.5, 500, pp.code_fg);
                        }
                    }
                }
                doc_y += box_h + 10.0;
            }
            PageElement::Table { rows } => {
                let max_cols = rows.iter().map(|r| r.cells.len()).max().unwrap_or(1).max(1);
                let col_w = content_w / (max_cols as f32);
                let row_h = 26.0;
                for row in rows {
                    let sy = view_top + doc_y - br.scroll_px;
                    if sy + row_h >= view_top && sy <= view_bot {
                        let bg = if row.is_header { pp.card_hdr } else { pp.card };
                        canvas.draw_rounded_rect(content_x, sy, content_w, row_h, 2.0, bg, pp.rule, 1.0, None);
                        for (c_idx, cell_spans) in row.cells.iter().enumerate() {
                            let cx = content_x + (c_idx as f32) * col_w;
                            if c_idx > 0 {
                                canvas.fill_rect_fast(cx, sy, 1.0, row_h, pp.rule);
                            }
                            let cell_txt: String = cell_spans
                                .iter()
                                .map(|s| s.text.as_str())
                                .collect::<Vec<_>>()
                                .join(" ");
                            let first_href = cell_spans.iter().find_map(|s| s.href.clone());
                            let col = if first_href.is_some() {
                                pp.link
                            } else if row.is_header {
                                pp.heading
                            } else {
                                pp.ink
                            };
                            canvas.draw_text_clipped(
                                &cell_txt,
                                cx + 8.0,
                                sy + 17.0,
                                (col_w - 14.0).max(20.0),
                                11.5,
                                if row.is_header { 700 } else { 500 },
                                col,
                            );
                            if let Some(href) = first_href {
                                push_hit(state, cx, sy, col_w, row_h, HitAction::BrowserLink(win_id, href));
                            }
                        }
                    }
                    doc_y += row_h;
                }
                doc_y += 10.0;
            }
            PageElement::FormBox {
                form_idx,
                placeholder,
                submit_label,
                ..
            } => {
                let sy = view_top + doc_y - br.scroll_px;
                let fh = 32.0;
                if sy + fh >= view_top && sy <= view_bot {
                    let btn_w = (canvas.measure_text(submit_label, 11.5) + 22.0).clamp(68.0, 140.0);
                    let inp_w = (content_w - btn_w - 8.0).max(100.0);
                    let (val, focused) = br
                        .form_inputs
                        .get(*form_idx)
                        .map(|f| (f.value.clone(), f.focused))
                        .unwrap_or_default();
                    canvas.draw_rounded_rect(
                        content_x,
                        sy,
                        inp_w,
                        fh,
                        6.0,
                        pp.bg,
                        if focused { pp.link } else { pp.rule },
                        if focused { 1.6 } else { 1.1 },
                        None,
                    );
                    let disp = if val.is_empty() && !focused {
                        placeholder.clone()
                    } else if focused {
                        format!("{val}|")
                    } else {
                        val
                    };
                    let txt_col = if disp == *placeholder && !focused {
                        pp.ink_muted
                    } else {
                        pp.ink
                    };
                    canvas.draw_text_clipped(&disp, content_x + 10.0, sy + 20.0, inp_w - 18.0, 12.0, 500, txt_col);
                    push_hit(state, content_x, sy, inp_w, fh, HitAction::BrowserFormFocus(win_id, *form_idx));

                    let bx = content_x + inp_w + 8.0;
                    canvas.draw_rounded_rect(bx, sy, btn_w, fh, 6.0, pp.link, pp.link, 1.0, None);
                    let tw = canvas.measure_text(submit_label, 11.5);
                    canvas.draw_text_clipped(
                        submit_label,
                        bx + ((btn_w - tw) * 0.5).max(6.0),
                        sy + 20.0,
                        btn_w - 10.0,
                        11.5,
                        600,
                        Rgba8::new(255, 255, 255, 255),
                    );
                    push_hit(state, bx, sy, btn_w, fh, HitAction::BrowserFormSubmit(win_id, *form_idx));
                }
                doc_y += fh + 12.0;
            }
            PageElement::SvgCanvas {
                view_w,
                view_h,
                ops,
            } => {
                let scale = (content_w / (*view_w).max(1.0)).min(1.25);
                let rh = (*view_h) * scale;
                let sy = view_top + doc_y - br.scroll_px;
                if sy + rh >= view_top && sy <= view_bot {
                    for op in ops {
                        match op {
                            SvgDrawOp::Rect {
                                x: rx,
                                y: ry,
                                w: rbw,
                                h: rbh,
                                rx: rad,
                                fill,
                                stroke,
                                stroke_w,
                            } => {
                                canvas.draw_rounded_rect(
                                    content_x + rx * scale,
                                    sy + ry * scale,
                                    rbw * scale,
                                    rbh * scale,
                                    rad * scale,
                                    *fill,
                                    *stroke,
                                    stroke_w * scale,
                                    None,
                                );
                            }
                            SvgDrawOp::Circle {
                                cx,
                                cy,
                                r,
                                fill,
                                stroke,
                                stroke_w,
                            } => {
                                canvas.draw_circle(
                                    content_x + cx * scale,
                                    sy + cy * scale,
                                    r * scale,
                                    *fill,
                                    *stroke,
                                    stroke_w * scale,
                                );
                            }
                            SvgDrawOp::Line {
                                x1,
                                y1,
                                x2,
                                y2,
                                stroke,
                                stroke_w,
                            } => {
                                canvas.draw_line(
                                    content_x + x1 * scale,
                                    sy + y1 * scale,
                                    content_x + x2 * scale,
                                    sy + y2 * scale,
                                    (stroke_w * scale).max(1.0),
                                    *stroke,
                                );
                            }
                            SvgDrawOp::Polyline {
                                pts,
                                closed,
                                stroke,
                                stroke_w,
                            } => {
                                for pair in pts.windows(2) {
                                    canvas.draw_line(
                                        content_x + pair[0].0 * scale,
                                        sy + pair[0].1 * scale,
                                        content_x + pair[1].0 * scale,
                                        sy + pair[1].1 * scale,
                                        (stroke_w * scale).max(1.0),
                                        *stroke,
                                    );
                                }
                                if *closed && pts.len() >= 3 {
                                    let first = pts[0];
                                    let last = pts[pts.len() - 1];
                                    canvas.draw_line(
                                        content_x + last.0 * scale,
                                        sy + last.1 * scale,
                                        content_x + first.0 * scale,
                                        sy + first.1 * scale,
                                        (stroke_w * scale).max(1.0),
                                        *stroke,
                                    );
                                }
                            }
                        }
                    }
                }
                doc_y += rh + 12.0;
            }
            PageElement::VectorImage { src_url, alt } => {
                let ih = 110.0f32;
                let iw = 176.0f32.min(content_w);
                let sy = view_top + doc_y - br.scroll_px;
                if sy + ih >= view_top && sy <= view_bot {
                    canvas.draw_rounded_rect(content_x, sy, iw, ih, 6.0, pp.card, pp.rule, 1.0, None);
                    if let Some(vimg) = br.images.get(src_url) {
                        draw_vectorized_image(canvas, vimg, content_x + 2.0, sy + 2.0, iw - 4.0, ih - 4.0);
                    } else if !alt.is_empty() {
                        canvas.draw_text_clipped(alt, content_x + 10.0, sy + 58.0, iw - 20.0, 11.0, 500, pp.ink_muted);
                    }
                }
                doc_y += ih + 10.0;
            }
            PageElement::ProgressBar { value, max, label } => {
                let sy = view_top + doc_y - br.scroll_px;
                let bh = 18.0;
                if sy + bh >= view_top && sy <= view_bot {
                    let frac = (*value / (*max).max(1e-3)).clamp(0.0, 1.0);
                    canvas.draw_rounded_rect(content_x, sy, content_w, bh, 6.0, pp.card, pp.rule, 1.0, None);
                    if frac > 0.01 {
                        canvas.draw_rounded_rect(
                            content_x + 1.0,
                            sy + 1.0,
                            ((content_w - 2.0) * frac).max(8.0),
                            bh - 2.0,
                            5.0,
                            pal.accent,
                            Rgba8::TRANSPARENT,
                            0.0,
                            None,
                        );
                    }
                    canvas.draw_text(label, content_x + 10.0, sy + 13.0, 10.5, 600, pp.heading);
                }
                doc_y += bh + 10.0;
            }
            PageElement::VideoEmbed { title, .. } => {
                let vw = content_w.min(540.0);
                let vh = (vw * 9.0 / 16.0).clamp(150.0, 304.0);
                let ctrl_h = 34.0;
                let sy = view_top + doc_y - br.scroll_px;
                if sy + vh + ctrl_h >= view_top && sy <= view_bot {
                    // Pure-vector video viewport
                    canvas.draw_rounded_rect(
                        content_x,
                        sy,
                        vw,
                        vh,
                        8.0,
                        Rgba8::new(10, 15, 24, 255),
                        pal.accent,
                        1.4,
                        None,
                    );
                    if let Some(ref player) = br.video_player {
                        if let Some(ref frame) = player.current_frame {
                            let cw = (vw - 4.0) / (frame.grid_w.max(1) as f32);
                            let ch = (vh - 4.0) / (frame.grid_h.max(1) as f32);
                            let fx0 = content_x + 2.0;
                            let fy0 = sy + 2.0;
                            for gy in 0..frame.grid_h {
                                let py = fy0 + (gy as f32) * ch;
                                let row = (gy as usize).saturating_mul(frame.grid_w as usize);
                                for gx in 0..frame.grid_w {
                                    let Some(&col) = frame.cells.get(row.saturating_add(gx as usize)) else {
                                        continue;
                                    };
                                    canvas.fill_rect_fast(
                                        fx0 + (gx as f32) * cw,
                                        py,
                                        cw + 0.6,
                                        ch + 0.6,
                                        col,
                                    );
                                }
                            }
                        } else {
                            canvas.draw_text_clipped(
                                &player.status,
                                content_x + 16.0,
                                sy + vh * 0.5,
                                vw - 32.0,
                                12.5,
                                600,
                                pal.accent,
                            );
                        }
                        // Controls bar directly under video
                        let cy = sy + vh + 4.0;
                        canvas.draw_rounded_rect(
                            content_x,
                            cy,
                            vw,
                            ctrl_h - 4.0,
                            6.0,
                            pal.surface,
                            pal.border,
                            1.0,
                            None,
                        );
                        draw_button(
                            state,
                            canvas,
                            content_x + 6.0,
                            cy + 3.0,
                            64.0,
                            24.0,
                            if player.playing { "Pause" } else { "Play" },
                            player.playing,
                            pal,
                            HitAction::BrowserVideoTogglePause(win_id),
                        );
                        draw_button(
                            state,
                            canvas,
                            content_x + 76.0,
                            cy + 3.0,
                            64.0,
                            24.0,
                            "Replay",
                            false,
                            pal,
                            HitAction::BrowserVideoReplay(win_id),
                        );
                        canvas.draw_text_clipped(
                            &player.status,
                            content_x + 148.0,
                            cy + 19.0,
                            (vw - 156.0).max(40.0),
                            10.5,
                            500,
                            pal.text_muted,
                        );
                    } else {
                        canvas.draw_text_clipped(title, content_x + 16.0, sy + vh * 0.5, vw - 32.0, 12.0, 600, pal.text);
                    }
                }
                doc_y += vh + ctrl_h + 12.0;
            }
            PageElement::YouTubeCard(card) => {
                let card_h = 84.0f32;
                let sy = view_top + doc_y - br.scroll_px;
                if sy + card_h >= view_top && sy <= view_bot {
                    let hov = HitRect::new(content_x, sy, content_w, card_h)
                        .contains(state.cursor_x, state.cursor_y);
                    if hov {
                        hovered_link_url = Some(card.watch_url.clone());
                    }
                    canvas.draw_rounded_rect(
                        content_x,
                        sy,
                        content_w,
                        card_h,
                        8.0,
                        if hov { pp.card_hdr } else { pp.card },
                        if hov { pp.link } else { pp.rule },
                        1.1,
                        None,
                    );
                    // BFOS-vectorized thumbnail on left (132x74)
                    let tw = 132.0f32;
                    let th = 74.0f32;
                    let tx = content_x + 5.0;
                    let ty = sy + 5.0;
                    canvas.draw_rounded_rect(tx, ty, tw, th, 6.0, Rgba8::new(15, 23, 42, 255), pp.rule, 0.8, None);
                    if let Some(vimg) = br.images.get(&card.thumb_url) {
                        draw_vectorized_image(canvas, vimg, tx + 1.0, ty + 1.0, tw - 2.0, th - 2.0);
                    } else {
                        // Analytical play triangle while thumbnail vectorizes
                        canvas.draw_circle(tx + tw * 0.5, ty + th * 0.5, 14.0, pal.danger, Rgba8::TRANSPARENT, 0.0);
                        canvas.draw_line(tx + tw * 0.5 - 4.0, ty + th * 0.5 - 6.0, tx + tw * 0.5 + 7.0, ty + th * 0.5, 2.0, Rgba8::new(255, 255, 255, 255));
                        canvas.draw_line(tx + tw * 0.5 + 7.0, ty + th * 0.5, tx + tw * 0.5 - 4.0, ty + th * 0.5 + 6.0, 2.0, Rgba8::new(255, 255, 255, 255));
                    }
                    // Duration pill overlay
                    let dw = (canvas.measure_text(&card.duration, 9.5) + 10.0).clamp(32.0, 62.0);
                    canvas.draw_rounded_rect(
                        tx + tw - dw - 4.0,
                        ty + th - 18.0,
                        dw,
                        15.0,
                        3.0,
                        Rgba8::new(0, 0, 0, 200),
                        Rgba8::TRANSPARENT,
                        0.0,
                        None,
                    );
                    canvas.draw_text(&card.duration, tx + tw - dw + 1.0, ty + th - 7.0, 9.5, 600, Rgba8::new(255, 255, 255, 255));

                    // Video title + channel + views
                    let info_x = tx + tw + 12.0;
                    let info_w = (content_w - tw - 24.0).max(80.0);
                    canvas.draw_text_clipped(&card.title, info_x, sy + 24.0, info_w, 13.0, 700, pp.heading);
                    canvas.draw_text_clipped(&card.channel, info_x, sy + 46.0, info_w, 11.5, 600, pp.link);
                    let meta = if card.views.is_empty() {
                        format!("youtube.com/watch?v={}", card.video_id)
                    } else {
                        format!("{}  |  Click to stream live VP9", card.views)
                    };
                    canvas.draw_text_clipped(&meta, info_x, sy + 66.0, info_w, 10.5, 500, pp.ink_muted);

                    push_hit(
                        state,
                        content_x,
                        sy,
                        content_w,
                        card_h,
                        HitAction::BrowserLink(win_id, card.watch_url.clone()),
                    );
                }
                doc_y += card_h + 8.0;
            }
            PageElement::Divider => {
                let sy = view_top + doc_y - br.scroll_px + 4.0;
                if sy >= view_top - 4.0 && sy <= view_bot + 4.0 {
                    canvas.fill_rect_fast(content_x, sy, content_w, 1.0, pp.rule);
                }
                doc_y += 14.0;
            }
        }
    }

    canvas.pop_clip();

    // Update live content height for accurate scrolling bounds
    let total_h = (doc_y + 24.0).max(ph);
    if let Some(win) = state.windows.iter_mut().find(|win| win.id == win_id)
        && let AppInstance::Browser(ref mut b) = win.app
    {
        b.content_height_px = total_h;
        b.hover_url = hovered_link_url.clone();
    }

    // 4. Visual Scrollbar on right edge
    if total_h > ph + 2.0 {
        let track_x = x + page_w + 1.0;
        canvas.fill_rect_fast(track_x, py0, sb_w - 2.0, ph, pp.card);
        let thumb_h = ((ph / total_h) * ph).clamp(24.0, ph);
        let max_scroll = (total_h - ph).max(1.0);
        let thumb_y = py0 + (br.scroll_px / max_scroll).clamp(0.0, 1.0) * (ph - thumb_h);
        canvas.draw_rounded_rect(track_x + 1.0, thumb_y, sb_w - 4.0, thumb_h, 3.0, pal.accent, Rgba8::TRANSPARENT, 0.0, None);
    }

    // 5. Status Bar (shows hovered link URL preview or page status)
    let sy = y + h - 22.0;
    canvas.fill_rect_fast(x, sy, w, 22.0, pal.surface);
    canvas.fill_rect_fast(x, sy, w, 1.0, pal.border);
    let status_line = hovered_link_url.as_deref().unwrap_or(&br.status);
    canvas.draw_text_clipped(status_line, x + 8.0, sy + 15.0, w - 16.0, 10.5, 500, pal.text_muted);
}

/// True pixel-width word-wrapping inline flow layout for rich HTML spans (bold, code, links).
#[allow(clippy::too_many_arguments)]
fn render_inline_flow(
    state: &mut DesktopState,
    win_id: crate::wm::WindowId,
    spans: &[InlineSpan],
    origin_x: f32,
    max_w: f32,
    start_doc_y: f32,
    scroll_px: f32,
    view_top: f32,
    view_bot: f32,
    size_px: f32,
    base_weight: u16,
    centered: bool,
    base_color: Rgba8,
    pp: &PagePalette,
    canvas: &mut VectorCanvas,
    hovered_link: &mut Option<String>,
) -> f32 {
    struct WordPiece<'a> {
        text: &'a str,
        width: f32,
        bold: bool,
        code: bool,
        href: Option<&'a str>,
        is_image_badge: bool,
    }

    let space_w = canvas.measure_text(" ", size_px).max(3.5);
    let line_h = size_px * 1.48;

    // 1. Lay out words into exact pixel-wrapped lines
    let mut lines: Vec<(f32, Vec<WordPiece<'_>>)> = Vec::new();
    let mut cur_line: Vec<WordPiece<'_>> = Vec::new();
    let mut cur_w = 0.0f32;

    for sp in spans {
        for word in sp.text.split_whitespace() {
            let ww = canvas.measure_text(word, size_px) + if sp.code { 6.0 } else { 0.0 };
            let add_w = if cur_line.is_empty() { ww } else { space_w + ww };
            if !cur_line.is_empty() && cur_w + add_w > max_w {
                lines.push((cur_w, std::mem::take(&mut cur_line)));
                cur_w = ww;
                cur_line.push(WordPiece {
                    text: word,
                    width: ww,
                    bold: sp.bold,
                    code: sp.code,
                    href: sp.href.as_deref(),
                    is_image_badge: sp.is_image_badge,
                });
            } else {
                cur_w += add_w;
                cur_line.push(WordPiece {
                    text: word,
                    width: ww,
                    bold: sp.bold,
                    code: sp.code,
                    href: sp.href.as_deref(),
                    is_image_badge: sp.is_image_badge,
                });
            }
        }
    }
    if !cur_line.is_empty() {
        lines.push((cur_w, cur_line));
    }

    // 2. Render visible lines & register exact per-link hit zones
    let mut doc_y = start_doc_y;
    for (lw, pieces) in lines {
        let baseline_y = view_top + doc_y + size_px - scroll_px;
        let top_y = baseline_y - size_px;
        if top_y <= view_bot + 4.0 && baseline_y + 6.0 >= view_top {
            let mut px = if centered {
                origin_x + ((max_w - lw) * 0.5).max(0.0)
            } else {
                origin_x
            };
            for (idx, p) in pieces.iter().enumerate() {
                if idx > 0 {
                    px += space_w;
                }
                let wt = if p.bold { 700 } else { base_weight };
                let col = if p.href.is_some() {
                    pp.link
                } else if p.code {
                    pp.code_fg
                } else if p.is_image_badge {
                    pp.ink_muted
                } else {
                    base_color
                };
                if p.code {
                    canvas.draw_rounded_rect(
                        px - 1.0,
                        top_y + 1.0,
                        p.width + 2.0,
                        size_px + 4.0,
                        3.0,
                        pp.code_bg,
                        pp.rule,
                        0.7,
                        None,
                    );
                    canvas.draw_text(p.text, px + 3.0, baseline_y, size_px, wt, col);
                } else {
                    canvas.draw_text(p.text, px, baseline_y, size_px, wt, col);
                }
                if let Some(href) = p.href {
                    canvas.fill_rect_fast(px, baseline_y + 2.5, p.width, 1.0, pp.link);
                    let hit_r = HitRect::new(px - 1.0, top_y, p.width + 2.0, line_h);
                    if hit_r.contains(state.cursor_x, state.cursor_y) {
                        *hovered_link = Some(href.to_string());
                    }
                    push_hit(
                        state,
                        hit_r.x,
                        hit_r.y,
                        hit_r.w,
                        hit_r.h,
                        HitAction::BrowserLink(win_id, href.to_string()),
                    );
                }
                px += p.width;
            }
        }
        doc_y += line_h;
    }

    doc_y
}

/// Renders a BFOS-vectorized `VectorizedImage` (`VuxImageAsset` analytical quads) onto `VectorCanvas`.
fn draw_vectorized_image(
    canvas: &mut VectorCanvas,
    vimg: &crate::media::VectorizedImage,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
) {
    let sx = w / (vimg.width.max(1) as f32);
    let sy = h / (vimg.height.max(1) as f32);
    for p in &vimg.patches {
        let rx = x + p.x * sx;
        let ry = y + p.y * sy;
        let rw = (p.w * sx).max(1.0);
        let rh = (p.h * sy).max(1.0);
        if canvas.wireframe {
            canvas.draw_rounded_rect(rx, ry, rw, rh, 0.0, p.color.with_alpha(45), p.color, 0.8, None);
        } else {
            canvas.fill_rect_fast(rx, ry, rw + 0.5, rh + 0.5, p.color);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_sysmon(
    state: &mut DesktopState,
    win_id: crate::wm::WindowId,
    sm: &crate::apps::SysMonState,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    canvas: &mut VectorCanvas,
    pal: &ThemePalette,
) {
    let tel = state.telemetry.clone();
    // Top gauges card
    let card_h = 112.0;
    canvas.draw_rounded_rect(x + 8.0, y + 8.0, w - 16.0, card_h, 8.0, pal.surface_alt, pal.border, 1.0, None);

    // CPU Ring Gauge
    let cpu_frac = (tel.cpu_pct / 100.0).clamp(0.0, 1.0);
    canvas.draw_ring_gauge(x + 62.0, y + 62.0, 34.0, 7.0, cpu_frac, pal.surface_hover, pal.accent);
    canvas.draw_text(&format!("{:.0}%", tel.cpu_pct), x + 46.0, y + 66.0, 12.5, 600, pal.text);
    canvas.draw_text("CPU", x + 50.0, y + 112.0, 10.5, 600, pal.text_muted);

    // RAM Ring Gauge
    let ram_frac = (tel.mem_used_mb as f32 / tel.mem_total_mb.max(1) as f32).clamp(0.0, 1.0);
    canvas.draw_ring_gauge(x + 154.0, y + 62.0, 34.0, 7.0, ram_frac, pal.surface_hover, pal.success);
    canvas.draw_text(&format!("{:.0}%", ram_frac * 100.0), x + 138.0, y + 66.0, 12.5, 600, pal.text);
    canvas.draw_text("RAM", x + 142.0, y + 112.0, 10.5, 600, pal.text_muted);

    // Live CPU Sparkline Graph + Telemetry text
    let gx = x + 210.0;
    let gw = (w - 228.0).max(80.0);
    canvas.draw_rounded_rect(gx, y + 16.0, gw, 54.0, 6.0, pal.surface, pal.border, 0.9, None);
    if tel.cpu_history.len() >= 2 {
        let n = tel.cpu_history.len();
        let step_x = (gw - 12.0) / ((n - 1).max(1) as f32);
        for i in 0..(n - 1) {
            let x0 = gx + 6.0 + (i as f32) * step_x;
            let y0 = y + 64.0 - (tel.cpu_history[i].clamp(0.0, 100.0) / 100.0) * 42.0;
            let x1 = gx + 6.0 + ((i + 1) as f32) * step_x;
            let y1 = y + 64.0 - (tel.cpu_history[i + 1].clamp(0.0, 100.0) / 100.0) * 42.0;
            canvas.draw_line(x0, y0, x1, y1, 1.8, pal.accent);
        }
    }
    canvas.draw_text_clipped(
        &format!("RAM {}M / {}M  |  Load {}", tel.mem_used_mb, tel.mem_total_mb, tel.load_avg),
        gx,
        y + 88.0,
        gw,
        11.0,
        500,
        pal.text,
    );
    canvas.draw_text_clipped(
        &format!("Net: {} ({})  |  0 B Z-Buf  |  0 OS Fonts", tel.net_iface, tel.net_ip),
        gx,
        y + 106.0,
        gw,
        10.5,
        500,
        pal.text_muted,
    );

    // Live Process Table
    let ty = y + card_h + 16.0;
    let th = (h - card_h - 46.0).max(40.0);
    canvas.draw_rounded_rect(x + 8.0, ty, w - 16.0, th, 8.0, pal.surface_alt, pal.border, 1.0, None);
    canvas.draw_text("PID", x + 18.0, ty + 18.0, 11.0, 600, pal.accent);
    canvas.draw_text("PROCESS", x + 78.0, ty + 18.0, 11.0, 600, pal.accent);
    canvas.draw_text("ST", x + w - 126.0, ty + 18.0, 11.0, 600, pal.accent);
    canvas.draw_text("RSS", x + w - 82.0, ty + 18.0, 11.0, 600, pal.accent);
    canvas.fill_rect_fast(x + 10.0, ty + 24.0, w - 20.0, 1.0, pal.border);

    let row_h = 20.0;
    let max_rows = ((th - 30.0) / row_h).floor().max(1.0) as usize;
    for (v_idx, proc_ent) in tel.processes.iter().skip(sm.scroll).take(max_rows).enumerate() {
        let ry = ty + 28.0 + (v_idx as f32) * row_h;
        let sel = sm.selected_pid == Some(proc_ent.pid);
        if sel {
            canvas.fill_rect_fast(x + 10.0, ry - 2.0, w - 20.0, row_h, pal.accent_soft);
        }
        canvas.draw_text(&proc_ent.pid.to_string(), x + 18.0, ry + 12.0, 11.0, 500, pal.text_muted);
        canvas.draw_text_clipped(&proc_ent.name, x + 78.0, ry + 12.0, w - 210.0, 11.0, 500, pal.text);
        canvas.draw_text(&proc_ent.state, x + w - 126.0, ry + 12.0, 11.0, 500, pal.text_muted);
        canvas.draw_text(
            &format!("{:.1}M", proc_ent.rss_kb as f64 / 1024.0),
            x + w - 82.0,
            ry + 12.0,
            11.0,
            500,
            pal.text,
        );
        push_hit(
            state,
            x + 10.0,
            ry - 2.0,
            w - 20.0,
            row_h,
            HitAction::SysMonSelectPid(win_id, proc_ent.pid),
        );
    }

    // Bottom action bar
    let by = y + h - 28.0;
    draw_button(
        state,
        canvas,
        x + 8.0,
        by,
        106.0,
        24.0,
        "Kill Process",
        false,
        pal,
        HitAction::SysMonKillSelected(win_id),
    );
    canvas.draw_text_clipped(
        if sm.status_msg.is_empty() {
            &tel.kernel_release
        } else {
            &sm.status_msg
        },
        x + 124.0,
        by + 16.0,
        w - 134.0,
        10.5,
        500,
        pal.text_muted,
    );
}

#[allow(clippy::too_many_arguments)]
fn render_calc(
    state: &mut DesktopState,
    win_id: crate::wm::WindowId,
    calc: &crate::apps::CalcState,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    canvas: &mut VectorCanvas,
    pal: &ThemePalette,
) {
    // Expression & Result Display
    canvas.draw_rounded_rect(x + 10.0, y + 10.0, w - 20.0, 72.0, 8.0, pal.surface_alt, pal.border, 1.1, None);
    canvas.draw_text_clipped(&calc.expr, x + 18.0, y + 34.0, w - 36.0, 13.0, 500, pal.text_muted);
    canvas.draw_text_clipped(&calc.result, x + 18.0, y + 66.0, w - 36.0, 22.0, 700, pal.accent);

    // Keypad grid (5 rows x 4 cols)
    let keys = [
        ["C", "(", ")", "/"],
        ["7", "8", "9", "*"],
        ["4", "5", "6", "-"],
        ["1", "2", "3", "+"],
        ["0", ".", "pi", "="],
        ["sqrt(", "sin(", "cos(", "DEL"],
    ];
    let grid_y = y + 92.0;
    let avail_h = (h - 102.0).max(160.0);
    let cell_w = (w - 38.0) / 4.0;
    let cell_h = (avail_h - 36.0) / 6.0;
    for (r, row) in keys.iter().enumerate() {
        for (c, &tok) in row.iter().enumerate() {
            let bx = x + 10.0 + (c as f32) * (cell_w + 6.0);
            let by = grid_y + (r as f32) * (cell_h + 6.0);
            draw_button(
                state,
                canvas,
                bx,
                by,
                cell_w,
                cell_h,
                tok,
                tok == "=",
                pal,
                HitAction::CalcButton(win_id, tok.to_string()),
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_studio(
    state: &mut DesktopState,
    win_id: crate::wm::WindowId,
    st: &StudioState,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    canvas: &mut VectorCanvas,
    pal: &ThemePalette,
) {
    let tb_h = 36.0;
    canvas.fill_rect_fast(x, y, w, tb_h, pal.surface_alt);
    canvas.fill_rect_fast(x, y + tb_h, w, 1.0, pal.border);

    draw_button(state, canvas, x + 6.0, y + 5.0, 46.0, 26.0, "Line", st.tool == DrawTool::Line, pal, HitAction::StudioTool(win_id, DrawTool::Line));
    draw_button(state, canvas, x + 56.0, y + 5.0, 46.0, 26.0, "Rect", st.tool == DrawTool::Rect, pal, HitAction::StudioTool(win_id, DrawTool::Rect));
    draw_button(state, canvas, x + 106.0, y + 5.0, 52.0, 26.0, "Circle", st.tool == DrawTool::Circle, pal, HitAction::StudioTool(win_id, DrawTool::Circle));
    draw_button(state, canvas, x + 162.0, y + 5.0, 44.0, 26.0, "Pen", st.tool == DrawTool::Freehand, pal, HitAction::StudioTool(win_id, DrawTool::Freehand));

    // OKLCH color swatches
    let swatches = StudioState::palette();
    let mut sx = x + 216.0;
    for (idx, col) in swatches.into_iter().enumerate() {
        canvas.draw_circle(
            sx + 10.0,
            y + 18.0,
            8.5,
            col,
            if st.color_idx == idx { pal.text } else { pal.border },
            if st.color_idx == idx { 2.0 } else { 1.0 },
        );
        push_hit(state, sx, y + 6.0, 20.0, 24.0, HitAction::StudioColor(win_id, idx));
        sx += 24.0;
    }

    draw_button(state, canvas, sx + 6.0, y + 5.0, 48.0, 26.0, "Undo", false, pal, HitAction::StudioUndo(win_id));
    draw_button(state, canvas, sx + 58.0, y + 5.0, 48.0, 26.0, "Clear", false, pal, HitAction::StudioClear(win_id));
    draw_button(state, canvas, sx + 110.0, y + 5.0, 52.0, 26.0, "Nodes", st.show_nodes, pal, HitAction::StudioToggleNodes(win_id));
    draw_button(state, canvas, sx + 166.0, y + 5.0, 82.0, 26.0, "Export SVG", false, pal, HitAction::StudioExportSvg(win_id));

    // Pure-vector canvas area
    let cv_rect = HitRect::new(x + 8.0, y + tb_h + 8.0, w - 16.0, (h - tb_h - 36.0).max(80.0));
    canvas.draw_rounded_rect(cv_rect.x, cv_rect.y, cv_rect.w, cv_rect.h, 8.0, pal.surface_alt, pal.border, 1.0, None);
    push_hit(state, cv_rect.x, cv_rect.y, cv_rect.w, cv_rect.h, HitAction::StudioCanvas(win_id, cv_rect));

    canvas.push_clip(cv_rect.x + 1.0, cv_rect.y + 1.0, cv_rect.w - 2.0, cv_rect.h - 2.0);
    for sh in &st.shapes {
        draw_studio_shape(canvas, cv_rect, sh, st.show_nodes, pal.warning);
    }
    // Live drag preview
    if let (Some((x0, y0)), Some((x1, y1))) = (st.drag_start, st.drag_cur) {
        let col = st.active_color();
        match st.tool {
            DrawTool::Line => canvas.draw_line(cv_rect.x + x0, cv_rect.y + y0, cv_rect.x + x1, cv_rect.y + y1, st.stroke_w, col),
            DrawTool::Rect => canvas.draw_rounded_rect(
                cv_rect.x + x0.min(x1),
                cv_rect.y + y0.min(y1),
                (x1 - x0).abs().max(2.0),
                (y1 - y0).abs().max(2.0),
                6.0,
                Rgba8::TRANSPARENT,
                col,
                st.stroke_w,
                None,
            ),
            DrawTool::Circle => canvas.draw_circle(
                cv_rect.x + x0,
                cv_rect.y + y0,
                (x1 - x0).hypot(y1 - y0).max(2.0),
                Rgba8::TRANSPARENT,
                col,
                st.stroke_w,
            ),
            DrawTool::Freehand => {
                for pair in st.active_poly.windows(2) {
                    canvas.draw_line(
                        cv_rect.x + pair[0].0,
                        cv_rect.y + pair[0].1,
                        cv_rect.x + pair[1].0,
                        cv_rect.y + pair[1].1,
                        st.stroke_w,
                        col,
                    );
                }
            }
        }
    }
    canvas.pop_clip();

    canvas.draw_text_clipped(&st.status_msg, x + 10.0, y + h - 8.0, w - 20.0, 10.5, 500, pal.text_muted);
}

fn draw_studio_shape(
    canvas: &mut VectorCanvas,
    cv: HitRect,
    sh: &VectorShape,
    nodes: bool,
    node_col: Rgba8,
) {
    match sh {
        VectorShape::Line { x0, y0, x1, y1, col, w } => {
            canvas.draw_line(cv.x + *x0, cv.y + *y0, cv.x + *x1, cv.y + *y1, *w, *col);
            if nodes {
                canvas.draw_circle(cv.x + *x0, cv.y + *y0, 3.0, node_col, Rgba8::TRANSPARENT, 0.0);
                canvas.draw_circle(cv.x + *x1, cv.y + *y1, 3.0, node_col, Rgba8::TRANSPARENT, 0.0);
            }
        }
        VectorShape::Rect { x, y, w, h, col, stroke } => {
            canvas.draw_rounded_rect(cv.x + *x, cv.y + *y, *w, *h, 6.0, Rgba8::TRANSPARENT, *col, *stroke, None);
            if nodes {
                canvas.draw_circle(cv.x + *x, cv.y + *y, 3.0, node_col, Rgba8::TRANSPARENT, 0.0);
                canvas.draw_circle(cv.x + *x + *w, cv.y + *y + *h, 3.0, node_col, Rgba8::TRANSPARENT, 0.0);
            }
        }
        VectorShape::Circle { cx, cy, r, col, stroke } => {
            canvas.draw_circle(cv.x + *cx, cv.y + *cy, *r, Rgba8::TRANSPARENT, *col, *stroke);
            if nodes {
                canvas.draw_circle(cv.x + *cx, cv.y + *cy, 3.0, node_col, Rgba8::TRANSPARENT, 0.0);
            }
        }
        VectorShape::Polyline { pts, col, stroke } => {
            for pair in pts.windows(2) {
                canvas.draw_line(cv.x + pair[0].0, cv.y + pair[0].1, cv.x + pair[1].0, cv.y + pair[1].1, *stroke, *col);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_settings(
    state: &mut DesktopState,
    win_id: crate::wm::WindowId,
    set: &crate::apps::SettingsState,
    x: f32,
    y: f32,
    w: f32,
    _h: f32,
    canvas: &mut VectorCanvas,
    pal: &ThemePalette,
) {
    let tel = state.telemetry.clone();
    let cur_theme = state.theme;
    let cur_wire = state.wireframe;
    let cur_grid = state.show_grid;

    canvas.draw_text("APPEARANCE & OKLCH THEMES", x + 14.0, y + 24.0, 12.0, 700, pal.accent);
    let btn_w = ((w - 46.0) * 0.5).max(120.0);
    for (idx, theme) in ThemeKind::ALL.into_iter().enumerate() {
        let col = (idx % 2) as f32;
        let row = (idx / 2) as f32;
        draw_button(
            state,
            canvas,
            x + 14.0 + col * (btn_w + 10.0),
            y + 34.0 + row * 36.0,
            btn_w,
            30.0,
            theme.name(),
            cur_theme == theme,
            pal,
            HitAction::SettingsTheme(theme),
        );
    }

    canvas.draw_text("VECTOR LAW & RENDERING", x + 14.0, y + 126.0, 12.0, 700, pal.accent);
    draw_button(
        state,
        canvas,
        x + 14.0,
        y + 136.0,
        btn_w,
        30.0,
        if cur_wire { "Wireframe X-Ray: ON" } else { "Wireframe X-Ray: OFF" },
        cur_wire,
        pal,
        HitAction::SettingsToggleWireframe,
    );
    draw_button(
        state,
        canvas,
        x + 24.0 + btn_w,
        y + 136.0,
        btn_w,
        30.0,
        if cur_grid { "Coord Lattice: ON" } else { "Coord Lattice: OFF" },
        cur_grid,
        pal,
        HitAction::SettingsToggleGrid,
    );

    canvas.draw_text("NETWORK & SYSTEM", x + 14.0, y + 194.0, 12.0, 700, pal.accent);
    canvas.draw_rounded_rect(x + 14.0, y + 204.0, w - 28.0, 94.0, 8.0, pal.surface_alt, pal.border, 1.0, None);
    canvas.draw_text_clipped(&format!("OS: {}", tel.os_pretty_name), x + 24.0, y + 224.0, w - 48.0, 11.5, 500, pal.text);
    canvas.draw_text_clipped(&format!("Kernel: {}", tel.kernel_release), x + 24.0, y + 244.0, w - 48.0, 11.5, 500, pal.text);
    canvas.draw_text_clipped(
        &format!("Network: {} ({})  |  Display: {}x{}@32bpp", tel.net_iface, tel.net_ip, state.width, state.height),
        x + 24.0,
        y + 264.0,
        w - 48.0,
        11.5,
        500,
        pal.text,
    );
    canvas.draw_text_clipped(
        &format!("Storage: {}  |  0 X11 / 0 Wayland / 0 OS Fonts", tel.disk_summary),
        x + 24.0,
        y + 284.0,
        w - 48.0,
        11.0,
        500,
        pal.text_muted,
    );

    draw_button(state, canvas, x + 14.0, y + 310.0, 128.0, 30.0, "Renew DHCP", false, pal, HitAction::SettingsRenewDhcp(win_id));
    draw_button(state, canvas, x + 150.0, y + 310.0, 146.0, 30.0, "Save Screenshot", false, pal, HitAction::SettingsScreenshot);
    draw_button(state, canvas, x + 304.0, y + 310.0, 92.0, 30.0, "Reboot", false, pal, HitAction::PowerReboot);
    draw_button(state, canvas, x + 404.0, y + 310.0, 98.0, 30.0, "Shutdown", false, pal, HitAction::PowerShutdown);

    if !set.status_msg.is_empty() {
        canvas.draw_text_clipped(&set.status_msg, x + 14.0, y + 362.0, w - 28.0, 11.0, 500, pal.accent);
    }
}

// ============================================================================
// TASKBAR, START MENU, CALENDAR, CONTEXT MENU, ALT+TAB, TOASTS
// ============================================================================

fn render_taskbar(
    state: &mut DesktopState,
    canvas: &mut VectorCanvas,
    pal: &ThemePalette,
    w: f32,
    h: f32,
) {
    let ty = h - DesktopState::TASKBAR_H;
    canvas.fill_rect_fast(0.0, ty, w, DesktopState::TASKBAR_H, pal.taskbar_bg);
    canvas.fill_rect_fast(0.0, ty, w, 1.2, pal.taskbar_border);

    // 1. Start Button (Windows 11 / KDE Kickoff)
    let start_active = state.start_menu_open;
    canvas.draw_rounded_rect(
        8.0,
        ty + 6.0,
        96.0,
        34.0,
        8.0,
        if start_active { pal.accent_soft } else { pal.surface },
        if start_active { pal.accent } else { pal.border },
        1.2,
        None,
    );
    canvas.draw_icon(VectorIcon::StartLogo, 26.0, ty + 23.0, 18.0, pal.accent);
    canvas.draw_text("VUX", 44.0, ty + 28.0, 13.5, 700, pal.text);
    push_hit(state, 8.0, ty + 6.0, 96.0, 34.0, HitAction::ToggleStartMenu);

    // 2. Quick-launch pinned icons (Terminal, Files, Editor, Browser, Studio)
    let mut qx = 114.0;
    for kind in [
        AppKind::Terminal,
        AppKind::Files,
        AppKind::Editor,
        AppKind::Browser,
        AppKind::Studio,
    ] {
        let hovered = HitRect::new(qx, ty + 6.0, 34.0, 34.0).contains(state.cursor_x, state.cursor_y);
        if hovered {
            canvas.draw_rounded_rect(qx, ty + 6.0, 34.0, 34.0, 7.0, pal.surface_hover, pal.accent, 1.0, None);
        }
        canvas.draw_icon(kind.icon(), qx + 17.0, ty + 23.0, 17.0, pal.text);
        push_hit(state, qx, ty + 6.0, 34.0, 34.0, HitAction::LaunchApp(kind));
        qx += 38.0;
    }

    canvas.fill_rect_fast(qx + 2.0, ty + 10.0, 1.0, 26.0, pal.border);
    qx += 12.0;

    // 3. Running Window Taskbar Pills
    let focused_id = state.focused_window_id();
    let tray_x = w - 332.0;
    let wins: Vec<(crate::wm::WindowId, AppKind, String, bool)> = state
        .windows
        .iter()
        .filter(|win| win.workspace == state.active_workspace)
        .map(|win| (win.id, win.kind, win.title.clone(), win.minimized))
        .collect();
    for (id, kind, title, minimized) in wins {
        if qx + 128.0 > tray_x {
            break;
        }
        let active = Some(id) == focused_id && !minimized;
        canvas.draw_rounded_rect(
            qx,
            ty + 6.0,
            124.0,
            34.0,
            7.0,
            if active { pal.accent_soft } else { pal.surface },
            if active { pal.accent } else { pal.border },
            1.1,
            None,
        );
        canvas.draw_icon(kind.icon(), qx + 15.0, ty + 23.0, 13.0, if active { pal.accent } else { pal.text_muted });
        canvas.draw_text_clipped(&title, qx + 28.0, ty + 27.0, 90.0, 11.0, 500, pal.text);
        if active {
            canvas.fill_rect_fast(qx + 34.0, ty + 37.0, 56.0, 2.5, pal.accent);
        }
        push_hit(state, qx, ty + 6.0, 124.0, 34.0, HitAction::TaskbarWindow(id));
        qx += 130.0;
    }

    // 4. Right System Tray: Workspaces (1..4), Wireframe (F2), Net, Clock (clamped inside w)
    let mut tx = tray_x.max(qx + 4.0).min((w - 322.0).max(8.0));
    for ws in 0..WorkspaceId::COUNT {
        let active = state.active_workspace.0 == ws;
        canvas.draw_rounded_rect(
            tx,
            ty + 10.0,
            22.0,
            26.0,
            5.0,
            if active { pal.accent_soft } else { pal.surface },
            if active { pal.accent } else { pal.border },
            1.0,
            None,
        );
        canvas.draw_text(&(ws + 1).to_string(), tx + 7.0, ty + 27.0, 11.0, 600, pal.text);
        push_hit(state, tx, ty + 10.0, 22.0, 26.0, HitAction::SwitchWorkspace(ws));
        tx += 25.0;
    }

    tx += 6.0;
    let wf_lbl = if state.wireframe { "F2:WIRE" } else { "F2:VEC" };
    draw_button(
        state,
        canvas,
        tx,
        ty + 9.0,
        66.0,
        28.0,
        wf_lbl,
        state.wireframe,
        pal,
        HitAction::ToggleWireframe,
    );
    tx += 72.0;

    // Network status icon
    canvas.draw_icon(
        VectorIcon::Wifi,
        tx + 14.0,
        ty + 23.0,
        15.0,
        if state.telemetry.net_up {
            pal.success
        } else {
            pal.warning
        },
    );
    tx += 30.0;

    // Live Clock + Date (click toggles Calendar popup)
    let clock_hm = state.telemetry.clock_hm.clone();
    let (y, m, d) = state.telemetry.date_ymd;
    let date_s = format!("{y:04}-{m:02}-{d:02}");
    canvas.draw_rounded_rect(
        tx,
        ty + 5.0,
        114.0,
        36.0,
        7.0,
        if state.calendar_open { pal.accent_soft } else { pal.surface },
        if state.calendar_open { pal.accent } else { pal.border },
        1.0,
        None,
    );
    canvas.draw_text(&clock_hm, tx + 34.0, ty + 20.0, 12.0, 600, pal.text);
    canvas.draw_text(&date_s, tx + 20.0, ty + 35.0, 10.0, 500, pal.text_muted);
    push_hit(state, tx, ty + 5.0, 114.0, 36.0, HitAction::ToggleCalendar);
}

fn render_start_menu(
    state: &mut DesktopState,
    canvas: &mut VectorCanvas,
    pal: &ThemePalette,
    h: f32,
) {
    let mw = 420.0_f32.min((state.width as f32) - 20.0).max(220.0);
    let max_mh = (h - DesktopState::TASKBAR_H - 16.0).max(180.0);
    let mh = 430.0_f32.min(max_mh);
    let mx = 10.0;
    let my = (h - DesktopState::TASKBAR_H - mh - 8.0).max(4.0);
    canvas.draw_rounded_rect(mx, my, mw, mh, 12.0, pal.surface, pal.accent, 1.5, Some(pal.shadow));

    // Search bar
    canvas.draw_rounded_rect(mx + 14.0, my + 14.0, mw - 28.0, 32.0, 8.0, pal.surface_alt, pal.accent, 1.2, None);
    canvas.draw_icon(VectorIcon::Search, mx + 30.0, my + 30.0, 14.0, pal.accent);
    let q_disp = if state.start_search.is_empty() {
        "Type to search apps (Enter to launch)...".to_string()
    } else {
        format!("{}|", state.start_search)
    };
    canvas.draw_text_clipped(
        &q_disp,
        mx + 46.0,
        my + 35.0,
        mw - 70.0,
        12.0,
        500,
        if state.start_search.is_empty() {
            pal.text_muted
        } else {
            pal.text
        },
    );

    // Filtered apps list (clipped cleanly above bottom power bar)
    let py = my + mh - 42.0;
    let q = state.start_search.to_ascii_lowercase();
    let mut ay = my + 58.0;
    for kind in AppKind::ALL {
        if ay + 36.0 > py - 6.0 {
            break;
        }
        if !q.is_empty()
            && !kind.name().to_ascii_lowercase().contains(&q)
            && !kind.description().to_ascii_lowercase().contains(&q)
        {
            continue;
        }
        let hovered = HitRect::new(mx + 14.0, ay, mw - 28.0, 38.0).contains(state.cursor_x, state.cursor_y);
        canvas.draw_rounded_rect(
            mx + 14.0,
            ay,
            mw - 28.0,
            36.0,
            7.0,
            if hovered { pal.surface_hover } else { pal.surface_alt },
            if hovered { pal.accent } else { Rgba8::TRANSPARENT },
            1.0,
            None,
        );
        canvas.draw_icon(kind.icon(), mx + 34.0, ay + 18.0, 17.0, pal.accent);
        canvas.draw_text(kind.name(), mx + 54.0, ay + 16.0, 12.0, 600, pal.text);
        canvas.draw_text(kind.description(), mx + 54.0, ay + 31.0, 10.0, 500, pal.text_muted);
        push_hit(state, mx + 14.0, ay, mw - 28.0, 36.0, HitAction::LaunchApp(kind));
        ay += 40.0;
    }

    // Bottom Power Bar
    canvas.fill_rect_fast(mx + 14.0, py - 4.0, mw - 28.0, 1.0, pal.border);
    canvas.draw_text("vux@vectorux-os", mx + 18.0, py + 20.0, 11.5, 600, pal.text_muted);
    draw_button(state, canvas, mx + mw - 186.0, py + 4.0, 78.0, 28.0, "Reboot", false, pal, HitAction::PowerReboot);
    draw_button(state, canvas, mx + mw - 102.0, py + 4.0, 88.0, 28.0, "Shutdown", false, pal, HitAction::PowerShutdown);
}

fn render_calendar_popup(
    state: &mut DesktopState,
    canvas: &mut VectorCanvas,
    pal: &ThemePalette,
    w: f32,
    h: f32,
) {
    let cw = 264.0;
    let ch = 250.0;
    let cx = w - cw - 10.0;
    let cy = h - DesktopState::TASKBAR_H - ch - 8.0;
    canvas.draw_rounded_rect(cx, cy, cw, ch, 12.0, pal.surface, pal.accent, 1.4, Some(pal.shadow));

    let (year, month, day) = state.telemetry.date_ymd;
    canvas.draw_text(&state.telemetry.clock_hms, cx + 16.0, cy + 30.0, 18.0, 700, pal.accent);
    canvas.draw_text(&format!("{year:04}-{month:02}-{day:02}"), cx + 150.0, cy + 28.0, 12.0, 600, pal.text);

    let days_hdr = ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"];
    for (i, d) in days_hdr.iter().enumerate() {
        canvas.draw_text(d, cx + 16.0 + (i as f32) * 34.0, cy + 56.0, 10.5, 600, pal.text_muted);
    }

    if let Some(grid) = month_calendar_grid(year, month) {
        for (r_idx, week) in grid.iter().enumerate() {
            for (c_idx, cell_opt) in week.iter().enumerate() {
                let Some(cell) = cell_opt else {
                    continue;
                };
                let dx = cx + 12.0 + (c_idx as f32) * 34.0;
                let dy = cy + 64.0 + (r_idx as f32) * 28.0;
                let today = *cell == day;
                if today {
                    canvas.draw_rounded_rect(dx, dy, 28.0, 24.0, 6.0, pal.accent_soft, pal.accent, 1.2, None);
                }
                canvas.draw_text(&format!("{cell:2}"), dx + 5.0, dy + 16.0, 11.0, 500, pal.text);
            }
        }
    }
}

fn render_context_menu(
    state: &mut DesktopState,
    canvas: &mut VectorCanvas,
    pal: &ThemePalette,
    mx: f32,
    my: f32,
) {
    let items: [(&str, HitAction); 6] = [
        ("Open Terminal", HitAction::ContextNewTerminal),
        ("New Text / Code File", HitAction::ContextNewNote),
        ("Open File Manager", HitAction::ContextOpenFiles),
        ("Toggle Wireframe (F2)", HitAction::ContextToggleWireframe),
        ("Display & Theme Settings", HitAction::ContextOpenSettings),
        ("Refresh Desktop", HitAction::ContextRefresh),
    ];
    let mw = 212.0;
    let mh = (items.len() as f32) * 28.0 + 12.0;
    canvas.draw_rounded_rect(mx, my, mw, mh, 9.0, pal.surface, pal.accent, 1.3, Some(pal.shadow));
    for (idx, (lbl, act)) in items.into_iter().enumerate() {
        let ry = my + 6.0 + (idx as f32) * 28.0;
        let hov = HitRect::new(mx + 6.0, ry, mw - 12.0, 25.0).contains(state.cursor_x, state.cursor_y);
        if hov {
            canvas.draw_rounded_rect(mx + 6.0, ry, mw - 12.0, 25.0, 6.0, pal.surface_hover, pal.accent, 1.0, None);
        }
        canvas.draw_text(lbl, mx + 14.0, ry + 17.0, 11.5, 500, pal.text);
        push_hit(state, mx + 6.0, ry, mw - 12.0, 25.0, act);
    }
}

fn render_alt_tab(
    state: &DesktopState,
    canvas: &mut VectorCanvas,
    pal: &ThemePalette,
    w: f32,
    h: f32,
) {
    let visible: Vec<&VectorWindow> = state
        .windows
        .iter()
        .rev()
        .filter(|win| win.workspace == state.active_workspace)
        .collect();
    if visible.is_empty() {
        return;
    }
    let card_w = 132.0;
    let total_w = (visible.len() as f32) * (card_w + 10.0) + 20.0;
    let bx = (w - total_w) * 0.5;
    let by = (h - 110.0) * 0.5;
    canvas.draw_rounded_rect(bx, by, total_w, 96.0, 12.0, pal.surface, pal.accent, 1.5, Some(pal.shadow));
    for (idx, win) in visible.iter().enumerate() {
        let cx = bx + 12.0 + (idx as f32) * (card_w + 10.0);
        let sel = idx == state.alt_tab_idx;
        canvas.draw_rounded_rect(
            cx,
            by + 12.0,
            card_w,
            72.0,
            8.0,
            if sel { pal.accent_soft } else { pal.surface_alt },
            if sel { pal.accent } else { pal.border },
            1.4,
            None,
        );
        canvas.draw_icon(win.kind.icon(), cx + card_w * 0.5, by + 38.0, 22.0, pal.accent);
        canvas.draw_text_clipped(&win.title, cx + 8.0, by + 70.0, card_w - 16.0, 10.5, 600, pal.text);
    }
}

fn render_toasts(
    state: &DesktopState,
    canvas: &mut VectorCanvas,
    pal: &ThemePalette,
    w: f32,
    h: f32,
) {
    let mut ty = h - DesktopState::TASKBAR_H - 44.0;
    for toast in &state.toasts {
        let tw = (canvas.measure_text(&toast.message, 11.5) + 28.0).clamp(200.0, 520.0);
        let tx = w - tw - 14.0;
        canvas.draw_rounded_rect(tx, ty, tw, 32.0, 8.0, pal.surface, pal.accent, 1.3, Some(pal.shadow));
        canvas.draw_text_clipped(&toast.message, tx + 14.0, ty + 20.0, tw - 24.0, 11.5, 500, pal.text);
        ty -= 38.0;
    }
}
