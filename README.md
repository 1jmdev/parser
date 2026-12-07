# parser

HTML and CSS parsing in Rust, built on a shared SIMD byte-classification engine.
Both parsers write flat struct-of-arrays tapes, and CSS selectors compile to small
programs that run over the HTML tape.

| crate    | purpose                                                                                     |
| -------- | ------------------------------------------------------------------------------------------- |
| `engine` | padded `Source`, nibble-LUT byte classes, SIMD `Cursor`, const perfect-hash atoms, `Column` tapes, `Span`, `Workspace` |
| `html`   | stop-set lexer fused with a rule-table tree builder; output is a pre-order `Document` tape |
| `css`    | SIMD stage 1 (strings and comments masked by prefix-XOR) plus an offset walker; lazy typed values and selectors |
| `select` | right-to-left selector programs, SIMD candidate scans, `:has`, nth, and a stylesheet `Cascade` |

Kernels: AVX-512BW, AVX2, SSSE3 + PCLMUL, NEON + PMULL, wasm `simd128` and portable, chosen at
runtime.

## Usage

```rust
use css::{Sheet, property};
use html::Document;
use select::{Cascade, query};

let document = Document::parse(r#"<ul><li class="active">a<li>b</ul>"#)?;
for node in query(&document, "ul > li.active")? {
    println!("{}", document.text_content(node));
}

let sheet = Sheet::parse("li { color: red } .active { color: #0f0 }")?;
for rule in sheet.rules() {
    for declaration in rule.declarations() {
        println!("{}: {:?}", declaration.name(), declaration.value());
    }
}

let cascade = Cascade::new(&document, &sheet);
let color = cascade.value(1, property::COLOR);
```

Steady-state parsing allocates nothing: keep a `Workspace` and call `Document::parse_with` or
`Sheet::parse_with`.

## Testing

```sh
cargo test --workspace
CARGO_TARGET_WASM32_WASIP1_RUNNER=wasmtime RUSTFLAGS="-C target-feature=+simd128" \
    cargo test --target wasm32-wasip1
```

## Benchmarks

The `benchmark` crate compares against html5ever, scraper (html5ever + `selectors`) and
cssparser using [criterion](https://crates.io/crates/criterion) on real-world inputs.

```sh
crates/benchmark/fetch_fixtures.sh       # downloads the inputs, once
cargo bench -p benchmark                 # everything, about one minute
cargo bench -p benchmark --bench html    # html | css | select
cargo bench -p benchmark -- tailwind     # filter by name
```

Results: AMD Ryzen 5 7535HS (AVX2), rustc 1.101 nightly, fat LTO. Median times.

### HTML parsing

| input                   | size    | ours                 | html5ever          | scraper            | speedup vs html5ever |
| ----------------------- | ------- | -------------------- | ------------------ | ------------------ | -------------------- |
| Wikipedia article       | 1.0 MB  | 2.53 ms (1.64 reused) | 13.21 ms           | 12.40 ms           | 5.2× (8.1×)          |
| WHATWG parsing chapter  | 0.87 MB | 1.34 ms              | 11.62 ms           | 10.25 ms           | 8.7×                 |
| WHATWG full spec        | 16 MB   | 46.9 ms (44.7 reused) | 284 ms             | 250 ms             | 6.1×                 |

About 400–650 MiB/s against 50–80 MiB/s. "Reused" keeps the document and workspace between
parses.

### CSS parsing

| input         | size    | ours (lazy) | ours (reused) | ours + every value typed | cssparser |
| ------------- | ------- | ----------- | ------------- | ------------------------ | --------- |
| normalize.css | 6 KB    | 7.1 µs      | 5.4 µs        | 12.5 µs                  | 16.4 µs   |
| Bootstrap 5.3 | 281 KB  | 422 µs      | 398 µs        | 1.33 ms                  | 1.04 ms   |
| Bulma 1.0     | 763 KB  | 906 µs      | 863 µs        | 3.64 ms                  | 2.38 ms   |
| Tailwind 2.2  | 3.6 MB  | 7.63 ms     | 5.03 ms       | 21.4 ms                  | 15.3 ms   |

The cssparser side builds the same structure: every rule prelude and every declaration with
its raw value, nested blocks included. It tokenizes each value once and does not type it. The
lazy columns are 2.5–3× faster. Typing every value into numbers, units, colors and functions
is about 1.3–1.5× slower than cssparser's untyped tokenization. Inputs of 2 MB and more run
stage 1 on parallel chunks.

### Selector queries

Wikipedia article, 1 MB. Match counts are checked against scraper on every
selector.

| selector                 | ours    | selectors (scraper) | speedup |
| ------------------------ | ------- | ------------------- | ------- |
| `a`                      | 17.7 µs | 129 µs              | 7.3×    |
| `.reference`             | 13.5 µs | 138 µs              | 10×     |
| `#content`               | 2.1 µs  | 131 µs              | 61×     |
| `a.external.text`        | 22.0 µs | 131 µs              | 6.0×    |
| `div p`                  | 3.0 µs  | 129 µs              | 43×     |
| `ul > li`                | 10.1 µs | 137 µs              | 14×     |
| `.mw-heading ~ p`        | 5.4 µs  | 133 µs              | 25×     |
| `a[href^='https']`       | 58.7 µs | 169 µs              | 2.9×    |
| `li:nth-child(2n+1)`     | 8.4 µs  | 145 µs              | 17×     |
| `a:not(.external)`       | 37.1 µs | 158 µs              | 4.3×    |
| `h1, h2, h3, h4`         | 3.1 µs  | 406 µs              | 130×    |
| `li:has(> a)`            | 32.4 µs | 163 µs              | 5.0×    |
| `body div ul li a span`  | 240 µs  | 686 µs              | 2.9×    |

Parsing a page and collecting every `a[href]` takes 1.85 ms with ours and 13.0 ms with
scraper on Wikipedia (7.0×), and 1.51 ms against 11.8 ms on the WHATWG chapter (7.8×).

Compiling a selector takes 120–640 ns, against 90–420 ns for `selectors`. Ours is faster on
attribute, nth, `:not` and `:has` selectors and slower on single tags, ids and lists.

### Caveats

- The HTML builder implements implied end tags, void, raw text and scope rules with a rule
  table. It does not run the full WHATWG tree-construction algorithm: there is no adoption
  agency and no foster parenting. html5ever does, and it also allocates one reference-counted
  node per element.
- Ids and class names share a 32-bit bloom filter per element, two bits each, so `#id` and
  `.class` queries scan one column and test only the few elements that pass the filter.
