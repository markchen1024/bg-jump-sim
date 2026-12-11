//! A jump file flown against the real map: every route of it must go as written by the mover's
//! rules, and every route it gives as only marked (`flies = false`) must not, so that the mark
//! comes off the day the rules fly it. It needs a 1.12.1 `Data` folder and `BGJS_JUMPS=<file>`,
//! and is skipped without either. The routes are judged on the 1.12.1 buildings and props, the
//! ones a body meets in the full client. With `BGJS_TODAY` each is flown on today's client's
//! as well, and what came of it is printed and decides nothing. What it prints is points of a
//! real map: read it, never commit it.

use std::time::Duration;

use bgjs_collision::{CollisionSet, Scope};
use bgjs_move::{body_shape, colliders, fly, spawn_colliders, testkit, Flown};
use bgjs_sim::jumps::explain::hops;
use bgjs_sim::jumps::file::{judge, map_of, read, Jump};

/// How far past a route's own points the map is kept for it, in yards.
const MARGIN: f32 = 40.0;

/// The longest a route may take, in seconds.
const LIMIT: f32 = 60.0;

/// `[x0, x1, y0, y1]` around every point of the jump, in the game's yards.
fn bounds(jump: &Jump) -> [f32; 4] {
    let mut b = [f32::MAX, f32::MIN, f32::MAX, f32::MIN];
    for p in std::iter::once(jump.start).chain(jump.route.iter().map(|p| p.to)) {
        b = [
            b[0].min(p[0]),
            b[1].max(p[0]),
            b[2].min(p[1]),
            b[3].max(p[1]),
        ];
    }
    [b[0] - MARGIN, b[1] + MARGIN, b[2] - MARGIN, b[3] + MARGIN]
}

/// The jump's route flown in a world of the set's faces near it alone: the whole map's take
/// seconds to sort.
fn flown_on(set: &CollisionSet, jump: &Jump) -> Flown {
    let b = bounds(jump);
    let mut near = set.clone();
    near.faces.retain(|f| {
        f.v.iter()
            .any(|p| p[0] >= b[0] && p[0] <= b[1] && p[1] >= b[2] && p[1] <= b[3])
    });
    let mut app = testkit::empty_world();
    let built = colliders(&near);
    let mut commands = app.world_mut().commands();
    spawn_colliders(&mut commands, built);
    app.world_mut().flush();
    app.update();

    let route = jump.route();
    testkit::run(&mut app, move |world| {
        fly(
            &route,
            world,
            &body_shape(),
            Duration::from_secs_f32(1.0 / 60.0),
            LIMIT,
        )
    })
}

#[test]
fn every_jump_of_the_file_flies_as_written() {
    let Some(path) = std::env::var_os("BGJS_JUMPS") else {
        eprintln!("skipped: BGJS_JUMPS names no jump file");
        return;
    };
    let data = benilla_formats::wow_data_or_skip!();
    let text = std::fs::read_to_string(&path).expect("the jump file is read");
    let map = map_of(&text).expect("the jump file names its map");
    let file = read(&text, map).expect("the jump file is one this program reads");

    let mut chain = benilla_formats::open_chain(&data).unwrap();
    let dir = bgjs_collision::map_dir(&mut chain, map).unwrap();
    let set = CollisionSet::load(&mut chain, &dir, Scope::WholeMap).unwrap();
    let mut today = bgjs_sim::load::today_folder().and_then(|kept| {
        bgjs_collision::today::Folder::of_map(&kept, &dir).expect("the folder of today's files")
    });
    let todays = today.as_mut().map(|folder| {
        CollisionSet::load_with(&mut chain, &dir, Scope::WholeMap, Some(folder)).unwrap()
    });

    let mut failed = Vec::new();
    for (i, jump) in file.jumps.iter().enumerate() {
        let flown = flown_on(&set, jump);
        let wrong = judge(jump, &flown);
        if let Some(todays) = &todays {
            let there = judge(jump, &flown_on(todays, jump));
            eprintln!(
                "jump {} on the buildings and props of {}: {}",
                i + 1,
                todays.objects_of.as_deref().unwrap_or("today's client"),
                if there.is_empty() {
                    "as written".to_string()
                } else {
                    there.join("; ")
                }
            );
        }
        eprintln!(
            "jump {} ({}): {} of {} points in {:.1} s, {} jumps of {} taken, {}",
            i + 1,
            jump.name,
            flown.reached,
            jump.route.len(),
            flown.seconds,
            flown.took_off.len(),
            hops(jump).len(),
            match (wrong.is_empty(), jump.flies) {
                (true, true) => "as written".to_string(),
                (true, false) => "as written, though the file says it does not fly".to_string(),
                (false, true) => wrong.join("; "),
                (false, false) => format!("only marked, as the file says: {}", wrong.join("; ")),
            }
        );
        if wrong.is_empty() != jump.flies {
            failed.push(if jump.flies {
                format!("jump {}: {}", i + 1, wrong.join("; "))
            } else {
                format!("jump {}: it flies now: take `flies = false` out", i + 1)
            });
        }
    }
    assert!(failed.is_empty(), "{failed:#?}");
}
