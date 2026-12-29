//! Saved settings must survive busy files, broken files, older files and two programs saving at once.
use squiggle::core::*;
use squiggle::system::{self, Saved};
use std::os::windows::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::time::Duration;

/// Settings live wherever SQUIGGLE_DATA says, which is one place for the whole program, so this is a single test.
#[test]
fn nothing_saved_is_ever_lost() {
    let folder = std::env::temp_dir().join(format!("squiggle-test-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    unsafe { std::env::set_var("SQUIGGLE_DATA", &folder) };
    let file: PathBuf = system::settings_file();
    assert!(file.starts_with(&folder), "tests must stay away from the real settings");
    let path = file.clone();
    let alone = move || std::fs::OpenOptions::new().read(true).share_mode(0).open(&path).unwrap();
    let saved = || match system::read() {
        Saved::Settings(c) => Some(c),
        _ => None,
    };

    assert!(matches!(system::read(), Saved::Nothing), "a missing file means nothing has been saved");
    let mut mine = system::starter();
    mine.gestures.push(Gesture::new("Mine", vec![shapes::n()], Action::OpenUrl("https://example.com".into())));
    system::save(&mine).unwrap();
    assert!(saved().as_ref() == Some(&mine), "settings come back exactly as saved");

    // Held for a moment, as a virus scanner does.
    let hold = alone();
    let release = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(120));
        drop(hold)
    });
    assert!(saved().as_ref() == Some(&mine), "a short wait is enough");
    release.join().unwrap();

    // Held for long. This used to look like a missing file, and the starter set could be saved over the user's gestures.
    let hold = alone();
    assert!(matches!(system::read(), Saved::Busy), "a busy file isn't a missing one");
    assert!(system::change(|c| c.paused = true).is_err(), "no change without knowing what is there");
    assert!(system::save(&system::starter()).is_err(), "a busy file can't be replaced");
    drop(hold);
    assert!(saved().as_ref() == Some(&mine), "and everything is still there afterwards");

    let changed = system::change(|c| c.paused = true).unwrap();
    assert!(changed.paused && changed.gestures == mine.gestures && saved().as_ref() == Some(&changed), "a change keeps the rest");

    // An older file has less in it.
    std::fs::write(&file, r#"{"gestures":[{"id":7,"name":"Old","examples":[[{"x":1,"y":2},{"x":3,"y":4}]],"action":"mute","enabled":true}]}"#).unwrap();
    let old = saved().expect("an older file loads");
    assert!(old.gestures[0].name == "Old" && old.hotkey == Hotkey::Alt && old.edge.needs_hotkey && old.shows_mini_pad && !old.paused);

    // A broken file is set aside, never thrown away.
    std::fs::write(&file, "{ half a fi").unwrap();
    assert!(matches!(system::read(), Saved::Unreadable));
    let aside = std::fs::read_dir(&folder).unwrap().flatten().find(|f| f.file_name().to_string_lossy().starts_with("gestures-unreadable-"));
    assert_eq!(std::fs::read_to_string(aside.expect("the broken file is kept").path()).unwrap(), "{ half a fi");
    assert!(!file.exists());

    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn both_programs_can_save() {
    let gesture = |name: &str| Gesture::new(name, vec![shapes::s()], Action::Mute);
    let (a, b, learned, added) = (gesture("a"), gesture("b"), gesture("learned"), gesture("added"));
    let with = |gestures: Vec<&Gesture>, paused| Configuration { gestures: gestures.into_iter().cloned().collect(), paused, ..system::starter() };
    let base = with(vec![&a, &b], false);
    // Settings deleted b and added one, while Squiggle learned a shape and was paused.
    let mut mine = with(vec![&a, &added], false);
    mine.edge.width = 5.0;
    let result = mine.with_changes(&base, with(vec![&a, &b, &learned], true));
    assert_eq!(result.gestures.iter().map(|g| g.name.as_str()).collect::<Vec<_>>(), ["a", "added", "learned"]);
    assert!(result.paused && result.edge.width == 5.0);
    // Resuming in Settings wins over the older state.
    let base = with(vec![&a], true);
    assert!(!with(vec![&a], false).with_changes(&base, with(vec![&a], true)).paused);
}
