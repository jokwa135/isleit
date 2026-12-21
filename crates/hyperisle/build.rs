fn main() {
    println!("cargo:rerun-if-changed=hyperisle.rc");
    println!("cargo:rerun-if-changed=assets/hyperisle.ico");
    #[cfg(windows)]
    {
        let _ = embed_resource::compile("hyperisle.rc", embed_resource::NONE);
    }
}
