use std::hint::black_box;

use benchmark::HTML;
use criterion::{BenchmarkId, Criterion, SamplingMode, criterion_group, criterion_main};
use css::SelectorList;
use html::Document;
use scraper::{Html, Selector};
use select::Matcher;

const SELECTORS: &[(&str, &str)] = &[
    ("tag", "a"),
    ("class", ".reference"),
    ("id", "#content"),
    ("compound", "a.external.text"),
    ("descendant", "div p"),
    ("child", "ul > li"),
    ("sibling", ".mw-heading ~ p"),
    ("attribute", "a[href^='https']"),
    ("nth-child", "li:nth-child(2n+1)"),
    ("negation", "a:not(.external)"),
    ("list", "h1, h2, h3, h4"),
    ("has", "li:has(> a)"),
    ("deep", "body div ul li a span"),
];

fn compile(criterion: &mut Criterion) {
    let mut group = criterion.benchmark_group("select/compile");
    for (name, selector) in SELECTORS {
        group.bench_with_input(
            BenchmarkId::new("ours", name),
            selector,
            |bench, selector| bench.iter(|| SelectorList::parse(black_box(selector)).unwrap()),
        );
        group.bench_with_input(
            BenchmarkId::new("selectors", name),
            selector,
            |bench, selector| bench.iter(|| Selector::parse(black_box(selector)).unwrap()),
        );
    }
    group.finish();
}

fn query(criterion: &mut Criterion) {
    let text = HTML[0].load();
    let document = Document::parse(&text).unwrap();
    let html = Html::parse_document(&text);
    let mut group = criterion.benchmark_group("select/query");
    for (name, selector) in SELECTORS {
        let matcher = Matcher::parse(&document, selector).unwrap();
        let compiled = Selector::parse(selector).unwrap();
        println!(
            "{name:12} {selector:28} ours {:6} scraper {:6}",
            matcher.select_all().len(),
            html.select(&compiled).count()
        );
        group.bench_function(BenchmarkId::new("ours", name), |bench| {
            bench.iter(|| black_box(&matcher).select_all().len())
        });
        group.bench_function(BenchmarkId::new("selectors", name), |bench| {
            bench.iter(|| html.select(black_box(&compiled)).count())
        });
    }
    group.finish();
}

fn scrape(criterion: &mut Criterion) {
    let mut group = criterion.benchmark_group("select/parse-and-query");
    group.sampling_mode(SamplingMode::Flat);
    for fixture in &HTML[..2] {
        let text = fixture.load();
        group.bench_with_input(
            BenchmarkId::new("ours", fixture.name),
            &text,
            |bench, text| {
                bench.iter(|| {
                    let document = Document::parse(black_box(text)).unwrap();
                    let links = select::query(&document, "a[href]").unwrap();
                    links
                        .iter()
                        .filter_map(|&node| document.attribute(node, html::attr::HREF))
                        .map(|href| href.len())
                        .sum::<usize>()
                })
            },
        );
        group.bench_with_input(
            BenchmarkId::new("scraper", fixture.name),
            &text,
            |bench, text| {
                bench.iter(|| {
                    let html = Html::parse_document(black_box(text));
                    let selector = Selector::parse("a[href]").unwrap();
                    html.select(&selector)
                        .filter_map(|element| element.value().attr("href"))
                        .map(str::len)
                        .sum::<usize>()
                })
            },
        );
    }
    group.finish();
}

criterion_group! {
    name = benches;
    config = benchmark::criterion();
    targets = compile, query, scrape
}
criterion_main!(benches);
