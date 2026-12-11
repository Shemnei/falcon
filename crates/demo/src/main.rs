fn main() -> anyhow::Result<()> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if args.iter().any(|arg| arg == "--help") {
        println!("{}", falcon_demo::HELP);
        return Ok(());
    }
    let seeded = falcon_demo::seed(&falcon_demo::Options::parse(args)?)?;
    println!(
        "Seeded {} items and {} observations\nFALCON_DATA_DIR={}",
        seeded.items,
        seeded.observations,
        seeded.directory.display()
    );
    Ok(())
}
