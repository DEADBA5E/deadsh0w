use rend3r::{render, Size, Viz};

fn main() {
    let viz = std::env::args()
        .nth(1)
        .map(|s| Viz::from_name(&s))
        .unwrap_or(Viz::Loom);
    let frame = render(viz, Size::new(1080, 1920), 1);
    println!(
        "deadsh0w v0 — rend3r {viz:?} {}x{} ({} rgba bytes)",
        frame.size.width,
        frame.size.height,
        frame.pixels.len(),
    );
}
