mod common;

use shinki_emu_manager_ui_slint::{App, Assembly, ManagerViewModel, SlintManagerAdapter, i18n};
use slint::{ComponentHandle, platform::Key};

#[test]
fn web_tools_keep_translation_and_filters_but_disable_native_file_browsing() {
    let surface = common::SoftwarePlatform::install(false);
    i18n::apply("zh-CN");
    let adapter = SlintManagerAdapter::new().unwrap();
    let mut model = ManagerViewModel::default();
    model.app.appearance.reduce_motion = true;
    model.app.appearance.language = "zh-CN".into();
    adapter.apply(&model);
    let window = adapter.window();
    window.show().unwrap();
    surface.dispatch_event(slint::platform::WindowEvent::WindowActiveChanged(true));
    common::resize(&surface, 1280, 800, false);
    let draw = || common::render_rgb(&surface, 1280, 800, false);
    let app = window.global::<App>();
    window.global::<Assembly>().set_available(true);
    app.set_page("tools".into());
    app.set_web(true);
    draw();
    assert!(!common::has_label(&surface, "安装包装配"));
    assert!(common::has_label(&surface, "网页版暂不支持文件浏览"));
    common::click_label(&surface, "文件浏览");
    draw();
    assert_eq!(app.get_page().as_str(), "tools");
    for (label, page) in [("实时翻译", "translation"), ("滤镜", "filters")] {
        common::click_label(&surface, label);
        draw();
        assert_eq!(app.get_page().as_str(), page);
        common::press_key(&surface, Key::Back);
        draw();
    }
    assert_eq!(app.get_page().as_str(), "tools");
}
