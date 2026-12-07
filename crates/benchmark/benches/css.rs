use std::hint::black_box;

use benchmark::CSS;
use criterion::{
    BenchmarkId, Criterion, SamplingMode, Throughput, criterion_group, criterion_main,
};
use css::{Sheet, Workspace};
use cssparser::{
    AtRuleParser, CowRcStr, DeclarationParser, ParseError, Parser, ParserState,
    QualifiedRuleParser, RuleBodyItemParser, RuleBodyParser, StyleSheetParser,
};

/// The cssparser equivalent of a [`Sheet`]: rule preludes and declarations with their raw
/// values, nested rules included, every value tokenized once.
#[derive(Default)]
struct Collector<'i> {
    preludes: Vec<&'i str>,
    declarations: Vec<(CowRcStr<'i>, &'i str)>,
}

impl<'i> Collector<'i> {
    fn body(&mut self, input: &mut Parser<'i>) {
        RuleBodyParser::new(input, self).for_each(drop);
    }
}

impl<'i> DeclarationParser<'i> for Collector<'i> {
    type Declaration = ();
    type Error = ();

    fn parse_value(
        &mut self,
        name: CowRcStr<'i>,
        input: &mut Parser<'i>,
        _: &ParserState,
    ) -> Result<(), ParseError<()>> {
        self.declarations.push((name, rest(input)));
        Ok(())
    }
}

impl<'i> AtRuleParser<'i> for Collector<'i> {
    type Prelude = &'i str;
    type AtRule = ();
    type Error = ();

    fn parse_prelude(
        &mut self,
        _: CowRcStr<'i>,
        input: &mut Parser<'i>,
    ) -> Result<&'i str, ParseError<()>> {
        Ok(rest(input))
    }

    fn rule_without_block(&mut self, prelude: &'i str, _: &ParserState) -> Result<(), ()> {
        self.preludes.push(prelude);
        Ok(())
    }

    fn parse_block(
        &mut self,
        prelude: &'i str,
        _: &ParserState,
        input: &mut Parser<'i>,
    ) -> Result<(), ParseError<()>> {
        self.preludes.push(prelude);
        self.body(input);
        Ok(())
    }
}

impl<'i> QualifiedRuleParser<'i> for Collector<'i> {
    type Prelude = &'i str;
    type QualifiedRule = ();
    type Error = ();

    fn parse_prelude(&mut self, input: &mut Parser<'i>) -> Result<&'i str, ParseError<()>> {
        Ok(rest(input))
    }

    fn parse_block(
        &mut self,
        prelude: &'i str,
        _: &ParserState,
        input: &mut Parser<'i>,
    ) -> Result<(), ParseError<()>> {
        self.preludes.push(prelude);
        self.body(input);
        Ok(())
    }
}

impl<'i> RuleBodyItemParser<'i, (), ()> for Collector<'i> {
    fn parse_declarations(&self) -> bool {
        true
    }

    fn parse_qualified(&self) -> bool {
        true
    }
}

fn parse(criterion: &mut Criterion) {
    let mut group = criterion.benchmark_group("css/parse");
    group.sampling_mode(SamplingMode::Flat);
    for fixture in CSS {
        let text = fixture.load();
        group.throughput(Throughput::Bytes(text.len() as u64));
        group.bench_with_input(
            BenchmarkId::new("ours", fixture.name),
            &text,
            |bench, text| bench.iter(|| Sheet::parse(black_box(text)).unwrap()),
        );
        group.bench_with_input(
            BenchmarkId::new("ours-reused", fixture.name),
            &text,
            |bench, text| {
                let mut sheet = Sheet::default();
                let mut workspace = Workspace::new();
                bench.iter(|| sheet.parse_with(&mut workspace, black_box(text)).unwrap())
            },
        );
        group.bench_with_input(
            BenchmarkId::new("ours-values", fixture.name),
            &text,
            |bench, text| {
                bench.iter(|| {
                    let sheet = Sheet::parse(black_box(text)).unwrap();
                    (0..sheet.declaration_count())
                        .map(|index| sheet.declaration(index).value().len())
                        .sum::<usize>()
                })
            },
        );
        group.bench_with_input(
            BenchmarkId::new("cssparser", fixture.name),
            &text,
            |bench, text| bench.iter(|| collect(black_box(text)).declarations.len()),
        );
    }
    group.finish();
}

fn collect(text: &str) -> Collector<'_> {
    let mut parser = Parser::new(text);
    let mut collector = Collector::default();
    StyleSheetParser::new(&mut parser, &mut collector).for_each(drop);
    collector
}

fn rest<'i>(input: &mut Parser<'i>) -> &'i str {
    let start = input.position();
    while input.next().is_ok() {}
    input.slice_from(start)
}

criterion_group! {
    name = benches;
    config = benchmark::criterion();
    targets = parse
}
criterion_main!(benches);
