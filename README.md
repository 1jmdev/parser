# parser

HTML and CSS parsing in Rust, built on a shared SIMD byte-classification engine.
Both parsers write flat struct-of-arrays tapes, and CSS selectors compile to small
programs that run over the HTML tape.

| crate    | purpose                                                                                     |
| -------- | ------------------------------------------------------------------------------------------- |
| `engine` | padded `Source`, nibble-LUT byte classes, SIMD `Cursor`, const perfect-hash atoms, `Column` tapes, `Span`, `Workspace` |
| `html`   | stop-set lexer fused with a WHATWG tree builder; output is a pre-order `Document` tape |
| `css`    | SIMD stage 1 (strings and comments masked by prefix-XOR) plus an offset walker; lazy typed values and selectors |
| `select` | right-to-left selector programs, SIMD candidate scans, top-down descendant chains, `:has`, nth, and a stylesheet `Cascade` |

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
| Wikipedia article      | 1.0 MB  | 1.68 ms | 13.0 ms   | 7.7×    |
| WHATWG parsing chapter | 0.87 MB | 1.43 ms | 12.0 ms   | 8.4×    |
| WHATWG full spec       | 16 MB   | 44.1 ms | 288 ms    | 6.5×    |

### CSS parsing

| input         | size   | ours    | ours, values typed | cssparser |
| ------------- | ------ | ------- | ------------------ | --------- |
| normalize.css | 6 KB   | 5.9 µs  | 8.8 µs             | 16.1 µs   |
| Bootstrap 5.3 | 281 KB | 338 µs  | 760 µs             | 1.02 ms   |
| Bulma 1.0     | 763 KB | 777 µs  | 1.98 ms            | 2.31 ms   |
| Tailwind 2.2  | 3.6 MB | 6.90 ms | 9.92 ms            | 14.8 ms   |

### Selector queries

Wikipedia article.

| selector                | ours    | selectors | speedup |
| ----------------------- | ------- | --------- | ------- |
| `a`                     | 4.2 µs  | 128 µs    | 31×     |
| `.reference`            | 10.9 µs | 135 µs    | 12×     |
| `#content`              | 1.9 µs  | 129 µs    | 67×     |
| `a.external.text`       | 12.1 µs | 136 µs    | 11×     |
| `div p`                 | 1.3 µs  | 132 µs    | 101×    |
| `ul > li`               | 5.4 µs  | 138 µs    | 25×     |
| `.mw-heading ~ p`       | 4.7 µs  | 133 µs    | 29×     |
| `a[href^='https']`      | 32.6 µs | 161 µs    | 4.9×    |
| `li:nth-child(2n+1)`    | 4.9 µs  | 147 µs    | 30×     |
| `a:not(.external)`      | 25.8 µs | 161 µs    | 6.2×    |
| `h1, h2, h3, h4`        | 3.1 µs  | 409 µs    | 132×    |
| `li:has(> a)`           | 10.0 µs | 166 µs    | 17×     |
| `body div ul li a span` | 8.8 µs  | 691 µs    | 79×     |
