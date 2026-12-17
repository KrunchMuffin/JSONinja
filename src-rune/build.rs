fn main() {
    #[cfg(windows)]
    {
        let icon = "../src-tauri/icons/icon.ico";
        println!("cargo:rerun-if-changed={icon}");
        winresource::WindowsResource::new()
            .set_icon(icon)
            .set("ProductName", "JSONinja")
            .set("FileDescription", "JSONinja · Rune")
            .compile()
            .expect("Embed JSONinja icon");
    }
}
