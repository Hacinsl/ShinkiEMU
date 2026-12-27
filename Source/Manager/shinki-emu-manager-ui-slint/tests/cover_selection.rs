mod common;

use shinki_emu_manager_ui_slint::{
    App, GameCardViewModel, Library, ManagerViewModel, Selection, SlintManagerAdapter,
};
use slint::{
    ComponentHandle, Model,
    platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
};
use std::time::{Duration, Instant};

fn drain_until(ready: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !ready() {
        assert!(Instant::now() < deadline, "cover worker did not finish");
        std::thread::sleep(Duration::from_millis(2));
        common::run_jobs();
    }
}

#[test]
fn selecting_games_keeps_visible_covers_and_reloads_only_changed_sources() {
    let surface = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    common::SoftwarePlatform::install_with(surface, None, true);
    let adapter = SlintManagerAdapter::new().unwrap();
    let window = adapter.window();
    window.global::<App>().set_page("library".into());
    let library = window.global::<Library>();
    library.set_cover_loading(true);

    // More visible rows than the decoder cache: rereading the whole viewport
    // would replace even unchanged images after the first evictions.
    let tmp = tempfile::tempdir().unwrap();
    let mut model = ManagerViewModel::default();
    model.library.prepare_state = "ready".into();
    for i in 0..70 {
        let path = tmp.path().join(format!("{i}.png"));
        image::RgbImage::from_pixel(4, 4, image::Rgb([i, 24, 48]))
            .save(&path)
            .unwrap();
        model.library.games.push(GameCardViewModel {
            id: format!("game-{i}"),
            cover_uri: path.to_string_lossy().into_owned(),
            ..Default::default()
        });
    }
    model.library.total_count = model.library.games.len() as i32;
    adapter.apply(&model);
    let rows = library.get_games();
    for (index, card) in model.library.games.iter().enumerate() {
        library.invoke_cover_demand(index as i32, card.id.as_str().into(), true, "grid".into());
    }
    let cover = |i| rows.row_data(i).unwrap().cover;
    drain_until(|| rows.iter().all(|row| row.cover.size().width != 0));
    let original: Vec<_> = rows.iter().map(|row| row.cover).collect();
    // Image equality alone misses redundant Slint row notifications on cache hits.
    let tracker = std::pin::pin!(i_slint_core::properties::PropertyTracker::<false>::default());
    tracker
        .as_ref()
        .evaluate(|| rows.model_tracker().track_row_data_changes(68));
    for i in [1, 68, 0, 1] {
        model.library.selected_id = model.library.games[i].id.clone();
        adapter.apply(&model);
        assert_eq!(window.global::<Selection>().get_cover(), original[i]);
    }
    model.library.games[0].last_played = "just now".into();
    adapter.apply(&model);
    assert_eq!(rows.row_data(0).unwrap().last_played, "just now");
    assert_eq!(cover(0), original[0]);

    // A metadata download can replace a file at exactly the same path.
    image::RgbImage::from_pixel(7, 5, image::Rgb([234, 56, 78]))
        .save(&model.library.games[1].cover_uri)
        .unwrap();
    model.library.cover_revisions.insert("game-1".into(), 42);
    adapter.apply(&model);
    drain_until(|| cover(1).size().width == 7);
    assert_eq!(window.global::<Selection>().get_cover(), cover(1));
    for (i, image) in original.iter().enumerate() {
        if i != 1 {
            assert_eq!(&cover(i), image, "unexpected reload of row {i}");
        }
    }
    assert!(!tracker.is_dirty(), "an unaffected card was notified");

    // Queue a replacement, then invalidate it before the UI accepts its completion.
    model.library.cover_revisions.insert("game-1".into(), 43);
    adapter.apply(&model);
    image::RgbImage::from_pixel(9, 6, image::Rgb([12, 34, 56]))
        .save(&model.library.games[1].cover_uri)
        .unwrap();
    model.library.cover_revisions.insert("game-1".into(), 44);
    adapter.apply(&model);
    drain_until(|| cover(1).size().width == 9);
    assert!(!tracker.is_dirty());

    model.library.games.swap(0, 2);
    adapter.apply(&model);
    assert_eq!(cover(2), original[0]);
    assert_eq!(cover(0), original[2]);
}
