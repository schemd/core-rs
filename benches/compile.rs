use schemd_core::compile;
use std::{
    fmt::Write,
    hint::black_box,
    time::{Duration, Instant},
};
fn chain(n: usize) -> String {
    let mut s = String::new();
    for i in 0..n {
        writeln!(
            s,
            "resistor:R{i} \"10 k\" at ({},120) #amber",
            100 + i * 160
        )
        .unwrap();
        if i > 0 {
            writeln!(s, "R{}.out -> R{i}.in #blue [ortho]", i - 1).unwrap()
        }
    }
    s
}
fn measure(name: &str, mut f: impl FnMut()) {
    for _ in 0..5 {
        f()
    }
    let mut times = [0.; 7];
    for v in &mut times {
        let start = Instant::now();
        let mut n = 0;
        loop {
            for _ in 0..8 {
                f()
            }
            n += 8;
            if start.elapsed() > Duration::from_millis(60) {
                break;
            }
        }
        *v = start.elapsed().as_secs_f64() * 1e6 / n as f64;
    }
    times.sort_by(f64::total_cmp);
    println!(
        "{name:24} {:>9.2} µs/document (median of seven batches)",
        times[3]
    )
}
fn main() {
    for n in [4, 100, 1000] {
        let src = chain(n);
        measure(&format!("compile {n}"), || {
            black_box(compile(black_box(&src)).unwrap());
        });
        #[cfg(feature = "svg")]
        {
            let doc = compile(&src).unwrap();
            let mut buf = String::new();
            measure(&format!("render into buffer {n}"), || {
                doc.render_into(black_box(&mut buf)).unwrap();
                black_box(&buf);
            });
        }
    }
}
