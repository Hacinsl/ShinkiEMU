mod common;

use shinki_emu_manager_ui_slint::{
    App, GameCardViewModel, GamepadBinding, ManagerViewModel, MaterialWindowAdapter, Session,
    Settings, SlintManagerAdapter, VirtualKey, i18n,
};
use slint::{
    ComponentHandle, LogicalPosition, ModelRc, VecModel,
    platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
};

#[test]
fn launch_and_edit_at_phone_sizes() {
    let surface = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    let (clock, _) = common::SoftwarePlatform::install_with(surface.clone(), None, true);
    let adapter = SlintManagerAdapter::new().unwrap();
    let ui = adapter.window();
    i18n::apply("zh-CN");
    let out = std::env::var_os("SHINKI_PHONE_SHOTS").map(std::path::PathBuf::from);
    let tmp = tempfile::tempdir().unwrap();
    let cover = tmp.path().join("cover.png");
    image::RgbImage::from_pixel(120, 160, image::Rgb([18, 147, 176]))
        .save(&cover)
        .unwrap();
    let mut model = ManagerViewModel::default();
    model.library.games.push(GameCardViewModel {
        id: "phone".into(),
        title: "Mobile UI".into(),
        cover_uri: cover.to_string_lossy().into_owned(),
        ready: true,
        ..Default::default()
    });
    model.library.total_count = 1;
    model.session.launch_game_id = "phone".into();
    model.session.launch_title = "Mobile UI".into();
    model.library.prepare_state = "ready".into();
    model.app.appearance.reduce_motion = true;
    model.session.native_touch = true;
    model.session.prefer_touch = true;
    ui.show().unwrap();
    let session = ui.global::<Session>();
    use slint::platform::WindowEvent;
    let resize = |w, h, scale: f32| {
        surface.set_size(slint::PhysicalSize::new(w, h));
        surface.dispatch_event(WindowEvent::ScaleFactorChanged {
            scale_factor: scale,
        });
        surface.dispatch_event(WindowEvent::Resized {
            size: slint::LogicalSize::new(w as f32 / scale, h as f32 / scale),
        });
    };
    let shot = |name: &str, w, h| {
        let rgb = common::render_rgb(&surface, w, h, false);
        if out.is_some() {
            let rgba = rgb
                .chunks_exact(3)
                .flat_map(|p| [p[0], p[1], p[2], 255])
                .collect();
            common::save_rgba_png(&out, name, w, h, rgba);
        }
        rgb
    };
    let assigned = std::rc::Rc::new(std::cell::Cell::new(false));
    let callback = assigned.clone();
    session.on_edit_key(move |index, op, _, _| {
        if index == 0 && op == "assign:pad.dpad_up" {
            callback.set(true);
        }
    });
    let app = ui.global::<App>();
    let mut appearance = app.get_appearance();
    appearance.reduce_motion = true;
    app.set_appearance(appearance);
    for (w, h, scale) in [(2400, 1080, 3.), (3200, 1440, 3.5)] {
        resize(h, w, scale);
        model.session.phase = "idle".into();
        adapter.apply(&model);
        ui.global::<MaterialWindowAdapter>().set_touch(true);
        app.set_page("library".into());
        shot("library", h, w);
        app.set_page("settings".into());
        app.set_settings_category("input".into());
        let settings = ui.global::<Settings>();
        settings.set_rule_picker(true);
        settings.set_bindings(ModelRc::new(VecModel::from(vec![GamepadBinding {
            id: "key.a".into(),
            label: "键盘 A".into(),
            key: "enter".into(),
        }])));
        let seen = std::rc::Rc::new(std::cell::Cell::new(false));
        let result = seen.clone();
        settings.on_set_rule(move |game, _, source, target| {
            result.set(game.is_empty() && source == "key.a" && target == "pad.dpad_up");
        });

        for _ in 0..3 {
            clock.set(clock.get() + std::time::Duration::from_secs(1));
            common::render_rgb(&surface, h, w, false);
        }
        shot("rules", h, w);
        common::click_label(&surface, "添加映射");

        shot("new-rule", h, w);
        common::click_label(&surface, "实按捕获");
        common::press_key(&surface, "a");
        shot("captured", h, w);
        common::click_label(&surface, "选择输出");
        shot("gamepad", h, w);
        common::click_label(&surface, "↑");
        shot("mapping", h, w);
        common::click_label(&surface, "保存");
        assert!(
            !seen.get(),
            "a conflicting rule must not save until confirmed"
        );
        shot("conflict", h, w);
        common::click_label(&surface, "覆盖");
        assert!(seen.replace(false));

        app.set_page("library".into());
        adapter.set_session_active(true);
        model.session.phase = "opening".into();
        adapter.apply(&model);
        ui.global::<MaterialWindowAdapter>().set_touch(true);
        let render = |name| shot(name, w, h);
        for _ in 0..100 {
            common::run_jobs();
            if session.get_launch_cover().size().width != 0 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        shot("before-rotation", h, w);
        resize(w, h, scale);
        let pixels = render("opening");
        assert!(
            pixels
                .chunks_exact(3)
                .filter(|p| p[..3] == [18, 147, 176])
                .count()
                > 2000
        );
        model.session.phase = "running".into();
        adapter.apply(&model);
        assert_eq!(session.get_launch_cover().size().width, 0);
        assert!(!session.get_editing_controls());
        session.set_virtual_keys(ModelRc::new(VecModel::from(vec![VirtualKey {
            command: "space".into(),
            label: "Space".into(),
            x: 0.5,
            y: 0.5,
            opacity: 0.8,
            size: 60.,
        }])));
        render("playing");
        assert!(!session.get_pad_visible());
        for label in ["编辑", "编辑键位", "+", "−", "完成"] {
            assert!(common::visible_labeled_item(&surface, label).is_none());
        }
        common::click_label(&surface, "打开游戏菜单");
        render("menu");
        assert!(session.get_menu_open());
        common::click_label(&surface, "虚拟按键");
        render("controls");
        assert_eq!(session.get_menu_page(), "controls");
        common::click_label(&surface, "显示虚拟按键");
        assert!(session.get_pad_visible());
        common::key_press(&surface, slint::platform::Key::Escape);
        render("back-to-menu");
        assert_eq!(session.get_menu_page(), "main");
        common::click_label(&surface, "虚拟按键");
        render("controls-visible");
        common::click_label(&surface, "编辑键位");
        render("edit");
        assert!(session.get_editing_controls());
        assert!(session.get_menu_open(), "editing must keep the session paused");
        common::click_pos(
            &surface,
            LogicalPosition::new(w as f32 / (2. * scale), h as f32 / (2. * scale)),
            false,
        );
        render("selected");
        for label in ["换键", "缩小", "放大", "透明", "删除", "完成"] {
            assert!(
                common::visible_labeled_item(&surface, label).is_some(),
                "{label} at {w}x{h}"
            );
        }
        session.set_virtual_targets(ModelRc::new(VecModel::from(vec![
            "pad.dpad_up".into(),
            "space".into(),
        ])));
        common::click_label(&surface, "换键");
        render("choices");
        common::click_label(&surface, "手柄");
        render("pad");
        common::click_label(&surface, "↑");
        assert!(assigned.replace(false));
        render("chosen");
        common::click_item(
            &surface,
            &common::visible_labeled_item(&surface, "完成").unwrap(),
        );
        assert!(!session.get_editing_controls());
        assert!(!session.get_menu_open());
        render("resumed");
        assert!(session.get_pad_visible());
        assert!(common::visible_labeled_item(&surface, "打开游戏菜单").is_some());
        adapter.set_session_active(false);
        resize(h, w, scale);
        app.set_page("library".into());
        shot("after-game", h, w);
        assert_eq!(app.get_page(), "library");
        assert!(!session.get_active());
    }
    ui.hide().unwrap();
}
