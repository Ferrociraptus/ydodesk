// Stand in for the one-frame pipeline on an isolated bus.
fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    for arg in ["pipewiresrc", "fd=0", "path=123", "num-buffers=1", "pngenc", "fd=1"] {
        assert!(args.iter().any(|a| a == arg));
    }
    std::io::copy(&mut std::io::stdin().lock(), &mut std::io::stdout()).unwrap();
}
