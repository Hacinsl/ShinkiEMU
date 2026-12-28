mod common;

use shinki_emu_manager_ui_slint::{App, Browser, ManagerViewModel, SlintManagerAdapter};
use slint::{
    ComponentHandle, LogicalPosition,
    platform::{PointerEventButton, WindowEvent},
};

#[test]
fn resize_browser_panes_and_reset() {
    let surface = common::SoftwarePlatform::install(false);
    let adapter = SlintManagerAdapter::new().unwrap();
    let mut model = ManagerViewModel::default();
    model.app.appearance.reduce_motion = true;
    adapter.apply(&model);
    let window = adapter.window();
    window.show().unwrap();
    surface.dispatch_event(WindowEvent::WindowActiveChanged(true));
    common::resize(&surface, 1280, 800, false);
    let browser = window.global::<Browser>();
    browser.set_available(true);
    window.global::<App>().set_page("browser".into());
    let draw = || common::render_rgb(&surface, 1280, 800, false);
    draw();
    let at = |x| LogicalPosition::new(x, 350.);
    let drag = |start: f32, end: f32| {
        let button = PointerEventButton::Left;
        surface.dispatch_event(WindowEvent::PointerMoved {
            position: at(start),
        });
        surface.dispatch_event(WindowEvent::PointerPressed {
            position: at(start),
            button,
        });
        for x in [(start + end) / 2., end] {
            surface.dispatch_event(WindowEvent::PointerMoved { position: at(x) });
            draw();
        }
        surface.dispatch_event(WindowEvent::PointerReleased {
            position: at(end),
            button,
        });
        draw();
    };
    // 80 px rail, 1200 px page, 20% tree and 32% preview, 12 px handles.
    drag(326., 386.);
    assert!((browser.get_folder_share() * 1200. - 300.).abs() < 1.);
    drag(890., 810.);
    assert!((browser.get_preview_share() * 1200. - 464.).abs() < 1.);
    drag(386., 1000.);
    assert!((browser.get_folder_share() * 1200. - 352.).abs() < 1.);
    common::click_pos(&surface, at(438.), false);
    common::click_pos(&surface, at(438.), false);
    draw();
    assert_eq!(browser.get_folder_share(), 0.);
    assert!((browser.get_preview_share() * 1200. - 464.).abs() < 1.);
    common::resize(&surface, 390, 800, false);
    common::render_rgb(&surface, 390, 800, false);
    common::resize(&surface, 1280, 800, false);
    draw();
    common::click_pos(&surface, at(810.), false);
    common::click_pos(&surface, at(810.), false);
    assert_eq!(browser.get_preview_share(), 0.);
    // Hiding the preview should release its width, preserving the last split.
    drag(890., 810.);
    let click = |x, y| {
        common::click_pos(&surface, LogicalPosition::new(x, y), false);
        draw();
    };
    click(1216., 28.);
    assert!(browser.get_preview_hidden());
    click(104., 85.);
    assert!(browser.get_folders_hidden());
    click(104., 85.);
    click(1216., 28.);
    assert!(!browser.get_folders_hidden() && !browser.get_preview_hidden());
    assert!((browser.get_preview_share() * 1200. - 464.).abs() < 1.);
    let toggled = std::rc::Rc::new(std::cell::Cell::new(false));
    let seen = toggled.clone();
    browser.on_toggle_folder(move |p| {
        assert_eq!(p.as_str(), "logical");
        seen.set(true);
    });
    let picked = std::rc::Rc::new(std::cell::Cell::new(false));
    let seen = picked.clone();
    browser.on_tree_file(move |p| {
        assert_eq!(p.as_str(), "logical/a.txt");
        seen.set(true);
    });
    browser.set_tree(slint::ModelRc::from(
        &[
            shinki_emu_manager_ui_slint::BrowserRow {
                name: "logical".into(),
                path: "logical".into(),
                folder: true,
                expanded: true,
                ..Default::default()
            },
            shinki_emu_manager_ui_slint::BrowserRow {
                name: "a.txt".into(),
                path: "logical/a.txt".into(),
                depth: 1,
                ..Default::default()
            },
        ][..],
    ));
    draw();
    click(96., 134.);
    assert!(toggled.get() && !picked.get());
    click(180., 174.);
    assert!(picked.get());
    browser.set_filename("sample.bin".into());
    browser.set_metadata("BIN".into());
    let bytes: Vec<_> = (0..37)
        .map(|i| shinki_emu_manager_ui_slint::HexByte {
            offset: format!("{i:08X}").into(),
            hex: format!("{i:02X}").into(),
            ascii: "·".into(),
        })
        .collect();
    browser.set_hex_data(slint::ModelRc::from(bytes.as_slice()));
    draw();
    click(1258., 134.);
    assert_eq!(browser.get_pane().as_str(), "preview");
    click(1258., 20.);
    assert_eq!(browser.get_pane().as_str(), "");
    browser.set_hex_data(slint::ModelRc::default());
    browser.set_filename("sample.txt".into());
    browser.set_text_preview(true);
    browser.set_content("sample".into());
    draw();
    click(1138., 134.);
    common::click_pos(&surface, LogicalPosition::new(1100., 186.), false);
    draw();
    common::click_label(&surface, "GB18030 / GBK");
    draw();
    assert_eq!(browser.get_preview_encoding().as_str(), "gb18030");
}
