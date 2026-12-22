fn main() {
    println!("cargo:rerun-if-changed=isleit.rc");
    println!("cargo:rerun-if-changed=assets/isleit.ico");
    #[cfg(windows)]
    {
        let _ = embed_resource::compile("isleit.rc", embed_resource::NONE);
    }
}
