use std::hint::black_box;

use benchmark::HTML;
use criterion::{
    BenchmarkId, Criterion, SamplingMode, Throughput, criterion_group, criterion_main,
};
use html::{Document, Workspace};
use html5ever::{ParseOpts, parse_document, tendril::TendrilSink};
use markup5ever_rcdom::RcDom;
use scraper::Html;

fn parse(criterion: &mut Criterion) {
    let mut group = criterion.benchmark_group("html/parse");
    group.sampling_mode(SamplingMode::Flat);
    for fixture in HTML {
        let text = fixture.load();
        group.throughput(Throughput::Bytes(text.len() as u64));
        group.bench_with_input(
            BenchmarkId::new("ours", fixture.name),
            &text,
            |bench, text| bench.iter(|| Document::parse(black_box(text)).unwrap()),
        );
        group.bench_with_input(
            BenchmarkId::new("ours-reused", fixture.name),
            &text,
            |bench, text| {
                let mut document = Document::default();
                let mut workspace = Workspace::new();
                bench.iter(|| {
                    document
                        .parse_with(&mut workspace, black_box(text))
                        .unwrap()
                })
            },
        );
        group.bench_with_input(
            BenchmarkId::new("html5ever", fixture.name),
            &text,
            |bench, text| {
                bench.iter(|| {
                    parse_document(RcDom::default(), ParseOpts::default()).one(black_box(&**text))
                })
            },
        );
        group.bench_with_input(
            BenchmarkId::new("scraper", fixture.name),
            &text,
            |bench, text| bench.iter(|| Html::parse_document(black_box(text))),
        );
    }
    group.finish();
}

criterion_group! {
    name = benches;
    config = benchmark::criterion();
    targets = parse
}
criterion_main!(benches);
