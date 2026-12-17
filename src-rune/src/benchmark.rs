use super::*;
use rune::{Env, Runtime};
use std::time::{Duration, Instant};

#[test]
#[ignore = "set JSONINJA_FILE to a generated array fixture"]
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
    let (x, y) = rt.find("last").unwrap();
    let t = Instant::now();
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(1. / 60.);
    let elapsed = t.elapsed();
    let last = rt.state.records.as_ref().unwrap().count() - 1;
    let nodes = &rt.state.tree.nodes;
    assert_eq!(nodes[0].key, format!("[{last}]"));
    assert_eq!(nodes[1].value, last.to_string());
    assert_eq!(
        nodes.last().unwrap().value,
        format!("\"Telemetry record {last:07} processed successfully\"")
    );
    println!("tail {} {}", last, elapsed.as_secs_f64() * 1000.);
}
