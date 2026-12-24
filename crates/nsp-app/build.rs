//! Gives the Windows program its icon and version.

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    #[cfg(windows)]
    {
        let icon = "../../assets/icon/notepad-super-plus.ico";
        println!("cargo::rerun-if-changed={icon}");
        let mut res = winresource::WindowsResource::new();
        res.set_icon(icon)
            .set("ProductName", "Notepad Super Plus")
            .set("FileDescription", "Notepad Super Plus")
            .set("LegalCopyright", "MIT License");
        if let Err(e) = res.compile() {
            println!("cargo::warning=the program has no icon: {e}");
        }
    }
}
