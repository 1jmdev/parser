use html::{Document, tag};

const PAGE: &str = r#"
<h2>Quarterly revenue</h2>
<table>
  <tr><th>Quarter</th><th>Region</th><th>Revenue</th></tr>
  <tr><td>Q1</td><td>Europe</td><td>1,200,000</td></tr>
  <tr><td>Q1</td><td>North America</td><td>2,450,000</td></tr>
  <tr><td>Q2</td><td>Europe</td><td>1,380,000</td></tr>
  <tr><td>Q2</td><td>"Other" markets</td><td>310,000</td></tr>
</table>
"#;

fn csv_field(text: &str) -> String {
    let text = text.trim();
    if text.contains([',', '"']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_owned()
    }
}

fn main() {
    let document = Document::parse(PAGE).unwrap();
    let table = (0..document.len())
        .find(|&node| document.atom(node) == tag::TABLE)
        .unwrap();

    for row in document
        .subtree(table)
        .filter(|&node| document.atom(node) == tag::TR)
    {
        let cells: Vec<_> = document
            .children(row)
            .filter(|&cell| document.is_element(cell))
            .map(|cell| csv_field(&document.text_content(cell)))
            .collect();

        println!("{}", cells.join(","));
    }
}
