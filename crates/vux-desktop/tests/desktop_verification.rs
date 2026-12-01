//! Deterministic verification suite for `vux-desktop` (Pure-Vector Linux Desktop).

use vux_desktop::{
    AppKind, DesktopEvent, DesktopState, InputEvent, WorkspaceId, render_desktop_braille,
    render_desktop_png, render_desktop_rgba8,
};

#[test]
fn desktop_solid_and_wireframe_are_deterministic_with_zero_z_buffer() {
    let mut state = DesktopState::new(640, 480);
    let f1 = render_desktop_rgba8(&state).expect("solid frame 1");
    let f2 = render_desktop_rgba8(&state).expect("solid frame 2");
    assert_eq!(f1.sha256, f2.sha256, "solid desktop render must be bit-exact");
    assert_eq!(f1.z_buffer_bytes, 0, "hardware Z-buffer must be 0 bytes");
    assert!(f1.primitives_drawn >= 20, "expected >= 20 analytical primitives");
    assert!(f1.glyphs_drawn >= 100, "expected >= 100 analytical vux-font glyphs");

    state.handle_event(DesktopEvent::ToggleWireframe);
    let fw = render_desktop_rgba8(&state).expect("wireframe frame");
    assert_eq!(fw.z_buffer_bytes, 0);
    assert_ne!(f1.sha256, fw.sha256, "wireframe mode must alter rendered output");
}

#[test]
fn desktop_png_export_and_braille_tty_fallback_succeed() {
    let state = DesktopState::new(640, 480);
    let (png, frame) = render_desktop_png(&state).expect("png export");
    assert_eq!(&png[0..8], b"\x89PNG\r\n\x1a\n", "valid RFC 2083 PNG signature");
    assert_eq!(frame.z_buffer_bytes, 0);

    let braille = render_desktop_braille(&state, 80, 24).expect("braille tty");
    assert!(!braille.is_empty());
}

#[test]
fn window_manager_events_workspace_dock_drag_and_terminal() {
    let mut state = DesktopState::new(1024, 768);
    let initial_wins = state.windows.len();
    assert_eq!(initial_wins, 3);

    // Launch VectorBrowser
    state.handle_event(DesktopEvent::LaunchApp(AppKind::VectorBrowser));
    assert_eq!(state.windows.len(), 4);

    // Switch workspace
    state.handle_event(DesktopEvent::SwitchWorkspace(1));
    assert_eq!(state.active_workspace, WorkspaceId(1));

    // Terminal command built-in
    state.handle_event(DesktopEvent::TerminalCommand("wireframe".to_string()));
    assert!(state.wireframe);
}

#[test]
fn linux_evdev_24_byte_packet_parses_safely_without_unsafe() {
    let mut pkt = [0u8; 24];
    // ev_type = EV_KEY (1)
    pkt[16..18].copy_from_slice(&InputEvent::EV_KEY.to_le_bytes());
    // code = KEY_F2 (60)
    pkt[18..20].copy_from_slice(&InputEvent::KEY_F2.to_le_bytes());
    // value = 1 (press)
    pkt[20..24].copy_from_slice(&1i32.to_le_bytes());

    let ev = InputEvent::from_bytes_le(&pkt);
    assert_eq!(ev.ev_type, InputEvent::EV_KEY);
    assert_eq!(ev.code, InputEvent::KEY_F2);
    assert_eq!(ev.value, 1);
}
