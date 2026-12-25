# Publishing a version

1. **Prepare** on a branch: set `version` in [`Cargo.toml`](../Cargo.toml) (it is the only place),
   run `cargo check` so that `Cargo.lock` follows, date the section in `CHANGELOG.md`, update the
   links at its end, set the date in `packaging/linux/metainfo.xml`, and rewrite
   [`RELEASE_NOTES.md`](RELEASE_NOTES.md), which becomes the text of the release.
2. **Merge** when every check is green. They have installed and used the packages on all three
   systems. Look at the pictures they took, under *Artifacts* of the run.
3. **Draft:** on GitHub open *Actions → Release → Run workflow*, leave the branch at `main`, and
   start it. [`release.yml`](../.github/workflows/release.yml) builds everything again and makes a
   **draft** with all packages and `SHA256SUMS.txt`. Nobody sees it yet. Publishing it creates the
   tag. The workflow never touches a release that is published.

   A tag does the same from the command line:

   ```sh
   git tag -a v2.1.0 -m "Notepad Super Plus 2.1.0"
   git push origin v2.1.0
   ```
4. **Try** the draft on a real computer, once over the previous version and once where the app has
   never been. Then publish it.

If something is wrong while it is a draft, delete the draft, and the tag if there is one, fix it, and start again.
A published tag never moves. The next version fixes it.

## Signing

Nothing is signed yet. What it takes:

* **macOS:** a Developer ID. Set `CODESIGN_IDENTITY` for `nsp-package`, then send the disk image to
  Apple with `notarytool`.
* **Windows:** a certificate or Azure Trusted Signing, for the program before it is packed and for
  the setup program after.
