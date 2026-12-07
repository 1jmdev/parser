use std::{fmt::Write, fs, path::Path};

use html::{Document, Namespace, NodeKind, Options, Workspace, attribute_namespace, tag};

struct Case {
    file: String,
    data: String,
    expected: String,
    context: Option<(Namespace, String)>,
    scripting: bool,
}

#[test]
fn html5lib_tree_construction() {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/html5lib");
    let mut files: Vec<_> = fs::read_dir(&directory)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "dat"))
        .collect();
    files.sort();
    let cases: Vec<Case> = files.iter().flat_map(|path| cases(path)).collect();
    let mut failures = Vec::new();
    for case in &cases {
        let actual = run(case);
        if actual != case.expected {
            failures.push(format!(
                "{} {:?}\n--- expected\n{}\n--- actual\n{}\n",
                case.file, case.data, case.expected, actual
            ));
        }
    }
    let shown: String = failures.iter().take(100).map(String::as_str).collect();
    assert!(
        failures.is_empty(),
        "{shown}\n{} of {} cases failed",
        failures.len(),
        cases.len()
    );
}

fn cases(path: &Path) -> Vec<Case> {
    let text = format!("\n{}", fs::read_to_string(path).unwrap());
    let file = path.file_name().unwrap().to_string_lossy().into_owned();
    text.split("\n#data\n")
        .skip(1)
        .map(|chunk| {
            let (data, rest) = chunk.split_once("#errors\n").unwrap_or((chunk, ""));
            let data = data.strip_suffix('\n').unwrap_or(data);
            let expected = rest
                .split_once("#document\n")
                .map_or("", |(_, document)| document)
                .trim_end_matches('\n')
                .to_owned();
            let context = rest
                .split_once("#document-fragment\n")
                .map(|(_, after)| after.lines().next().unwrap_or_default())
                .map(|context| match context.split_once(' ') {
                    Some(("svg", name)) => (Namespace::Svg, name.to_owned()),
                    Some(("math", name)) => (Namespace::MathMl, name.to_owned()),
                    _ => (Namespace::Html, context.to_owned()),
                });
            Case {
                file: file.clone(),
                data: data.to_owned(),
                expected,
                context,
                scripting: !rest.contains("#script-off\n"),
            }
        })
        .collect()
}

fn run(case: &Case) -> String {
    let mut document = Document::default();
    let options = Options {
        scripting: case.scripting,
        context: case
            .context
            .as_ref()
            .map(|(namespace, name)| (*namespace, name.as_str())),
    };
    document
        .parse_with_options(&mut Workspace::new(), &case.data, options)
        .unwrap();
    let mut out = String::new();
    for root in document.roots() {
        dump(&document, root, 0, &mut out);
    }
    out.trim_end_matches('\n').to_owned()
}

fn dump(document: &Document, node: u32, depth: usize, out: &mut String) {
    let indent = "  ".repeat(depth);
    match document.kind(node) {
        NodeKind::Element => {
            let prefix = match document.namespace(node) {
                Namespace::Html => "",
                Namespace::Svg => "svg ",
                Namespace::MathMl => "math ",
            };
            writeln!(out, "| {indent}<{prefix}{}>", document.name(node)).unwrap();
            let foreign = document.namespace(node) != Namespace::Html;
            let mut attributes: Vec<(String, String)> = document
                .attributes(node)
                .map(|attribute| {
                    let name = attribute.name();
                    let name = match attribute_namespace(name).filter(|_| foreign) {
                        Some((prefix, local)) => format!("{prefix} {local}"),
                        None => name.to_owned(),
                    };
                    (name, attribute.value().into_owned())
                })
                .collect();
            attributes.sort();
            for (name, value) in attributes {
                writeln!(out, "| {indent}  {name}=\"{value}\"").unwrap();
            }
            let template =
                document.namespace(node) == Namespace::Html && document.atom(node) == tag::TEMPLATE;
            let mut depth = depth + 1;
            if template {
                writeln!(out, "| {indent}  content").unwrap();
                depth += 1;
            }
            for child in document.children(node) {
                dump(document, child, depth, out);
            }
        }
        NodeKind::Text => writeln!(out, "| {indent}\"{}\"", document.text(node)).unwrap(),
        NodeKind::Comment => writeln!(out, "| {indent}<!-- {} -->", document.text(node)).unwrap(),
        NodeKind::Doctype => {
            let doctype = document.doctype().unwrap();
            let name = doctype.name.as_deref().unwrap_or_default();
            if doctype.public_id.is_none() && doctype.system_id.is_none() {
                writeln!(out, "| {indent}<!DOCTYPE {name}>").unwrap();
            } else {
                writeln!(
                    out,
                    "| {indent}<!DOCTYPE {name} \"{}\" \"{}\">",
                    doctype.public_id.as_deref().unwrap_or_default(),
                    doctype.system_id.as_deref().unwrap_or_default()
                )
                .unwrap();
            }
        }
    }
}
