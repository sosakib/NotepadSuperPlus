//! Gives the Windows program its icon and version.

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    #[cfg(windows)]
    {
        // The Explorer shows the first one. The app picks one of them for its window.
        let light = "../../assets/icon/notepad-super-plus.ico";
        let dark = "../../assets/icon/notepad-super-plus-dark.ico";
        println!("cargo::rerun-if-changed={light}");
        println!("cargo::rerun-if-changed={dark}");
        let mut res = winresource::WindowsResource::new();
        res.set_icon_with_id(light, "1")
            .set_icon_with_id(dark, "2")
            .set("ProductName", "Notepad Super Plus")
            .set("FileDescription", "Notepad Super Plus")
            .set("LegalCopyright", "MIT License");
        if let Err(e) = res.compile() {
            println!("cargo::warning=the program has no icon: {e}");
        }
    }
}
