# find+ Project helper

`find-plus-project-helper` isolates the LGPL `mpxj-rs` parser from the
proprietary find+ application. The helper accepts one Microsoft Project path,
writes a tab-separated task table to stdout, and exits with a non-zero status on
input, parsing, or output failure.

Build the helper from the workspace root:

```sh
cargo build --release -p find-plus-project-helper
```

The helper is licensed under LGPL-2.1-or-later. Commercial packages include the
complete helper and `mpxj-rs` source archive under `licenses/`.
