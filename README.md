# parser

HTML and CSS parsing in Rust, built on a shared SIMD byte-classification engine.
Both parsers write flat struct-of-arrays tapes, and CSS selectors compile to small
programs that run over the HTML tape.

| crate    | purpose                                                                                     |
| -------- | ------------------------------------------------------------------------------------------- |
| `engine` | padded `Source`, nibble-LUT byte classes, SIMD `Cursor`, const perfect-hash atoms, `Column` tapes, `Span`, `Workspace` |
| `html`   | stop-set lexer fused with a WHATWG tree builder; output is a pre-order `Document` tape |
| `css`    | SIMD stage 1 (strings and comments masked by prefix-XOR) plus an offset walker; lazy typed values and selectors |
| `select` | right-to-left selector programs, SIMD candidate scans, `:has`, nth, and a stylesheet `Cascade` |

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
let color = cascade.value(4, property::COLOR);
```

Steady-state parsing allocates nothing: keep a `Workspace` and call `Document::parse_with` or
`Sheet::parse_with`.

## Testing

```sh
cargo test --workspace
```

The `html` crate passes all 1,792 html5lib tree-construction cases.

## Benchmarks

```sh
crates/benchmark/fetch_fixtures.sh
cargo bench -p benchmark
```

AMD Ryzen 5 7535HS, rustc nightly, fat LTO. Median times.

### HTML parsing

| input                  | size    | ours    | html5ever | speedup |
| ---------------------- | ------- | ------- | --------- | ------- |
| Wikipedia article      | 1.0 MB  | 1.61 ms | 13.4 ms   | 8.3×    |
| WHATWG parsing chapter | 0.87 MB | 1.39 ms | 12.0 ms   | 8.6×    |
| WHATWG full spec       | 16 MB   | 43.3 ms | 290 ms    | 6.7×    |

### CSS parsing

| input         | size   | ours    | ours, values typed | cssparser |
| ------------- | ------ | ------- | ------------------ | --------- |
| normalize.css | 6 KB   | 6.7 µs  | 11.9 µs            | 15.6 µs   |
| Bootstrap 5.3 | 281 KB | 397 µs  | 1.29 ms            | 1.05 ms   |
| Bulma 1.0     | 763 KB | 893 µs  | 3.61 ms            | 2.36 ms   |
| Tailwind 2.2  | 3.6 MB | 8.37 ms | 21.3 ms            | 15.1 ms   |

### Selector queries

Wikipedia article.

| selector                | ours    | selectors | speedup |
| ----------------------- | ------- | --------- | ------- |
| `a`                     | 17.0 µs | 121 µs    | 7.1×    |
| `.reference`            | 13.3 µs | 135 µs    | 10×     |
| `#content`              | 2.2 µs  | 117 µs    | 54×     |
| `a.external.text`       | 23.5 µs | 124 µs    | 5.3×    |
| `div p`                 | 2.9 µs  | 119 µs    | 41×     |
| `ul > li`               | 10.0 µs | 127 µs    | 13×     |
| `.mw-heading ~ p`       | 5.3 µs  | 122 µs    | 23×     |
| `a[href^='https']`      | 59.8 µs | 152 µs    | 2.5×    |
| `li:nth-child(2n+1)`    | 8.3 µs  | 135 µs    | 16×     |
| `a:not(.external)`      | 36.4 µs | 147 µs    | 4.0×    |
| `h1, h2, h3, h4`        | 3.2 µs  | 398 µs    | 123×    |
| `li:has(> a)`           | 32.5 µs | 157 µs    | 4.8×    |
| `body div ul li a span` | 240 µs  | 673 µs    | 2.8×    |
