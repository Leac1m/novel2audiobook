//! The `n2a` developer CLI: headless access to every use case. Rule: depends on n2a-app only.

fn main() -> anyhow::Result<()> {
    println!("n2a {}", env!("CARGO_PKG_VERSION"));
    Ok(())
}
