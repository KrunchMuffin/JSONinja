use super::*;
use rune::{Env, Runtime};
use std::time::{Duration, Instant};

#[test]
#[ignore = "set JSONINJA_FILE to a generated fixture"]
fn profile_array() {
    let path = std::env::var_os("JSONINJA_FILE").unwrap();
    let start = Instant::now();
    let mut s = State::new();
    s.load(Path::new(&path));
    assert!(s.error.is_none(), "{:?}", s.error);
    let key = format!("scroll-{}", s.generation);
    let load = start.elapsed();
    let mut rt = Runtime::new(
        s,
        view,
        (960., 660.),
        Env {
            system_dark: true,
            scale: 1.5,
        },
    );
    rt.poll = Some(State::poll);
    rt.frame(0.);
    let rows = start.elapsed();
    rt.wheel(450., 360., -600.);
    rt.frame(1. / 60.);
    let first = start.elapsed();
    let offset = |r: &Runtime<State>| r.scroll_offset_f64(&key).unwrap().1;
    assert!(offset(&rt) > 0.);
    println!(
        "ready {} {} {}",
        load.as_secs_f64(),
        rows.as_secs_f64(),
        first.as_secs_f64()
    );
    std::thread::sleep(Duration::from_millis(1500));
    let mut times = vec![];
    for _ in 0..100 {
        let old = offset(&rt);
        let t = Instant::now();
        rt.wheel(450., 360., -120.);
        rt.frame(1. / 60.);
        times.push(t.elapsed().as_secs_f64() * 1000.);
        assert!(offset(&rt) > old);
    }
    times.sort_by(f64::total_cmp);
    println!("scroll {} {} {}", times[49], times[94], offset(&rt));
    let r = rt.state.records.as_mut().unwrap();
    r.wait().unwrap();
    let (secs, points) = r.info();
    println!("index {secs} {points}");
    rt.frame(1. / 60.);
    let mut crossing = Vec::new();
    for _ in 0..360 {
        let t = Instant::now();
        rt.wheel(450., 360., -120.);
        rt.frame(1. / 60.);
        crossing.push(t.elapsed().as_secs_f64() * 1000.);
    }
    crossing.sort_by(f64::total_cmp);
    let shifted = rt.state.records.as_ref().unwrap().start;
    assert!(shifted > 0);
    println!("cross {} {} {}", crossing[341], crossing[359], shifted);
    let (x, y) = rt.find("last").unwrap();
    let t = Instant::now();
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(1. / 60.);
    let elapsed = t.elapsed();
    let last = rt.state.records.as_ref().unwrap().count() - 1;
    let root = rt.state.tree.records[0];
    let nodes = &rt.state.tree.nodes[root..];
    let label = if nodes[0].key.starts_with('[') {
        format!("[{last}]")
    } else {
        format!("\"device-{last:07}\"")
    };
    assert_eq!(nodes[0].key, label);
    assert_eq!(nodes[1].value, last.to_string());
    assert_eq!(
        nodes.last().unwrap().value,
        format!("\"Telemetry record {last:07} processed successfully\"")
    );
    println!("tail {} {}", last, elapsed.as_secs_f64() * 1000.);
    if std::env::var_os("JSONINJA_SEARCH_BENCH").is_some() {
        let query = format!("Telemetry record {last:07}");
        let start = Instant::now();
        let r = rt.state.records.as_mut().unwrap();
        r.search(&query).unwrap();
        r.wait().unwrap();
        assert_eq!(r.count(), 1);
        let found = r.page(0, &query).unwrap();
        assert_eq!(found.nodes[found.records[0]].key, label);
        println!("find {}", start.elapsed().as_secs_f64());
    }
}

/// Compare builds with the same steps, whichever reader a build picks for the file.
#[test]
#[ignore = "set JSONINJA_FILE and JSONINJA_QUERY"]
fn profile_open() {
    let path = std::env::var_os("JSONINJA_FILE").unwrap();
    let query = std::env::var("JSONINJA_QUERY").unwrap();
    let start = Instant::now();
    let mut s = State::new();
    s.load(Path::new(&path));
    assert!(s.error.is_none(), "{:?}", s.error);
    let mut rt = Runtime::new(
        s,
        view,
        (960., 660.),
        Env {
            system_dark: true,
            scale: 1.5,
        },
    );
    rt.poll = Some(State::poll);
    rt.frame(0.);
    let first = start.elapsed();
    let settle = |rt: &mut Runtime<State>| {
        while rt.state.records.as_ref().is_some_and(Records::busy) {
            std::thread::sleep(Duration::from_millis(1));
            rt.frame(1. / 60.);
        }
    };
    settle(&mut rt);
    let indexed = start.elapsed();
    rt.state.field.replace_text(query);
    let (x, y) = rt.find("find").unwrap();
    let search = Instant::now();
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(1. / 60.);
    settle(&mut rt);
    assert_eq!(rt.state.tree.hits.len(), 1);
    println!(
        "open {} {} {}",
        first.as_secs_f64(),
        indexed.as_secs_f64(),
        search.elapsed().as_secs_f64()
    );
}
