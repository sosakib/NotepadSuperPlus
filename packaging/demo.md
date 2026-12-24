# It opens

This file is opened by the **smoke test** of every package.

- [x] installed
- [x] started from the *file*, not from the program
- [ ] removed again

| System  | Package        |
|:--------|:---------------|
| Windows | `setup.exe`    |
| macOS   | `dmg`          |
| Linux   | `deb`          |

```rust
fn main() {
    println!("Hello from {}", std::env::consts::OS);
}
```

> [!TIP]
> বাংলা, 日本語 and العربية should all be readable here.
