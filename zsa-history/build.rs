fn main() -> Result<(), Box<dyn std::error::Error>> {
    let protos = ["protos/compact_formats.proto", "protos/service.proto"];
    tonic_build::configure()
        .build_server(false)
        .compile_protos(&protos, &["protos"])?;
    for p in protos {
        println!("cargo:rerun-if-changed={p}");
    }
    Ok(())
}
