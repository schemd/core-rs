use schemd_core::compile;
use std::{
    fmt::Write,
    hint::black_box,
    time::{Duration, Instant},
};
fn chain(n: usize, mixed: bool) -> String {
    let mut s = String::new();
    for i in 0..n {
        let kind = if mixed && i % 2 == 1 {
            "capacitor"
        } else {
            "resistor"
        };
        writeln!(s, "{kind}:R{i} \"10 k\" at ({},120) #amber", 100 + i * 160).unwrap();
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
#[cfg(feature = "svg")]
fn render(name: &str, src: &str) {
    let doc = compile(src).unwrap();
    let mut buf = String::new();
    measure(name, || {
        doc.render_into(black_box(&mut buf)).unwrap();
        black_box(&buf);
    });
}
fn main() {
    for n in [4, 100, 1000] {
        let src = chain(n, false);
        measure(&format!("compile {n}"), || {
            black_box(compile(black_box(&src)).unwrap());
        });
        if n == 1000 {
            let doc = compile(&src).unwrap();
            measure("label overlaps 1000", || {
                black_box(doc.check_label_overlaps());
            });
        }
        #[cfg(feature = "svg")]
        render(&format!("render into buffer {n}"), &src);
    }
    #[cfg(feature = "svg")]
    render("render alternating 1000", &chain(1000, true));
}
